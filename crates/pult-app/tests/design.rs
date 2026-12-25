//! Snapshot images of the console: rendered offscreen through wgpu and compared with
//! `tests/snapshots/*.png`. After a deliberate change of the look, refresh them with
//! `UPDATE_SNAPSHOTS=1 cargo test -p pult-app --test design` and review the new images.
//!
//! The images show a fuller desk than `FakeDesk` (seven inputs, three buses, solo, mute, a
//! missing device), built here as a `MixerView` with meters that depend only on the time.
//!
//! Under WSL, Mesa picks its d3d12 driver (the GPU of the host) for wgpu's GL backend, and the
//! process then dies with SIGSEGV in about half of the runs while it tears down, after the images
//! matched. Mesa's software renderer does not: `GALLIUM_DRIVER=llvmpipe cargo test` (what
//! `.testing.lua` sets off Windows). The hosted Linux CI renders through lavapipe and has no d3d12.

use std::path::PathBuf;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Mutex, MutexGuard};
use std::time::Duration;

use eframe::egui::{Rect, pos2, vec2};
use egui_kittest::Harness;
use egui_kittest::kittest::Queryable as _;
use pult_app::binding::Values;
use pult_app::console::{self, ConsoleState, Tab};
use pult_app::layout::{self, Control, Meters};
use pult_app::theme::Theme;
use pult_app::widgets::strip;
use pult_core::view::{
    BusView, EventView, InputView, LoudnessView, MeterPoint, MixMode, MixerView, SourceKind,
};

/// Frames to run before the shot, so peak lines have something to hold.
const FRAMES: usize = 40;
/// Time of the first frame and the step per frame, in seconds.
const START: f64 = 20.0;
const STEP: f64 = 1.0 / 30.0;

type Showcase = (&'static str, SourceKind, u32, f32, &'static [usize], f32);

/// Inputs of the showcase: name, kind, rate, gain, buses, base level of the meter.
const INPUTS: [Showcase; 7] = [
    ("Mic 1", SourceKind::Device, 48_000, -3.0, &[0, 2], -14.0),
    ("Guitar", SourceKind::Device, 48_000, -8.5, &[0], -9.0),
    (
        "Spotify",
        SourceKind::Program,
        44_100,
        -12.0,
        &[0, 1],
        -18.0,
    ),
    ("Discord", SourceKind::Program, 48_000, 0.0, &[1, 2], -22.0),
    ("Browser", SourceKind::Program, 48_000, -20.0, &[0], -30.0),
    (
        "CABLE Output",
        SourceKind::Device,
        48_000,
        0.0,
        &[0, 1],
        -16.0,
    ),
    ("USB Mic", SourceKind::Device, 44_100, 0.0, &[2], -60.0),
];

/// A level that wanders around 0 by up to 1, the same for the same `seed` and `t`.
#[allow(clippy::cast_possible_truncation)]
fn wobble(seed: f64, t: f64) -> f32 {
    ((t * (1.3 + seed * 0.37)).sin() * 0.6 + (t * (4.1 + seed)).sin() * 0.4) as f32
}

/// The stream bus holds its bass with the low band.
fn showcase_multiband(bus: usize) -> pult_core::multiband::MultibandSettings {
    pult_core::multiband::MultibandSettings {
        bands: [[0.0; 3], [0.0; 3], [4.0, 0.0, 2.0]][bus],
        ..pult_core::multiband::MultibandSettings::default()
    }
}

/// Mic 1 with less bass and some presence; the others flat.
fn showcase_input_eq(input: usize) -> [pult_core::Band; pult_core::EQ_BANDS] {
    let mut bands = pult_core::Band::all_flat();
    if input == 0 {
        bands[0] = bands[0].with_gain(-6.0);
        bands[2] = bands[2].with_gain(3.0);
    }
    bands
}

/// Mic 1 with a high-pass against rumble, the Guitar turned over.
fn showcase_strip(input: usize) -> pult_core::strip::StripSettings {
    pult_core::strip::StripSettings {
        hpf_hz: if input == 0 { 80.0 } else { 20.0 },
        polarity: input == 1,
        ..pult_core::strip::StripSettings::default()
    }
}

/// The inputs of the showcase at time `t`.
fn showcase_inputs(t: f64) -> Vec<InputView> {
    INPUTS
        .iter()
        .enumerate()
        .map(|(i, &(name, kind, sample_rate, gain_db, buses, base))| {
            #[allow(clippy::cast_precision_loss)]
            let seed = i as f64;
            InputView {
                name: name.to_owned(),
                label: None,
                kind,
                sample_rate,
                gain_db,
                muted: i == 3,
                recall_safe: false,
                solo: i == 1,
                pan: [0.0, -0.35, 0.25, 0.0, 0.0, 0.0, 0.0][i],
                gate: [3.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0][i],
                comp: [4.0, 2.5, 0.0, 0.0, 0.0, 0.0, 0.0][i],
                own: pult_core::own_values::OwnDynamics::default(),
                // Mic 1 and Guitar share the automixer; Mic 1 speaks.
                automix: i < 2,
                automix_weight_db: 0.0,
                automix_gain_db: [-0.4, -14.0, 0.0, 0.0, 0.0, 0.0, 0.0][i],
                // Mic 1: the compressor takes 4.5 dB; Guitar: its gate is shut.
                gate_reduction_db: [0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0][i],
                gate_open: true,
                comp_reduction_db: [4.5, 1.2, 0.0, 0.0, 0.0, 0.0, 0.0][i],
                sidechain: pult_core::sidechain::SidechainSettings::default(),
                deess: pult_core::deess::DeessSettings::default(),
                deess_reduction_db: 0.0,
                duck: pult_core::duck::DuckSettings::default(),
                duck_reduction_db: 0.0,
                strip: showcase_strip(i),
                // The cable carries the talkback microphone.
                talkback: i == 5,
                eq_on: true,
                eq: showcase_input_eq(i),
                eq_now_db: showcase_input_eq(i).map(|band| band.gain_db),
                eq_pre: false,
                // Mic 1 is held below -3 dB by its limiter.
                limit_on: i == 0,
                limit_db: if i == 0 { -3.0 } else { -0.3 },
                limited_db: if i == 0 { 1.5 } else { 0.0 },
                buses: buses.to_vec(),
                sends: Vec::new(),
                present: i != 6,
                peak_db: (i != 3 && i != 6)
                    .then(|| (base + gain_db.min(0.0) * 0.3 + wobble(seed, t) * 8.0).min(0.0)),
                drift_ppm: if i == 2 { 41.0 } else { 0.0 },
                dropouts: if i == 5 { 3 } else { 0 },
            }
        })
        .collect()
}

/// The buses of the showcase at time `t`.
fn showcase_buses(t: f64) -> Vec<BusView> {
    [
        ("A1", "Scarlett 2i2", 0.0),
        ("A2", "Headphones", -6.0),
        ("B1", "Stream (CABLE In)", -2.0),
    ]
    .iter()
    .enumerate()
    .map(|(j, &(name, device, gain_db))| {
        #[allow(clippy::cast_precision_loss)]
        let seed = 10.0 + j as f64;
        BusView {
            name: name.to_owned(),
            label: None,
            device: device.to_owned(),
            backup_for: None,
            sample_rate: 48_000,
            gain_db,
            muted: false,
            recall_safe: false,
            eq_on: j != 1,
            eq: if j == 0 {
                let mut bands = pult_core::Band::all_flat();
                bands[0] = bands[0].with_gain(3.0);
                bands[2] = bands[2].with_gain(-4.5);
                bands
            } else {
                pult_core::Band::all_flat()
            },
            eq_now_db: if j == 0 {
                [3.0, 0.0, -4.5, 0.0]
            } else {
                [0.0; 4]
            },
            // The headphones in mono.
            mix: [MixMode::Stereo, MixMode::Mono, MixMode::Stereo][j],
            limit: pult_core::view::LimitSettings {
                on: j != 1,
                ceiling_db: -0.3,
                lookahead_ms: 1.0,
            },
            // The headphones are where one listens.
            monitor: j == 1,
            minus: None,
            // The stream bus with its bus compressor at work, half parallel.
            comp: [0.0, 0.0, 3.0][j],
            comp_mix: [100.0, 100.0, 50.0][j],
            comp_hpf_hz: [20.0, 20.0, 120.0][j],
            delay_ms: 0.0,
            rings: vec![pult_core::view::RingView { input: 0, ms: 48.5 }],
            device_latency_ms: Some(41.7),
            // The headphones dimmed.
            dim: j == 1,
            dim_db: 20.0,
            comp_reduction_db: [0.0, 0.0, 2.4][j],
            // The stream bus is recorded.
            recording: (j == 2).then(|| pult_core::view::RecordingView {
                seconds: 754.0,
                missing_s: 0.0,
                file: "B1 2026-12-25 14-30-05.wav".to_owned(),
            }),
            multiband: showcase_multiband(j),
            multiband_reduction_db: [[0.0; 3], [0.0; 3], [3.1, 0.0, 0.6]][j],
            // The stream bus at the loudness of a streaming platform.
            loudness: LoudnessView {
                short_term_lufs: Some([-19.2, -23.5, -14.1][j]),
                integrated_lufs: Some([-20.0, -24.0, -14.0][j]),
                ..LoudnessView::default()
            },
            limited_db: if j == 0 { 2.5 } else { 0.0 },
            present: true,
            peak_db: Some((-10.0 + gain_db + wobble(seed, t) * 6.0).min(0.0)),
            clipped: 0,
        }
    })
    .collect()
}

fn showcase(t: f64) -> MixerView {
    let inputs = showcase_inputs(t);
    let buses = showcase_buses(t);
    MixerView {
        elapsed: Duration::from_secs(2 * 3600 + 14 * 60 + 7) + Duration::from_secs_f64(t),
        dropouts_per_hour: 0.4,
        glitches: 1,
        meter_point: MeterPoint::PostFader,
        inputs,
        buses,
        events: Vec::new(),
        profile: Some(PathBuf::from(r"C:\Users\me\pult\studio.toml")),
        scenes: Vec::new(),
        vcas: Vec::new(),
        midi: None,
        talk: false,
        pfl: false,
        on_new_rate: pult_core::OnNewRate::Rebuild,
        rate_questions: Vec::new(),
    }
}

/// The events of the showcase, delivered with the first view as a desk would.
fn first_events() -> Vec<EventView> {
    vec![
        EventView {
            elapsed: Duration::from_secs(5112),
            kind: pult_core::view::EventKind::Lost,
            text: "[7] USB Mic is gone".to_owned(),
        },
        EventView {
            elapsed: Duration::from_secs(7980),
            kind: pult_core::view::EventKind::Back,
            text: "A1 Scarlett 2i2 is back".to_owned(),
        },
    ]
}

/// How many renders are running (see [`one_render_at_a_time`]).
static RENDERING: AtomicUsize = AtomicUsize::new(0);
/// The most that ran together.
static PEAK: AtomicUsize = AtomicUsize::new(0);
static GATE: Mutex<()> = Mutex::new(());

/// Held by a test from building its `Harness` to its last snapshot. Every `Harness` brings up its own wgpu
/// device (WARP on Windows, whose `dxilconv.dll` translates the shaders); under load several at once crashed in
/// it once and ran into `egui_kittest`'s 10 s wait another time, so one device works at a time. The tests of
/// the other test programs run one after the other anyway (cargo starts one test binary at a time).
fn one_render_at_a_time() -> impl Drop {
    struct Turn(#[allow(dead_code)] MutexGuard<'static, ()>);
    impl Drop for Turn {
        fn drop(&mut self) {
            RENDERING.fetch_sub(1, Ordering::SeqCst);
        }
    }
    // A test that failed while holding the gate poisons it; the next one still has the gate to itself.
    let gate = GATE
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    let now = RENDERING.fetch_add(1, Ordering::SeqCst) + 1;
    PEAK.fetch_max(now, Ordering::SeqCst);
    Turn(gate)
}

/// Four threads ask for the gate and hold it a moment each: never two inside together. Without the `Mutex`
/// in [`one_render_at_a_time`] the peak is 4.
#[test]
fn renders_one_at_a_time() {
    let threads: Vec<_> = (0..4)
        .map(|_| {
            std::thread::spawn(|| {
                let _turn = one_render_at_a_time();
                std::thread::sleep(Duration::from_millis(60));
            })
        })
        .collect();
    for t in threads {
        t.join().expect("thread");
    }
    assert_eq!(PEAK.load(Ordering::SeqCst), 1, "two renders ran together");
}

#[test]
fn channel_strip() {
    let _turn = one_render_at_a_time();
    let mut meters = Meters::default();
    let mut frame = 0_u32;
    let mut harness = Harness::builder()
        .with_size(vec2(318.0, 640.0))
        .with_pixels_per_point(2.0)
        .build_ui(move |ui| {
            Theme::current().apply(ui.ctx());
            let now = START + f64::from(frame) * STEP;
            frame += 1;
            let view = showcase(now);
            let m = &Theme::current().metrics;
            let p = &Theme::current().palette;
            let full = ui.max_rect();
            ui.painter().rect_filled(full, 0.0, p.base);
            meters.fit(&view);
            let mut values = Values::new(&view);
            let mut show = |ui: &mut _, rect, element: layout::Element| {
                let Control::Strip(strip) = element.control else {
                    unreachable!("the layout builds strips");
                };
                strip::show(ui, rect, &strip, &mut values, &mut meters, now);
            };
            let top = full.top() + 10.0;
            let height = full.height() - 20.0;
            for (slot, index) in [1_usize, 2].into_iter().enumerate() {
                #[allow(clippy::cast_precision_loss)]
                let x = full.left() + 10.0 + slot as f32 * (m.strip_width + m.strip_gap);
                let rect = Rect::from_min_size(pos2(x, top), vec2(m.strip_width, height));
                show(ui, rect, layout::input_strip(index, &view));
            }
            let x = full.left() + 10.0 + 2.0 * (m.strip_width + m.strip_gap) + 6.0;
            let rect = Rect::from_min_size(pos2(x, top), vec2(m.bus_strip_width, height));
            show(ui, rect, layout::bus_strip(0));
        });
    harness.run_steps(FRAMES);
    harness.snapshot("channel_strip");
}

/// The whole window on `tab`, with one refused action in the log.
fn console_shot(tab: Tab, name: &str) {
    let _turn = one_render_at_a_time();
    let mut state = ConsoleState::default();
    state.tab = tab;
    let mut frame = 0_u32;
    let mut harness = Harness::builder()
        .with_size(vec2(1280.0, 760.0))
        .with_pixels_per_point(1.5)
        .build_ui(move |ui| {
            Theme::current().apply(ui.ctx());
            let now = START + f64::from(frame) * STEP;
            let mut view = showcase(now);
            if frame == 0 {
                view.events = first_events();
            }
            if frame == 1 {
                state.refused(
                    Duration::from_secs(8040),
                    "[3] would feed no bus; mute it instead",
                );
            }
            frame += 1;
            let _ = console::show(ui, &view, &mut state, now);
        });
    harness.run_steps(FRAMES);
    harness.snapshot(name);
}

#[test]
#[cfg_attr(
    not(windows),
    ignore = "the pictures are of Windows: its fonts, its renderer"
)]
fn console_overview() {
    console_shot(Tab::Console, "console_overview");
}

/// The window on `tab` while A1 plays on its backup.
fn backup_harness(tab: Tab) -> Harness<'static> {
    let mut view = showcase(START);
    view.buses[0].device = "Realtek Speakers".into();
    view.buses[0].backup_for = Some("Scarlett 2i2".to_owned());
    let mut state = ConsoleState::default();
    state.tab = tab;
    let mut harness = Harness::builder()
        .with_size(vec2(1280.0, 760.0))
        .with_pixels_per_point(1.5)
        .build_ui(move |ui| {
            Theme::current().apply(ui.ctx());
            let _ = console::show(ui, &view, &mut state, START);
        });
    harness.run_steps(4);
    harness
}

/// A bus on its backup says so in words in its strip, for as long as it plays there.
#[test]
#[cfg_attr(
    not(windows),
    ignore = "the pictures are of Windows: its fonts, its renderer"
)]
fn console_backup() {
    let _turn = one_render_at_a_time();
    let mut harness = backup_harness(Tab::Console);
    assert_eq!(harness.get_all_by_label("ON BACKUP").count(), 1);
    assert_eq!(harness.get_all_by_label("OUTPUT").count(), 2);
    harness.snapshot("console_backup");
}

/// The same at the head of its column. That is painted, not a widget: only the picture shows it.
#[test]
#[cfg_attr(
    not(windows),
    ignore = "the pictures are of Windows: its fonts, its renderer"
)]
fn matrix_backup() {
    let _turn = one_render_at_a_time();
    backup_harness(Tab::Matrix).snapshot("matrix_backup");
}

/// VCAs between the inputs and the buses: one is muted, and its members say so.
#[test]
#[cfg_attr(
    not(windows),
    ignore = "the pictures are of Windows: its fonts, its renderer"
)]
fn console_vcas() {
    let _turn = one_render_at_a_time();
    let mut view = showcase(START);
    let vca = |name: &str, gain_db, muted, inputs: &[usize]| pult_core::view::VcaView {
        name: name.to_owned(),
        gain_db,
        muted,
        recall_safe: muted,
        inputs: inputs.to_vec(),
        buses: Vec::new(),
    };
    view.inputs[1].recall_safe = true;
    view.vcas = vec![
        vca("Voices", -4.5, false, &[0, 1]),
        vca("Everything", 0.0, true, &[1, 2, 3, 4, 5]),
    ];
    let mut state = ConsoleState::default();
    let mut harness = Harness::builder()
        .with_size(vec2(1280.0, 760.0))
        .with_pixels_per_point(1.5)
        .build_ui(move |ui| {
            Theme::current().apply(ui.ctx());
            let _ = console::show(ui, &view, &mut state, START);
        });
    harness.run_steps(4);
    harness.snapshot("console_vcas");
}

#[test]
#[cfg_attr(
    not(windows),
    ignore = "the pictures are of Windows: its fonts, its renderer"
)]
fn matrix_view() {
    console_shot(Tab::Matrix, "matrix_view");
}

#[test]
#[cfg_attr(
    not(windows),
    ignore = "the pictures are of Windows: its fonts, its renderer"
)]
fn equalizer_view() {
    console_shot(Tab::Equalizer, "equalizer_view");
}

#[test]
#[cfg_attr(
    not(windows),
    ignore = "the pictures are of Windows: its fonts, its renderer"
)]
fn events_view() {
    console_shot(Tab::Events, "events_view");
}

/// The rows of the inputs in the equalizer view: with one bus above them, so they are in the
/// picture (the whole window shows the buses first).
#[test]
#[cfg_attr(
    not(windows),
    ignore = "the pictures are of Windows: its fonts, its renderer"
)]
fn equalizer_inputs() {
    let _turn = one_render_at_a_time();
    let mut view = showcase(0.0);
    view.buses.truncate(1);
    view.inputs.truncate(2);
    for input in &mut view.inputs {
        input.buses.retain(|&bus| bus == 0);
    }
    // The second one is ducked by the first, and is down now.
    view.inputs[1]
        .duck
        .apply(pult_core::duck::DuckChange::Key(1));
    view.inputs[1].duck_reduction_db = 9.5;
    // The bus is held back, to line it up with another.
    view.buses[0].delay_ms = 12.5;
    // The first one compresses by the top of its own sound only.
    view.inputs[0].sidechain.hpf_hz = 4000.0;
    // And its de-esser takes its sibilants down now.
    view.inputs[0].deess.threshold_db = -28.0;
    view.inputs[0].deess_reduction_db = 6.5;
    // Its compressor has own values, its gate is where the knob has it.
    view.inputs[0].own.apply(
        pult_core::own_values::DynamicsParam::CompRatio.change(6.0),
        0.0,
        0.0,
    );
    let opened = format!("{} gate and compressor values", view.inputs[0].shown_name());
    // Its third band is dynamic and half way in; the last band of the bus too, and at rest.
    view.inputs[0].eq[2].threshold_db = -30.0;
    view.inputs[0].eq_now_db[2] = 1.4;
    view.buses[0].eq[3] = pult_core::Band {
        gain_db: -6.0,
        threshold_db: -24.0,
        ..view.buses[0].eq[3]
    };
    view.buses[0].eq_now_db[3] = 0.0;
    let mut harness = Harness::builder()
        .with_size(vec2(2000.0, 1540.0))
        .with_pixels_per_point(1.5)
        .build_ui(move |ui| {
            Theme::current().apply(ui.ctx());
            let base = Theme::current().palette.base;
            eframe::egui::CentralPanel::default()
                .frame(eframe::egui::Frame::new().fill(base))
                .show(ui, |ui| {
                    let mut actions = Vec::new();
                    pult_app::equalizer::show(ui, &view, &mut actions);
                });
        });
    harness.run_steps(2);
    harness.get_by_label(&opened).click_accesskit();
    harness.run_steps(4);
    harness.snapshot("equalizer_inputs");
}

#[test]
fn start_screen() {
    let _turn = one_render_at_a_time();
    let mut harness = Harness::builder()
        .with_size(vec2(1280.0, 760.0))
        .with_pixels_per_point(1.5)
        .build_ui(|ui| {
            Theme::current().apply(ui.ctx());
            let base = Theme::current().palette.base;
            eframe::egui::CentralPanel::default()
                .frame(eframe::egui::Frame::new().fill(base))
                .show(ui, |ui| {
                    pult_app::start::screen(
                        ui,
                        Some(std::path::Path::new(r"C:\Users\me\pult\studio.toml")),
                        Some("input \"Analogue 1 + 2\": no capture device matches"),
                    )
                });
        });
    harness.run_steps(4);
    harness.snapshot("start_screen");
}

#[test]
#[cfg_attr(
    not(windows),
    ignore = "the pictures are of Windows: its fonts, its renderer"
)]
fn options_dialog() {
    let _turn = one_render_at_a_time();
    let mut harness = Harness::builder()
        .with_size(vec2(1280.0, 760.0))
        .with_pixels_per_point(1.5)
        .build_ui(|ui| {
            Theme::current().apply(ui.ctx());
            let base = Theme::current().palette.base;
            eframe::egui::CentralPanel::default()
                .frame(eframe::egui::Frame::new().fill(base))
                .show(ui, |ui| {
                    let start = pult_app::settings::AutoStart {
                        on: true,
                        mode: pult_app::settings::StartMode::Window,
                    };
                    let view = showcase(START);
                    let _ = pult_app::options::show(ui, start, None, Some(&view));
                });
        });
    harness.run_steps(4);
    harness.snapshot("options_dialog");
}

#[test]
#[cfg_attr(
    not(windows),
    ignore = "the pictures are of Windows: its fonts, its renderer"
)]
fn new_rate_dialog() {
    let _turn = one_render_at_a_time();
    let format = |rate| pult_core::Format { rate, channels: 2 };
    let asked = pult_core::RateQuestion {
        target: pult_core::control::Target::Bus(0),
        label: "A1 Speakers (Scarlett 2i2)".to_owned(),
        was: format(48_000),
        now: format(44_100),
        declined: false,
    };
    let mut harness = Harness::builder()
        .with_size(vec2(1280.0, 760.0))
        .with_pixels_per_point(1.5)
        .build_ui(move |ui| {
            Theme::current().apply(ui.ctx());
            let base = Theme::current().palette.base;
            eframe::egui::CentralPanel::default()
                .frame(eframe::egui::Frame::new().fill(base))
                .show(ui, |ui| {
                    let _ = pult_app::newrate::ask(ui, &asked);
                });
        });
    harness.run_steps(4);
    harness.snapshot("new_rate_dialog");
}

#[test]
fn tray_hint() {
    let _turn = one_render_at_a_time();
    let mut harness = Harness::builder()
        .with_size(vec2(1280.0, 760.0))
        .with_pixels_per_point(1.5)
        .build_ui(|ui| {
            Theme::current().apply(ui.ctx());
            let base = Theme::current().palette.base;
            eframe::egui::CentralPanel::default()
                .frame(eframe::egui::Frame::new().fill(base))
                .show(ui, |ui| {
                    let _ = pult_app::tray::hint(ui);
                });
        });
    harness.run_steps(4);
    harness.snapshot("tray_hint");
}
