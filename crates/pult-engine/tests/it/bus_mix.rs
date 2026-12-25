//! What a bus does with its two sides, in the whole route, rendered without devices: set by
//! commands and scenes, kept by the profile, and switched without a click.

use std::f32::consts::TAU;

use pult_core::busmix::MixMode;
use pult_core::control::{Command, Target};
use pult_engine::{Offline, profile};

const RATE: u32 = 48_000;
const PERIOD: usize = 480;

const PROFILE: &str = r#"
latency_ms = 20

[[bus]]
name = "A1"
device = "offline A1"
mix = "left"

[[bus]]
name = "A2"
device = "offline A2"

[[input]]
device = "music"
buses = ["A1", "A2"]

[[scene]]
name = "one ear"

[[scene.bus]]
bus = "A2"
mix = "mono"
"#;

struct Route {
    offline: Offline,
    frame: u32,
}

impl Route {
    fn new() -> Self {
        let spec = profile::parse(PROFILE).expect("the profile is valid");
        Self {
            offline: Offline::new(&spec, RATE, 2).expect("the route builds"),
            frame: 0,
        }
    }

    /// What the two buses play in `ms` milliseconds of 100 Hz on the left and 150 Hz, at half the
    /// level, on the right.
    fn play(&mut self, ms: usize) -> [Vec<f32>; 2] {
        let mut heard = [Vec::new(), Vec::new()];
        for _ in 0..ms / 10 {
            let mut feed = Vec::with_capacity(PERIOD * 2);
            for _ in 0..PERIOD {
                #[allow(clippy::cast_precision_loss)]
                let time = self.frame as f32 / RATE as f32;
                self.frame = (self.frame + 1) % RATE;
                feed.push(0.4 * (TAU * 100.0 * time).sin());
                feed.push(0.2 * (TAU * 150.0 * time).sin());
            }
            let out = self.offline.process(&[&feed], PERIOD);
            for (all, bus) in heard.iter_mut().zip(out) {
                all.extend_from_slice(bus);
            }
        }
        heard
    }

    fn apply(&mut self, command: &Command) -> String {
        let said = self.offline.running().apply(command);
        said.expect("the change is taken").join("; ")
    }
}

fn peak(side: usize, heard: &[f32]) -> f32 {
    heard
        .iter()
        .skip(side)
        .step_by(2)
        .fold(0.0, |peak, sample| peak.max(sample.abs()))
}

#[allow(clippy::float_cmp)] // Exactly: both sides come out of the same sum.
fn same_sides(heard: &[f32]) -> bool {
    heard
        .as_chunks()
        .0
        .iter()
        .all(|[left, right]| left == right)
}

fn largest_step(heard: &[f32]) -> f32 {
    [0, 1]
        .into_iter()
        .flat_map(|side| {
            let side: Vec<f32> = heard.iter().copied().skip(side).step_by(2).collect();
            side.windows(2)
                .map(|pair| (pair[1] - pair[0]).abs())
                .collect::<Vec<_>>()
        })
        .fold(0.0, f32::max)
}

#[test]
fn each_bus_mixes_its_own_sides() {
    let mut route = Route::new();
    route.play(300);
    let [a1, a2] = route.play(200);
    assert!(same_sides(&a1), "A1 starts with its left side on both");
    assert!((peak(0, &a1) - 0.4).abs() < 0.01);
    assert!((peak(0, &a2) - 0.4).abs() < 0.01 && (peak(1, &a2) - 0.2).abs() < 0.01);

    assert_eq!(
        route.apply(&Command::BusMix(1, MixMode::Swap)),
        "A2: mix swap"
    );
    route.play(100);
    let [_, a2] = route.play(200);
    assert!((peak(0, &a2) - 0.2).abs() < 0.01 && (peak(1, &a2) - 0.4).abs() < 0.01);
    let shown = route.apply(&Command::Show);
    assert!(shown.contains("mix left") && shown.contains("mix swap"));
    route.apply(&Command::BusMix(1, MixMode::Stereo));
    assert!(!route.apply(&Command::Show).contains("mix stereo"));
}

#[test]
fn no_switch_of_the_mix_clicks() {
    let mut route = Route::new();
    route.play(300);
    for from in MixMode::ALL {
        for to in MixMode::ALL {
            route.apply(&Command::BusMix(1, from));
            route.play(100);
            let before = largest_step(&route.play(100)[1]);
            route.apply(&Command::BusMix(1, to));
            let during = largest_step(&route.play(100)[1]);
            let after = largest_step(&route.play(100)[1]);
            // A glide over 20 ms adds at most 0.6/960 a frame to what the tones do themselves.
            assert!(
                during <= before.max(after) + 0.001,
                "{from:?} to {to:?}: a step of {during}, {before} before and {after} after"
            );
        }
    }
}

#[test]
fn a_scene_sets_the_mix_and_a_safe_bus_keeps_its_own() {
    let mut route = Route::new();
    route.apply(&Command::Scene("one ear".to_owned()));
    let mixes = |route: &mut Route| {
        let spec = route.offline.running().current();
        [spec.buses[0].mix, spec.buses[1].mix]
    };
    assert_eq!(mixes(&mut route), [MixMode::Left, MixMode::Mono]);
    route.play(100);
    let [_, a2] = route.play(100);
    assert!(same_sides(&a2));

    route.apply(&Command::BusMix(1, MixMode::Stereo));
    route.apply(&Command::Safe(Target::Bus(1), true));
    route.apply(&Command::Scene("one ear".to_owned()));
    assert_eq!(mixes(&mut route), [MixMode::Left, MixMode::Stereo]);
}

#[test]
fn a_profile_keeps_the_mix() {
    let mut spec = profile::parse(PROFILE).expect("valid profile");
    assert_eq!(spec.buses[0].mix, MixMode::Left);
    assert_eq!(spec.scenes[0].buses[0].mix, Some(MixMode::Mono));
    assert_eq!(profile::parse(&profile::render(&spec)).as_ref(), Ok(&spec));
    // A bus that is stereo gets no line, in a new file and in one that is saved over.
    assert_eq!(profile::render(&spec).matches("mix = ").count(), 2);
    assert_eq!(profile::merge(PROFILE, &spec), PROFILE);
    spec.buses[0].mix = MixMode::Stereo;
    spec.buses[1].mix = MixMode::Right;
    // Changed in place: a file written anew would lose what its owner noted in it.
    let noted = format!("# my desk\n{PROFILE}");
    let merged = profile::merge(&noted, &spec);
    assert_eq!(profile::parse(&merged).as_ref(), Ok(&spec), "{merged}");
    assert!(merged.starts_with("# my desk\n"), "{merged}");

    let bad = PROFILE.replace("mix = \"left\"", "mix = \"surround\"");
    let why = profile::parse(&bad).unwrap_err().0;
    assert!(why.contains("surround") && why.contains("mono"), "{why}");
}
