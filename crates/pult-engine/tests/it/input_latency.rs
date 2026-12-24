//! An input with a latency of its own waits that long in its rings; the others wait what the route says.

use pult_engine::{Offline, profile};

const RATE: u32 = 48_000;
const PERIOD: usize = 480;

const PROFILE: &str = r#"
latency_ms = 60

[[bus]]
name = "A1"
device = "speakers"

[[bus]]
name = "A2"
device = "headset"

[[input]]
device = "microphone"
buses = ["A1", "A2"]
latency_ms = 20

[[input]]
device = "music"
buses = ["A1"]
"#;

#[test]
fn an_input_waits_its_own_latency_on_every_bus() {
    let spec = profile::parse(PROFILE).expect("the test profile is valid");
    let mut offline = Offline::new(&spec, RATE, 2).expect("the route builds");
    let feed = vec![0.1_f32; PERIOD * 2];
    // Thirty simulated seconds: a ring starts up to a block above its target, and a surplus inside the band is
    // steered off, not skipped, with a small swing below it.
    for _ in 0..3000 {
        offline.process(&[&feed, &feed], PERIOD);
    }
    let running = offline.running();
    let waits = |input: usize, bus: usize| {
        let route = running.inputs[input].routes.iter().find(|r| r.bus == bus);
        route.expect("the ring").stats.buffered_ms.load()
    };
    for (input, bus, ms) in [(0, 0, 20.0), (0, 1, 20.0), (1, 0, 60.0)] {
        let got = waits(input, bus);
        assert!((got - ms).abs() < 5.0, "input {input}, bus {bus}: {got} ms");
    }
    // `show` names the one that differs.
    let lines = running
        .apply(&pult_core::control::Command::Show)
        .expect("the state")
        .join("\n");
    assert_eq!(lines.matches("latency 20 ms").count(), 1, "{lines}");
}
