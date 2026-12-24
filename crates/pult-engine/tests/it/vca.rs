//! VCA groups in the whole route, rendered without devices: members play at their own fader plus
//! their VCAs from the first callback on, a mute of a VCA is not a mute of its members, and the
//! faders of the members stay as they are.

use pult_core::control::{Command, Target};
use pult_core::vca::VcaChange;
use pult_engine::{Offline, profile};

/// Two inputs on two buses, each input with a bus of its own, so a bus is what its input plays.
const PROFILE: &str = r#"
latency_ms = 20

[[bus]]
name = "A"
device = "offline a"
limit_on = false

[[bus]]
name = "B"
device = "offline b"
limit_on = false

[[input]]
device = "one"
buses = ["A"]

[[input]]
device = "two"
buses = ["B"]

[[vca]]
name = "Both"
inputs = [1, 2]

[[vca]]
name = "Second"
inputs = [2]

[[vca]]
name = "Out"
buses = ["A"]
"#;

fn offline(profile: &str) -> Offline {
    let spec = profile::parse(profile).expect("valid profile");
    Offline::new(&spec, 48_000, 1).expect("the route builds")
}

/// The last sample of both buses after `callbacks` callbacks of both inputs at 0.1.
fn last(o: &mut Offline, callbacks: usize) -> (f32, f32) {
    let sound = vec![0.1; 480];
    let mut out = (0.0, 0.0);
    for _ in 0..callbacks {
        let outs = o.process(&[&sound, &sound], 480);
        out = (
            *outs[0].last().expect("a callback"),
            *outs[1].last().expect("a callback"),
        );
    }
    out
}

fn vca(o: &mut Offline, name: &str, change: VcaChange) -> Vec<String> {
    o.running()
        .apply(&Command::Vca(name.to_owned(), change))
        .expect("a vca there is")
}

fn gain(o: &mut Offline, target: Target, db: f32) {
    let command = Command::Gain(target, db, 0);
    o.running().apply(&command).expect("a gain in range");
}

/// Whether `got` is 0.1 turned by `db`.
fn plays_at(got: f32, db: f32) -> bool {
    let wanted = 0.1 * 10_f32.powf(db / 20.0);
    (got - wanted).abs() < 1e-3 * wanted.max(0.1)
}

#[test]
fn members_play_at_their_fader_plus_the_sum_of_their_vcas() {
    let mut o = offline(PROFILE);
    let (a, b) = last(&mut o, 60);
    assert!(plays_at(a, 0.0) && plays_at(b, 0.0), "{a} {b}");

    gain(&mut o, Target::Input(1), -2.0);
    assert_eq!(
        vca(&mut o, "both", VcaChange::Gain(-6.0, 0)),
        ["vca Both: gain -6.0 dB"]
    );
    vca(&mut o, "Second", VcaChange::Gain(4.0, 0));
    let (a, b) = last(&mut o, 60);
    assert!(plays_at(a, -6.0) && plays_at(b, -4.0), "{a} {b}");

    // Moving a member's own fader keeps its VCAs in, and a bus follows its VCA too.
    gain(&mut o, Target::Input(0), 3.0);
    vca(&mut o, "Out", VcaChange::Gain(-5.0, 0));
    let (a, _) = last(&mut o, 60);
    assert!(plays_at(a, -8.0), "{a}");

    // The faders of the members stayed where they were put.
    let now = o.running().current();
    let faders = [now.inputs[0].gain_db, now.inputs[1].gain_db];
    assert!((faders[0] - 3.0).abs() < 1e-6 && (faders[1] + 2.0).abs() < 1e-6);
    assert!(now.buses[0].gain_db.abs() < 1e-6);
}

#[test]
fn a_fader_all_the_way_down_is_not_brought_up_by_a_vca() {
    let mut o = offline(PROFILE);
    gain(&mut o, Target::Input(0), -96.0);
    vca(&mut o, "Both", VcaChange::Gain(24.0, 0));
    vca(&mut o, "Out", VcaChange::Gain(24.0, 0));
    let (a, _) = last(&mut o, 60);
    // With the 24 dB of the bus this is 2.5e-5; adding the VCA up would make it 4e-4.
    assert!(a.abs() < 4e-5, "{a}");
    // And the other way round: a VCA all the way down is silence whatever a member says.
    gain(&mut o, Target::Input(1), 24.0);
    vca(&mut o, "Both", VcaChange::Gain(-96.0, 0));
    vca(&mut o, "Second", VcaChange::Gain(24.0, 0));
    let (_, b) = last(&mut o, 60);
    assert!(b.abs() < 1e-5, "{b}");
}

#[test]
fn the_mute_of_a_vca_leaves_the_mutes_of_its_members_alone() {
    let mut o = offline(PROFILE);
    let mute = |o: &mut Offline, muted| {
        let said = o.running().apply(&Command::Mute(Target::Input(1), muted));
        said.expect("an input there is").remove(0)
    };
    mute(&mut o, true);
    vca(&mut o, "Both", VcaChange::Mute(true));
    let (a, b) = last(&mut o, 60);
    assert!(a.abs() < 1e-6 && b.abs() < 1e-6, "{a} {b}");

    // Unmuting the VCA brings back only who is not muted itself.
    vca(&mut o, "Both", VcaChange::Mute(false));
    let (a, b) = last(&mut o, 60);
    assert!(plays_at(a, 0.0) && b.abs() < 1e-6, "{a} {b}");
    assert!(o.running().current().inputs[1].muted);

    // Unmuting a member under a muted VCA does not make it heard, and the answer says why.
    vca(&mut o, "Second", VcaChange::Mute(true));
    let said = mute(&mut o, false);
    assert!(
        said.ends_with("unmuted, still muted by vca Second"),
        "{said}"
    );
    let (_, b) = last(&mut o, 60);
    assert!(b.abs() < 1e-6, "{b}");
    let show = o.running().apply(&Command::Show).expect("show");
    assert!(show[1].ends_with("  muted by vca Second"), "{show:?}");
    assert!(show.contains(&"vca Second  gain 0.0 dB  over [2]  muted".to_owned()));

    // The same for a bus.
    vca(&mut o, "Out", VcaChange::Mute(true));
    let (a, _) = last(&mut o, 60);
    assert!(a.abs() < 1e-6, "{a}");
    vca(&mut o, "Out", VcaChange::Mute(false));
    let (a, _) = last(&mut o, 60);
    assert!(plays_at(a, 0.0), "{a}");
}

#[test]
fn a_route_starts_with_its_vcas_in() {
    let set = PROFILE
        .replace("name = \"Both\"", "name = \"Both\"\ngain_db = -20")
        .replace("name = \"Second\"", "name = \"Second\"\nmute = true")
        .replace("name = \"Out\"", "name = \"Out\"\ngain_db = -10");
    let mut o = offline(&set);
    let sound = vec![0.1; 480];
    let mut loudest = (0.0_f32, 0.0_f32);
    for _ in 0..60 {
        let outs = o.process(&[&sound, &sound], 480);
        let peak = |bus: &[f32]| bus.iter().fold(0.0_f32, |peak, s| peak.max(s.abs()));
        loudest = (loudest.0.max(peak(&outs[0])), loudest.1.max(peak(&outs[1])));
    }
    // Not even the first callbacks are louder.
    assert!(plays_at(loudest.0, -30.0), "{loudest:?}");
    assert!(loudest.1 < 1e-6, "{loudest:?}");

    let muted = PROFILE.replace("name = \"Out\"", "name = \"Out\"\nmute = true");
    let (a, b) = last(&mut offline(&muted), 60);
    assert!(a.abs() < 1e-6 && plays_at(b, 0.0), "{a} {b}");
}

#[test]
fn dim_and_talkback_go_on_top_of_a_vca() {
    let mut o = offline(&PROFILE.replace(
        "device = \"two\"\nbuses = [\"B\"]",
        "device = \"two\"\nbuses = [\"B\"]\ntalkback = true",
    ));
    vca(&mut o, "Out", VcaChange::Gain(-6.0, 0));
    o.running().apply(&Command::Dim(0, true)).expect("dim");
    let (a, b) = last(&mut o, 60);
    assert!(plays_at(a, -26.0) && b.abs() < 1e-6, "{a} {b}");
    // A VCA that is unmuted does not open a microphone nobody talks into.
    vca(&mut o, "Second", VcaChange::Mute(true));
    vca(&mut o, "Second", VcaChange::Mute(false));
    let (_, b) = last(&mut o, 60);
    assert!(b.abs() < 1e-6, "{b}");
    o.running().apply(&Command::Talk(true)).expect("talk");
    let (_, b) = last(&mut o, 60);
    assert!(plays_at(b, 0.0), "{b}");
    // Muted by its VCA it is silent even then.
    vca(&mut o, "Second", VcaChange::Mute(true));
    let (_, b) = last(&mut o, 60);
    assert!(b.abs() < 1e-6, "{b}");
}

#[test]
fn a_send_before_the_fader_does_not_follow_a_vca() {
    let mut o = offline(&PROFILE.replace(
        "device = \"one\"\nbuses = [\"A\"]",
        "device = \"one\"\nbuses = [\"A\", \"B\"]\nsends = [{ bus = \"B\", gain_db = 0, pre = true }]",
    ));
    o.running()
        .apply(&Command::Mute(Target::Input(1), true))
        .expect("mute");
    vca(&mut o, "Both", VcaChange::Gain(-12.0, 0));
    let (a, b) = last(&mut o, 60);
    assert!(plays_at(a, -12.0) && plays_at(b, 0.0), "{a} {b}");
}

#[test]
fn a_vca_takes_its_time_and_refuses_what_does_not_fit() {
    let mut o = offline(PROFILE);
    last(&mut o, 60);
    // 200 ms are 20 callbacks: after 10 it is on the way.
    let said = vca(&mut o, "Both", VcaChange::Gain(-20.0, 200));
    assert_eq!(said, ["vca Both: gain -20.0 dB over 200 ms"]);
    let (a, _) = last(&mut o, 10);
    assert!(a < 0.095 && a > 0.015, "{a}");
    let (a, _) = last(&mut o, 30);
    assert!(plays_at(a, -20.0), "{a}");

    let mut refused = |name: &str, change| {
        let command = Command::Vca(name.to_owned(), change);
        o.running().apply(&command).expect_err("refused")
    };
    let why = refused("Drums", VcaChange::Mute(true));
    assert!(why.contains("VCAs: Both, Second, Out"), "{why}");
    let why = refused("Both", VcaChange::Gain(24.5, 0));
    assert!(why.contains("gain must be"), "{why}");
    let why = refused("Both", VcaChange::Gain(f32::NAN, 0));
    assert!(why.contains("gain must be"), "{why}");
    let why = refused("Both", VcaChange::Gain(0.0, u32::MAX));
    assert!(why.contains("ms"), "{why}");
    // What was refused changed nothing.
    assert!((o.running().current().vcas[0].gain_db + 20.0).abs() < 1e-6);
}

/// [`PROFILE`] with a scene that names both inputs, bus A and two VCAs.
fn with_scene(blend: &str) -> String {
    format!(
        r#"{PROFILE}
[[scene]]
name = "Quiet"
{blend}

[[scene.vca]]
vca = "both"
gain_db = -10

[[scene.vca]]
vca = "Out"
mute = true

[[scene.input]]
input = 1
gain_db = -3
pan = 0.5
gate = 2
buses = ["A", "B"]

[[scene.input]]
input = 2
gain_db = -4

[[scene.bus]]
bus = "B"
gain_db = -1
eq_on = false
"#
    )
}

fn scene(o: &mut Offline) -> Vec<String> {
    o.running()
        .apply(&Command::Scene("quiet".to_owned()))
        .expect("a scene there is")
}

fn safe(o: &mut Offline, target: Target) {
    let said = o.running().apply(&Command::Safe(target, true));
    assert!(said.expect("safe")[0].contains("recall safe, scenes leave it alone"));
}

#[test]
fn a_scene_sets_a_vca_and_its_members_follow() {
    let mut o = offline(&with_scene(""));
    assert_eq!(scene(&mut o), ["scene Quiet"]);
    let now = o.running().current();
    assert!((now.vcas[0].gain_db + 10.0).abs() < 1e-6 && !now.vcas[0].muted);
    assert!(now.vcas[2].muted && now.vcas[2].gain_db.abs() < 1e-6);
    vca(&mut o, "Out", VcaChange::Mute(false));
    // Input 1 now feeds both buses; muted, only input 2 is left on B: -4 -10 -1.
    let command = Command::Mute(Target::Input(0), true);
    o.running().apply(&command).expect("mute");
    let (_, b) = last(&mut o, 60);
    assert!(plays_at(b, -15.0), "{b}");
}

#[test]
fn a_scene_takes_a_vca_along_in_its_own_time() {
    let mut o = offline(&with_scene("blend_ms = 400"));
    safe(&mut o, Target::Input(0));
    safe(&mut o, Target::Input(1));
    safe(&mut o, Target::Bus(1));
    last(&mut o, 60);
    scene(&mut o);
    let (a, b) = last(&mut o, 20);
    // Half way in both the fader and the mute.
    assert!(b < 0.095 && b > 0.035, "{b}");
    assert!(a < 0.095 && a > 0.005, "{a}");
    let (a, b) = last(&mut o, 60);
    assert!(a.abs() < 1e-6 && plays_at(b, -10.0), "{a} {b}");
}

#[test]
fn a_scene_leaves_alone_what_is_recall_safe_and_says_so() {
    let mut o = offline(&with_scene(""));
    let before = o.running().current();
    safe(&mut o, Target::Input(1));
    safe(&mut o, Target::Bus(1));
    let said = vca(&mut o, "Out", VcaChange::Safe(true));
    assert_eq!(said, ["vca Out: recall safe, scenes leave it alone"]);
    let said = scene(&mut o);
    assert_eq!(
        said,
        [
            "scene Quiet",
            "left alone, recall safe: [2] two, B, vca Out",
            "recall safe, but still following vca Both: [2] two",
        ]
    );
    let now = o.running().current();
    assert!((now.inputs[1].gain_db - before.inputs[1].gain_db).abs() < 1e-6);
    assert!(now.buses[1].gain_db.abs() < 1e-6 && now.buses[1].eq_on);
    assert!(!now.vcas[2].muted);
    // Who is not safe follows the scene.
    assert!((now.inputs[0].gain_db + 3.0).abs() < 1e-6);
    // And the safe input is heard with the VCA the scene moved.
    let command = Command::Mute(Target::Input(0), true);
    o.running().apply(&command).expect("mute");
    let (_, b) = last(&mut o, 60);
    assert!(plays_at(b, -10.0), "{b}");

    // No longer safe, the next recall takes it along; by hand it moved all the time.
    let command = Command::Safe(Target::Input(1), false);
    let said = o.running().apply(&command).expect("no longer safe");
    assert!(said[0].ends_with("no longer recall safe"), "{said:?}");
    gain(&mut o, Target::Input(1), 5.0);
    scene(&mut o);
    assert!((o.running().current().inputs[1].gain_db + 4.0).abs() < 1e-6);
}

#[test]
fn an_input_that_is_safe_keeps_everything_a_scene_names() {
    let mut o = offline(&with_scene(""));
    safe(&mut o, Target::Input(0));
    let before = o.running().current().inputs[0].clone();
    scene(&mut o);
    assert_eq!(o.running().current().inputs[0], before);
}
