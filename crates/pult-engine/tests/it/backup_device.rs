//! A bus changes from its backup device to its own one without a click: it fades out on the one and in on the other.
//! Rendered without devices, in the steps `Running::supervise` takes with real ones; the silence between the two
//! streams is what a listener hears of the change.

use std::f32::consts::TAU;
use std::sync::atomic::Ordering;

use pult_core::Clicks;
use pult_engine::{Offline, profile};

const RATE: u32 = 48_000;
const PERIOD: usize = 480;
const CHANNELS: usize = 2;
const TONE_HZ: f32 = 103.0;

const PROFILE: &str = r#"
latency_ms = 20

[[bus]]
name = "A1"
device = "offline speakers"
backup = "offline headset"
limit_db = -6
delay_ms = 30

[[input]]
device = "tone"
buses = ["A1"]
"#;

/// What the bus plays when it changes its device after `before` callbacks; `fade` as pult does it, or cut.
fn change(before: usize, fade: bool) -> Vec<f32> {
    let spec = profile::parse(PROFILE).expect("the test profile is valid");
    let mut offline = Offline::new(&spec, RATE, 2).expect("the route builds");
    let mut heard = Vec::new();
    let mut phase = 0.0_f32;
    let mut play = |offline: &mut Offline, callbacks: usize| {
        #[allow(clippy::cast_precision_loss)]
        let advance = TAU * TONE_HZ / RATE as f32;
        let mut feed = vec![0.0_f32; PERIOD * CHANNELS];
        for _ in 0..callbacks {
            for frame in feed.as_chunks_mut::<CHANNELS>().0 {
                frame.fill(0.5 * phase.sin());
                phase = (phase + advance) % TAU;
            }
            heard.extend_from_slice(&offline.process(&[&feed], PERIOD)[0]);
        }
    };
    play(&mut offline, before);
    if fade {
        offline.running().fade_out();
        play(&mut offline, 2);
        assert!(offline.running().faded_out());
    }
    offline.suspend(0);
    // Nothing plays while the other stream opens.
    play(&mut offline, 5);
    let controls = &offline.running().buses[0].handle.controls;
    controls.leaving.store(false, Ordering::Release);
    offline.resume(0);
    play(&mut offline, 50);
    heard
}

fn clicks(heard: &[f32]) -> usize {
    Clicks::for_tone(TONE_HZ, RATE).find(heard, CHANNELS).len()
}

#[test]
fn the_change_of_the_device_does_not_click_and_the_sound_comes_back() {
    for before in 50..60 {
        let heard = change(before, true);
        assert_eq!(clicks(&heard), 0, "after {before} callbacks");
        let end = &heard[heard.len() - 10 * PERIOD * CHANNELS..];
        let peak = end.iter().fold(0.0_f32, |peak, s| peak.max(s.abs()));
        assert!(peak > 0.1, "the bus plays again: peak {peak}");
    }
}

#[test]
fn a_change_without_the_fade_clicks() {
    // That the check above can fail: at least one of ten cuts lands inside the wave.
    let clicked: usize = (50..60).map(|before| clicks(&change(before, false))).sum();
    assert!(clicked > 0);
}
