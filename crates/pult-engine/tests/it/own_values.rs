//! The single values of a gate and a compressor in the whole route, rendered without devices: they act beside the
//! knob until it turns, and changing one while something plays does not click.

use std::f32::consts::TAU;

use pult_core::control::{Command, Target};
use pult_core::own_values::{DynamicsParam, OwnDynamics, REPLACED};
use pult_engine::{Offline, profile};

const RATE: u32 = 48_000;
const PERIOD: usize = 480;
const TONE_HZ: f32 = 103.0;
/// The fader of the input while the values change.
const FADER_DB: f32 = -24.0;

const PROFILE: &str = r#"
latency_ms = 20

[[bus]]
name = "A1"
device = "offline A1"

[[input]]
device = "mic"
buses = ["A1"]
"#;

struct Route {
    offline: Offline,
    phase: f32,
}

impl Route {
    fn new() -> Self {
        let spec = profile::parse(PROFILE).expect("the profile is valid");
        Self {
            offline: Offline::new(&spec, RATE, 1).expect("the route builds"),
            phase: 0.0,
        }
    }

    /// What the bus plays in `ms` milliseconds of the tone.
    fn play(&mut self, amplitude: f32, ms: usize) -> Vec<f32> {
        #[allow(clippy::cast_precision_loss)]
        let advance = TAU * TONE_HZ / RATE as f32;
        let mut heard = Vec::new();
        for _ in 0..ms / 10 {
            let mut feed = vec![0.0; PERIOD];
            for sample in &mut feed {
                *sample = amplitude * self.phase.sin();
                self.phase = (self.phase + advance) % TAU;
            }
            heard.extend_from_slice(&self.offline.process(&[&feed], PERIOD)[0]);
        }
        heard
    }

    fn apply(&mut self, command: &Command) -> String {
        let said = self.offline.running().apply(command);
        said.expect("the change is taken").join("; ")
    }
}

fn largest_step(heard: &[f32]) -> f32 {
    heard
        .windows(2)
        .map(|pair| (pair[1] - pair[0]).abs())
        .fold(0.0, f32::max)
}

fn peak(heard: &[f32]) -> f32 {
    heard
        .iter()
        .fold(0.0, |peak, sample| peak.max(sample.abs()))
}

/// Applies `change` in the middle of the tone. No step on the way may be larger than those the
/// tone itself makes before it or long after it, or than `allowed`, by more than the tenth a gain that
/// is on its way adds to a tone.
fn changes_without_a_click(route: &mut Route, amplitude: f32, change: &Command, allowed: f32) {
    let before = largest_step(&route.play(amplitude, 100));
    route.apply(change);
    let change_heard = route.play(amplitude, 300);
    route.play(amplitude, 1500);
    let after = largest_step(&route.play(amplitude, 100));
    let during = largest_step(&change_heard);
    assert!(
        during <= before.max(after).max(allowed) * 1.1 + 1e-6,
        "{change:?} at {amplitude}: a step of {during}, {before} before and {after} after"
    );
}

#[test]
fn no_change_of_a_value_clicks() {
    // One level the gate shuts at some settings and opens at others, and one far above both.
    for amplitude in [0.02, 0.5] {
        for param in DynamicsParam::all() {
            let mut route = Route::new();
            // Each alone: a tone a gate lets in is louder until the compressor has met it, which
            // is what a compressor does and no click.
            let knob = |amount| {
                if param.is_gate() {
                    Command::Gate(0, amount)
                } else {
                    Command::Comp(0, amount)
                }
            };
            route.apply(&knob(5.0));
            // Behind the compressor, so its loudest gain does not reach the limiter of the bus.
            route.apply(&Command::Gain(Target::Input(0), FADER_DB, 0));
            route.play(amplitude, 1000);
            let (low, high) = param.range();
            let middle = low + (high - low) / 3.0;
            for value in [high, low, middle, high, middle, low] {
                changes_without_a_click(
                    &mut route,
                    amplitude,
                    &Command::Dynamics(0, param.change(value)),
                    0.0,
                );
            }
            // The knob takes them back in one go.
            // Its make-up gain may arrive before it turns down: that much louder at most.
            let makeup = pult_core::CompressorParams::simple(8.0).makeup_db;
            let louder =
                amplitude * TAU * TONE_HZ / 48_000.0 * pult_core::db_to_linear(makeup + FADER_DB);
            changes_without_a_click(&mut route, amplitude, &knob(8.0), louder);
        }
    }
}

#[test]
fn own_values_of_a_profile_act_from_the_start() {
    let text = format!("{PROFILE}gate = 2\ngate_threshold_db = -20\n");
    let spec = profile::parse(&text).expect("the profile is valid");
    let mut route = Route {
        offline: Offline::new(&spec, RATE, 1).expect("the route builds"),
        phase: 0.0,
    };
    route.play(0.02, 1000);
    assert_eq!(
        peak(&route.play(0.02, 100)),
        0.0,
        "the knob alone lets it in"
    );
}

#[test]
fn scenes_go_to_own_values_and_back_exactly() {
    let text = format!(
        "{PROFILE}gate = 2\ncomp = 4\ncomp_ratio = 7.3\n\n\
         [[scene]]\nname = \"eigene\"\n[[scene.input]]\ninput = 1\ngate_threshold_db = -33.3\n\
         comp = 1\ncomp_makeup_db = 5.7\n\n\
         [[scene]]\nname = \"regler\"\n[[scene.input]]\ninput = 1\ngate = 2\ncomp = 4\n"
    );
    let spec = profile::parse(&text).expect("the profile is valid");
    let mut route = Route {
        offline: Offline::new(&spec, RATE, 1).expect("the route builds"),
        phase: 0.0,
    };
    let now = |route: &mut Route| {
        let input = &route.offline.running().current().inputs[0];
        (input.gate, input.comp, input.own)
    };
    let of = |scene: usize| spec.scenes[scene].inputs[0].own;
    let own = (0.0, 1.0, of(0));
    assert!(own.2.gate.is_some() && own.2.comp.is_some());

    route.apply(&Command::Scene("eigene".to_owned()));
    assert_eq!(now(&mut route), own, "whatever was there before");
    // It is heard too: -34 dB is under the threshold of the scene, over that of the knob.
    route.play(0.02, 1000);
    assert_eq!(peak(&route.play(0.02, 100)), 0.0);

    route.apply(&Command::Scene("regler".to_owned()));
    let knobs = (2.0, 4.0, OwnDynamics::default());
    assert_eq!(
        now(&mut route),
        knobs,
        "the values of the other scene are gone"
    );
    route.play(0.02, 200);
    assert!(peak(&route.play(0.02, 100)) > 0.01);

    // A knob turned meanwhile replaces them, and the scene brings them back.
    route.apply(&Command::Scene("eigene".to_owned()));
    let said = route.apply(&Command::Comp(0, 9.0));
    assert!(said.contains(REPLACED.trim()), "{said}");
    route.apply(&Command::Scene("eigene".to_owned()));
    assert_eq!(now(&mut route), own);

    // Recall-safe, it keeps what it has.
    route.apply(&Command::Safe(Target::Input(0), true));
    route.apply(&Command::Scene("regler".to_owned()));
    assert_eq!(now(&mut route), own);
}

#[test]
fn a_value_acts_beside_the_knob_until_the_knob_turns() {
    let mut route = Route::new();
    // At 2 the gate opens above -52 dB: the tone at -34 dB passes.
    route.apply(&Command::Gate(0, 2.0));
    route.play(0.02, 1000);
    assert!(peak(&route.play(0.02, 100)) > 0.019);
    let threshold = DynamicsParam::GateThreshold.change(-20.0);
    let said = route.apply(&Command::Dynamics(0, threshold));
    assert!(said.ends_with("gate threshold -20.0 dB"), "{said}");
    route.play(0.02, 1000);
    assert_eq!(
        peak(&route.play(0.02, 100)),
        0.0,
        "shut by its own threshold"
    );
    let shown = route.apply(&Command::Show);
    assert!(
        shown.contains("gate own (threshold -20.0 dB, range"),
        "{shown}"
    );
    // The knob, even where it stood, replaces them and says so, once.
    let said = route.apply(&Command::Gate(0, 2.0));
    assert!(said.ends_with(REPLACED), "{said}");
    route.play(0.02, 1000);
    assert!(peak(&route.play(0.02, 100)) > 0.019, "open again");
    let said = route.apply(&Command::Gate(0, 3.0));
    assert!(!said.contains(REPLACED), "{said}");
    // A value alone switches on what was off.
    route.play(0.5, 500);
    let before = peak(&route.play(0.5, 100));
    route.apply(&Command::Dynamics(
        0,
        DynamicsParam::CompThreshold.change(-40.0),
    ));
    route.play(0.5, 1000);
    let after = peak(&route.play(0.5, 100));
    assert!(after < before * 0.3, "{after} of {before}");
}
