//! An input whose device comes back at another sample rate, or with other channels, plays on at its
//! pitch and with its settings, and nothing else on the route notices.

use pult_core::control::{Command, Target};
use pult_engine::{Offline, profile};

const BUS: u32 = 48_000;
/// Callbacks a second.
const CALLS: u32 = 100;
const PERIOD: usize = (BUS / CALLS) as usize;
const LEVEL: f32 = 0.25;

const PROFILE: &str = r#"
latency_ms = 40

[[bus]]
name = "A1"
device = "speakers"

[[bus]]
name = "A2"
device = "headset"

[[input]]
device = "microphone"
buses = ["A1"]

[[input]]
device = "music"
buses = ["A2"]
"#;

/// A device that plays a tone.
struct Tone {
    hz: f64,
    rate: u32,
    channels: usize,
    frame: u32,
}

impl Tone {
    const fn new(hz: f64, rate: u32, channels: usize) -> Self {
        Self {
            hz,
            rate,
            channels,
            frame: 0,
        }
    }

    fn call(&mut self) -> Vec<f32> {
        let mut data = Vec::new();
        for _ in 0..self.rate / CALLS {
            let turns = f64::from(self.frame) * self.hz / f64::from(self.rate);
            #[allow(clippy::cast_possible_truncation)]
            let sample = (turns.fract() * std::f64::consts::TAU).sin() as f32 * LEVEL;
            data.extend(std::iter::repeat_n(sample, self.channels));
            self.frame += 1;
        }
        data
    }
}

/// The left sides of both buses over `seconds`; no `mic` is one that is gone.
fn play(
    route: &mut Offline,
    mut mic: Option<&mut Tone>,
    music: &mut Tone,
    seconds: f32,
) -> [Vec<f32>; 2] {
    let mut heard = [Vec::new(), Vec::new()];
    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
    for _ in 0..(seconds * CALLS as f32) as usize {
        let spoken = mic.as_mut().map_or_else(Vec::new, |mic| mic.call());
        let out = route.process(&[&spoken, &music.call()], PERIOD);
        for (heard, out) in heard.iter_mut().zip(out) {
            heard.extend(out.iter().step_by(2));
        }
    }
    heard
}

/// The frequency of a tone, from its rises through zero.
#[allow(clippy::cast_precision_loss)]
fn pitch(sound: &[f32]) -> f32 {
    let rises = sound.windows(2).filter(|w| w[0] <= 0.0 && w[1] > 0.0);
    rises.count() as f32 * BUS as f32 / sound.len() as f32
}

fn loudest(sound: &[f32]) -> f32 {
    sound.iter().fold(0.0, |max: f32, s| max.max(s.abs()))
}

/// The biggest step between two samples of a tone of `hz` at `level`.
fn steepest(hz: f32, level: f32) -> f32 {
    level * std::f32::consts::TAU * hz / BUS as f32
}

fn step(sound: &[f32]) -> f32 {
    sound
        .windows(2)
        .map(|w| (w[1] - w[0]).abs())
        .fold(0.0, f32::max)
}

fn assert_tone(sound: &[f32], hz: f32, level: f32, what: &str) {
    assert!(
        (pitch(sound) - hz).abs() < 5.0,
        "{what}: {} Hz",
        pitch(sound)
    );
    assert!(
        (loudest(sound) - level).abs() < 0.02 * level.max(0.25),
        "{what}: a level of {}",
        loudest(sound)
    );
    assert!(step(sound) < steepest(hz, level) * 1.1, "{what}: a click");
}

fn dropouts(route: &mut Offline, input: usize) -> u64 {
    let routes = &route.running().inputs[input].routes;
    routes
        .iter()
        .map(|route| route.stats.underruns.get() + route.stats.resyncs.get())
        .sum()
}

#[test]
fn an_input_at_a_new_rate_keeps_pitch_and_settings_and_the_rest_plays_on() {
    let spec = profile::parse(PROFILE).expect("the test profile is valid");
    let mut route = Offline::new(&spec, BUS, 2).expect("the route builds");
    let mut mic = Tone::new(1000.0, BUS, 2);
    let mut music = Tone::new(440.0, BUS, 2);
    play(&mut route, Some(&mut mic), &mut music, 1.0);
    route
        .running()
        .apply(&Command::Gain(Target::Input(0), -6.0, 0))
        .expect("a gain");
    let level = LEVEL * pult_core::db_to_linear(-6.0);

    for (rate, channels) in [(44_100, 2), (96_000, 1), (48_000, 2)] {
        let what = format!("{rate} Hz, {channels}");
        // Pulled, and back in another format after half a second.
        let [_, rest] = play(&mut route, None, &mut music, 0.5);
        assert_tone(&rest, 440.0, LEVEL, "the music while the mic is gone");
        let before = dropouts(&mut route, 0);
        route.return_at(0, rate, channels).expect("rebuilt");
        mic = Tone::new(1000.0, rate, channels);
        let [spoken, rest] = play(&mut route, Some(&mut mic), &mut music, 3.0);
        assert_tone(&spoken[spoken.len() / 2..], 1000.0, level, &what);
        assert!(
            step(&spoken) < steepest(1000.0, level) * 1.1,
            "{what}: a click"
        );
        assert_tone(&rest, 440.0, LEVEL, "the music beside it");
        assert_eq!(dropouts(&mut route, 0), before, "{what}: a dropout");
        // Its rings hold what they held before, in milliseconds.
        let input = &route.running().inputs[0];
        let waits = input.routes[0].stats.buffered_ms.load();
        assert!((waits - 40.0).abs() < 12.0, "{what}: waits {waits} ms");
        assert_eq!((input.sample_rate, input.channels), (rate, channels));
    }
    assert_eq!(dropouts(&mut route, 1), 0);

    // The controls and the matrix reach the new rings.
    let running = route.running();
    running
        .apply(&Command::Route(0, 1, true))
        .expect("on both buses");
    running
        .apply(&Command::Mute(Target::Input(1), true))
        .expect("no music");
    let [_, both] = play(&mut route, Some(&mut mic), &mut music, 2.0);
    assert_tone(&both[both.len() / 2..], 1000.0, level, "on the other bus");
    let mute = Command::Mute(Target::Input(0), true);
    route.running().apply(&mute).expect("mute");
    let [silent, _] = play(&mut route, Some(&mut mic), &mut music, 0.5);
    assert!(loudest(&silent[silent.len() / 2..]) < 1e-6);
}

#[test]
fn a_device_that_changes_twice_at_once_or_with_a_bus_gone_still_plays() {
    let spec = profile::parse(PROFILE).expect("the test profile is valid");
    let mut route = Offline::new(&spec, BUS, 2).expect("the route builds");
    let mut mic = Tone::new(1000.0, BUS, 2);
    let mut music = Tone::new(440.0, BUS, 2);
    play(&mut route, Some(&mut mic), &mut music, 0.5);
    // Gone again before any callback saw the first change.
    route.return_at(0, 44_100, 2).expect("rebuilt");
    route.return_at(0, 96_000, 2).expect("rebuilt again");
    mic = Tone::new(1000.0, 96_000, 2);
    let [spoken, _] = play(&mut route, Some(&mut mic), &mut music, 2.0);
    assert_tone(&spoken[spoken.len() / 2..], 1000.0, LEVEL, "twice");

    // Its bus is gone, for more changes than wait in its way.
    route.suspend(0);
    for round in 0..20 {
        let rate = [44_100, 48_000][round % 2];
        route
            .return_at(0, rate, 2)
            .expect("nobody has to call back");
        mic = Tone::new(1000.0, rate, 2);
        play(&mut route, Some(&mut mic), &mut music, 0.1);
    }
    route.resume(0);
    let [spoken, _] = play(&mut route, Some(&mut mic), &mut music, 2.0);
    assert_tone(&spoken[spoken.len() / 2..], 1000.0, LEVEL, "after the bus");
}
