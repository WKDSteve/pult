//! Events: a profile may say what happens by itself when a device goes or comes back, or a program
//! begins or ends. All it can do is change to a scene, mute or set a gain, which one hand undoes;
//! nothing saves, stops or starts anything.
//!
//! [`Watch`] decides when, [`Running::supervise`](crate::Running::supervise) does it.

use std::fmt;
use std::time::{Duration, Instant};

use pult_core::control::{Command, Target};
use pult_core::vca::VcaChange;

use crate::{Change, InputKind, RouteSpec, Running};

/// How long a device has to stay as it is before what it does counts as news again. One that
/// comes and goes acts once, and then when it has made up its mind.
pub(crate) const STEADY: Duration = Duration::from_secs(5);

/// What an event waits for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Trigger {
    /// A device stopped.
    DeviceLost,
    /// It plays again.
    DeviceBack,
    /// A program that is an input began.
    ProgramStart,
    /// It ended.
    ProgramEnd,
}

impl Trigger {
    /// Every one of them.
    pub const ALL: [Self; 4] = [
        Self::DeviceLost,
        Self::DeviceBack,
        Self::ProgramStart,
        Self::ProgramEnd,
    ];

    /// Its word in a profile.
    #[must_use]
    pub fn word(self) -> &'static str {
        match self {
            Self::DeviceLost => "device_lost",
            Self::DeviceBack => "device_back",
            Self::ProgramStart => "program_start",
            Self::ProgramEnd => "program_end",
        }
    }

    /// What happened to its source, as a sentence goes on.
    fn said(self) -> &'static str {
        match self {
            Self::DeviceLost => "is gone",
            Self::DeviceBack => "is back",
            Self::ProgramStart => "has started",
            Self::ProgramEnd => "has ended",
        }
    }

    /// Whether it is about programs, not devices.
    #[must_use]
    pub fn is_program(self) -> bool {
        matches!(self, Self::ProgramStart | Self::ProgramEnd)
    }

    fn of(program: bool, here: bool) -> Self {
        match (program, here) {
            (false, false) => Self::DeviceLost,
            (false, true) => Self::DeviceBack,
            (true, true) => Self::ProgramStart,
            (true, false) => Self::ProgramEnd,
        }
    }
}

/// Whose mute or gain an event sets.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum EventTarget {
    /// An input or a bus.
    Strip(Target),
    /// A VCA, by its name.
    Vca(String),
}

/// What an event does.
#[derive(Debug, Clone, PartialEq)]
pub enum EventAction {
    /// Changes to the scene of this name.
    Scene(String),
    /// Mutes or unmutes.
    Mute(EventTarget, bool),
    /// Sets a gain in dB, reached in these milliseconds.
    Gain(EventTarget, f32, u32),
}

impl EventAction {
    /// The command that does it.
    fn command(&self) -> Command {
        match self {
            Self::Scene(name) => Command::Scene(name.clone()),
            Self::Mute(EventTarget::Strip(target), on) => Command::Mute(*target, *on),
            Self::Mute(EventTarget::Vca(name), on) => {
                Command::Vca(name.clone(), VcaChange::Mute(*on))
            }
            Self::Gain(EventTarget::Strip(target), db, ms) => Command::Gain(*target, *db, *ms),
            Self::Gain(EventTarget::Vca(name), db, ms) => {
                Command::Vca(name.clone(), VcaChange::Gain(*db, *ms))
            }
        }
    }
}

/// One event of a profile.
#[derive(Debug, Clone, PartialEq)]
pub struct EventSpec {
    /// What it waits for.
    pub when: Trigger,
    /// The input or bus it is about; `None` for every device, or every program.
    pub of: Option<Target>,
    /// What it does.
    pub action: EventAction,
}

/// One device or program as [`Watch`] knows it.
#[derive(Debug)]
struct Seen {
    here: bool,
    /// What the events were last told.
    told: bool,
    moved: Option<Instant>,
}

/// Which devices and programs are there, and when a change of that is news.
#[derive(Debug, Default)]
pub(crate) struct Watch {
    /// Empty until the first look, which only takes note: what is missing then did not go.
    seen: Vec<Seen>,
}

impl Watch {
    /// Takes who is `here` now and returns the places whose state is news, with that state. A
    /// change after a quiet time is at once; one that follows another waits for [`STEADY`], and is
    /// none if it went back to what the events know.
    fn look(&mut self, here: &[bool], now: Instant) -> Vec<(usize, bool)> {
        if self.seen.len() != here.len() {
            let seen = here.iter().map(|&here| Seen {
                here,
                told: here,
                moved: None,
            });
            self.seen = seen.collect();
            return Vec::new();
        }
        let mut news = Vec::new();
        for (index, (seen, &here)) in self.seen.iter_mut().zip(here).enumerate() {
            let steady = seen
                .moved
                .is_none_or(|moved| now.saturating_duration_since(moved) >= STEADY);
            if seen.here != here {
                seen.here = here;
                seen.moved = Some(now);
            }
            if steady && seen.here != seen.told {
                seen.told = seen.here;
                news.push((index, seen.here));
            }
        }
        news
    }
}

impl RouteSpec {
    fn is_program(&self, place: usize) -> bool {
        let input = self.inputs.get(place);
        input.is_some_and(|input| input.kind == InputKind::Process)
    }
}

impl Running {
    /// Does what the profile says about who came and went since the last look. Nothing while the
    /// events are off, and nothing later for what happened meanwhile.
    pub(crate) fn run_events(&mut self, now: Instant) -> Vec<Change> {
        if !self.spec.events_on || self.spec.events.is_empty() {
            self.watch = Watch::default();
            return Vec::new();
        }
        let present = (self.inputs.iter().map(|input| input.present))
            .chain(self.buses.iter().map(|bus| bus.present));
        // A bus on its backup is heard, but its device is gone.
        let here: Vec<bool> = present
            .enumerate()
            .map(|(place, present)| {
                present && !self.slots.get(place).is_some_and(|slot| slot.on_backup)
            })
            .collect();
        let mut changes = Vec::new();
        for (place, here) in self.watch.look(&here, now) {
            let trigger = Trigger::of(self.spec.is_program(place), here);
            let source = match place.checked_sub(self.inputs.len()) {
                None => Target::Input(place),
                Some(bus) => Target::Bus(bus),
            };
            let events = self.spec.events.iter();
            let due: Vec<Command> = events
                .filter(|event| event.when == trigger && event.of.is_none_or(|of| of == source))
                .map(|event| event.action.command())
                .collect();
            for command in due {
                let did = match self.apply(&command) {
                    Ok(lines) => lines.join("; "),
                    Err(why) => format!("not done: {why}"),
                };
                changes.push(Change::Event {
                    here,
                    what: format!("{} {} -> {did}", self.source_label(place), trigger.said()),
                });
            }
        }
        changes
    }

    /// The input or the bus at `place`, a bus with its own device.
    fn source_label(&self, place: usize) -> String {
        if self.slots.get(place).is_some() {
            self.own_label(place)
        } else {
            self.label(place)
        }
    }

    /// Whether the events of the profile act; `None` when it has none.
    #[must_use]
    pub fn events_on(&self) -> Option<bool> {
        (!self.spec.events.is_empty()).then_some(self.spec.events_on)
    }

    /// Lets the events of the profile act, or no longer. What came or went while they were off
    /// is not made up for.
    pub fn switch_events(&mut self, on: bool) -> Vec<String> {
        self.spec.events_on = on;
        vec![self.events_line()]
    }

    /// `events on, 2 in the profile`.
    pub(crate) fn events_line(&self) -> String {
        let state = if self.spec.events_on { "on" } else { "off" };
        match self.spec.events.len() {
            0 => format!("events {state}, but the profile has no [[event]]"),
            count => format!("events {state}, {count} in the profile"),
        }
    }
}

impl fmt::Display for Trigger {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.word())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Offline, profile};

    const PROFILE: &str = r#"
events_on = true

[[bus]]
name = "A1"
device = "boxes"

[[input]]
device = "mic"
buses = ["A1"]

[[input]]
process = "Spotify"
buses = ["A1"]

[[vca]]
name = "Band"
inputs = [1, 2]

[[scene]]
name = "leise"

[[scene.input]]
input = 2
gain_db = -20

[[event]]
when = "device_lost"
of = 1
scene = "Leise"

[[event]]
when = "device_back"
target = "vca/band"
gain_db = -3

[[event]]
when = "program_start"
of = 2
target = "input/1"
gain_db = -12
ramp_ms = 200

[[event]]
when = "program_end"
target = "input/1"
mute = true

[[event]]
when = "device_lost"
of = "A1"
target = "bus/A1"
mute = true
"#;

    fn running(text: &str) -> Running {
        let spec = profile::parse(text).expect("a valid profile");
        let offline = Offline::new(&spec, 48_000, 2).expect("the route builds");
        offline.into_running()
    }

    fn told(changes: &[Change]) -> Vec<String> {
        changes.iter().map(Change::to_string).collect()
    }

    #[test]
    fn a_change_after_a_quiet_time_is_news_at_once_and_a_flapping_one_when_it_settles() {
        let start = Instant::now();
        let at = |ms: u64| start + Duration::from_millis(ms);
        let mut watch = Watch::default();
        assert_eq!(watch.look(&[true, false], at(0)), [], "the first look");
        assert_eq!(watch.look(&[false, false], at(100)), [(0, false)]);
        // It comes and goes every half second for a minute: not a word.
        for step in 1..120_u64 {
            let here = step % 2 == 1;
            let news = watch.look(&[here, false], at(100 + step * 500));
            assert_eq!(news, [], "step {step}");
        }
        let last = 100 + 119 * 500;
        assert_eq!(watch.look(&[true, false], at(last + 4999)), []);
        assert_eq!(watch.look(&[true, false], at(last + 5000)), [(0, true)]);
        assert_eq!(watch.look(&[true, false], at(last + 20_000)), [], "once");
        // Gone and back within the time: gone is told, back as soon as it is sure.
        assert_eq!(watch.look(&[false, false], at(200_000)), [(0, false)]);
        assert_eq!(watch.look(&[true, false], at(201_000)), []);
        assert_eq!(watch.look(&[true, false], at(206_000)), [(0, true)]);
        // Back at what the events know when it settles: no news.
        assert_eq!(watch.look(&[false, false], at(212_000)), [(0, false)]);
        assert_eq!(watch.look(&[true, false], at(213_000)), []);
        assert_eq!(watch.look(&[false, false], at(214_000)), []);
        assert_eq!(watch.look(&[false, false], at(300_000)), []);
    }

    #[test]
    fn an_event_does_its_action_and_says_both() {
        let mut running = running(PROFILE);
        let now = Instant::now();
        assert_eq!(running.run_events(now), [], "the first look");
        assert_eq!(running.run_events(now), []);

        running.inputs[0].present = false;
        let said = told(&running.run_events(now));
        assert_eq!(said, ["event: [1] mic is gone -> scene leise"]);
        assert!((running.current().inputs[1].gain_db + 20.0).abs() < 1e-6);

        running.inputs[0].present = true;
        let later = now + STEADY;
        let said = told(&running.run_events(later));
        assert_eq!(said.len(), 1, "{said:?}");
        assert!(
            said[0].starts_with("event: [1] mic is back -> "),
            "{said:?}"
        );
        assert!((running.current().vcas[0].gain_db + 3.0).abs() < 1e-6);

        running.inputs[1].present = false;
        let said = told(&running.run_events(later));
        assert_eq!(said, ["event: [2] Spotify has ended -> [1] mic: muted"]);
        assert!(running.current().inputs[0].muted);

        running.inputs[1].present = true;
        let said = told(&running.run_events(later + STEADY));
        assert_eq!(said.len(), 1, "{said:?}");
        assert!(said[0].contains("[2] Spotify has started -> [1] mic: gain -12.0 dB"));

        running.buses[0].present = false;
        let said = told(&running.run_events(later));
        assert_eq!(said, ["event: A1 boxes is gone -> A1: muted"]);
        assert!(running.current().buses[0].muted);
    }

    #[test]
    fn nothing_happens_while_the_events_are_off_and_nothing_is_made_up_for() {
        let mut running = running(&PROFILE.replace("events_on = true", ""));
        let now = Instant::now();
        assert_eq!(running.events_on(), Some(false), "off is the default");
        running.run_events(now);
        running.inputs[0].present = false;
        assert_eq!(running.run_events(now), []);
        let shown = running.apply(&Command::Show).expect("show");
        assert_eq!(
            shown.last().map(String::as_str),
            Some("events off, 5 in the profile")
        );

        let said = running.switch_events(true);
        assert_eq!(said, ["events on, 5 in the profile"]);
        assert_eq!(running.run_events(now), [], "it went before");
        running.buses[0].present = false;
        assert_eq!(running.run_events(now).len(), 1);

        running.switch_events(false);
        running.inputs[1].present = false;
        assert_eq!(running.run_events(now + STEADY), []);
    }

    #[test]
    fn supervise_runs_the_events() {
        let mut running = running(PROFILE);
        running.supervise();
        running.inputs[0].present = false;
        let said = told(&running.supervise());
        assert_eq!(said, ["event: [1] mic is gone -> scene leise"]);
    }
}
