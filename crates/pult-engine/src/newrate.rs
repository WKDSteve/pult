//! A device that comes back in another format than its route was made for, after someone changed
//! it in the sound settings or plugged it into another port.
//!
//! An input gets new rings and a new stage: they are made here, on the control thread, and the
//! mixers take the new rings in their callbacks ([`pult_core::doorway`]). The controls, the
//! counters and the routing stay the same objects, so nothing about the input has to be set again.
//! A bus keeps its rate and with it its mixer; its device is opened at that rate, and the audio
//! system converts. What happens at all is the setting of the route ([`OnNewRate`]).

use std::sync::Arc;
use std::time::Instant;

use cpal::SupportedStreamConfig;
use pult_core::control::Target;
use pult_core::newrate::{Format, OnNewRate, RateQuestion, answered, waiting_line};
use pult_core::{InputHandle, InputStage, reconnect};

use crate::slot::{Feed, InputFeed};
use crate::{Change, Error, Running, ring_config};

/// The question about the device of a slot.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Asked {
    was: Format,
    now: Format,
    declined: bool,
}

/// The format of the stream that `config` opens.
pub(crate) fn format_of(config: &SupportedStreamConfig) -> Format {
    Format {
        rate: config.sample_rate(),
        channels: usize::from(config.channels()),
    }
}

impl Running {
    /// Whether the slot `index` may take `device`, whose format is another one than its route was
    /// made for.
    fn may_take(&self, index: usize, device: &str, was: Format, now: Format) -> Result<(), Error> {
        let device = device.to_owned();
        match self.spec.on_new_rate {
            OnNewRate::Rebuild => Ok(()),
            OnNewRate::Ask if self.slots[index].accepted == Some(now) => Ok(()),
            OnNewRate::Ask => Err(Error::NewFormat { device, was, now }),
            OnNewRate::Refuse if now.rate == was.rate => Err(Error::LayoutChanged {
                device,
                channels: now.channels,
                expected: was.channels,
            }),
            OnNewRate::Refuse => Err(Error::RateChanged {
                device,
                rate: now.rate,
                expected: was.rate,
            }),
        }
    }

    /// The format to open the own device `name` of a bus in: `config`, which `at_rate` turns into
    /// the one at the rate the bus runs at.
    pub(crate) fn own_config(
        &self,
        index: usize,
        name: &str,
        config: SupportedStreamConfig,
        at_rate: impl FnOnce(SupportedStreamConfig, u32) -> Result<SupportedStreamConfig, Error>,
    ) -> Result<SupportedStreamConfig, Error> {
        let now = format_of(&config);
        // The channels of a bus may change; its mixer follows them.
        let was = Format {
            rate: self.buses[index - self.inputs.len()].sample_rate,
            ..now
        };
        if now == was {
            return Ok(config);
        }
        match self.may_take(index, name, was, now) {
            Err(err) if self.is_asked(index, now) || !matches!(err, Error::NewFormat { .. }) => {
                Err(err)
            }
            // Asked only where a yes would help: a device that cannot run at the rate of the bus
            // says that instead.
            may => {
                let config = at_rate(config, was.rate)?;
                may.map(|()| config)
            }
        }
    }

    fn is_asked(&self, index: usize, now: Format) -> bool {
        self.slots[index]
            .asked
            .is_some_and(|asked| asked.now == now)
    }

    /// Gets the closed slot of the input `index` ready for its device `name` in the format `now`;
    /// nothing to do when that is what it was made for.
    pub(crate) fn fit_input(&mut self, index: usize, name: &str, now: Format) -> Result<(), Error> {
        let input = &self.inputs[index];
        let was = Format {
            rate: input.sample_rate,
            channels: input.channels,
        };
        if now == was {
            return Ok(());
        }
        self.may_take(index, name, was, now)?;
        // A bus without a device has no callback that would take the ring.
        for slot in &mut self.slots {
            if let Some(mixer) = slot.held_mixer() {
                mixer.take_new_inputs();
            }
        }
        let feed = self.rebuild_input(index, now)?;
        self.slots[index].replace(Feed::Input(Box::new(feed)));
        self.untold.push(Change::NewRate {
            label: format!("[{}] {name}", index + 1),
            now,
            was,
            bus: false,
        });
        Ok(())
    }

    /// Says that the bus of the slot `index` plays on a device whose own rate is another one.
    pub(crate) fn tell_converted(&mut self, index: usize, now: Format) {
        let was = Format {
            rate: self.buses[index - self.inputs.len()].sample_rate,
            ..now
        };
        if now != was {
            self.untold.push(Change::NewRate {
                label: self.own_label(index),
                now,
                was,
                bus: true,
            });
        }
    }

    /// Makes the rings and the stage of the input `index` anew for a device in the format `now`
    /// and hands the new rings to the buses.
    ///
    /// # Errors
    ///
    /// When a bus still has not taken what it got before; the next look tries again.
    pub(crate) fn rebuild_input(&mut self, index: usize, now: Format) -> Result<InputFeed, Error> {
        // Before anything is made: all buses get their ring or none.
        for (desk, bus) in self.doors.iter_mut().zip(&self.buses) {
            if !desk.has_room() {
                return Err(Error::InvalidRoute(format!(
                    "bus {} has not taken its last new input yet",
                    bus.name
                )));
            }
        }
        let own_latency = self.spec.inputs[index].latency_ms;
        let ring = ring_config(now, own_latency.unwrap_or(self.spec.latency_ms));
        let input = &mut self.inputs[index];
        let mut captures = Vec::with_capacity(input.routes.len());
        for route in &input.routes {
            let handle = InputHandle {
                controls: Arc::clone(&input.controls),
                stats: Arc::clone(&route.stats),
                routed: Arc::clone(&route.routed),
                send: Arc::clone(&route.send),
                send_pre: Arc::clone(&route.send_pre),
            };
            let config = pult_core::InputConfig {
                output_rate: self.buses[route.bus].sample_rate,
                ..ring
            };
            let (capture, mixer_input) = reconnect(config, &handle);
            // There is room, and only this thread fills it.
            let _ = self.doors[route.bus].replace(index, mixer_input);
            self.recorders[route.bus].set_channels(index, now.channels);
            captures.push(capture);
        }
        let stage = InputStage::new(Arc::clone(&input.controls), now.channels, now.rate);
        input.sample_rate = now.rate;
        input.channels = now.channels;
        Ok(InputFeed { stage, captures })
    }

    /// Notes what `err` says about the format of the device of the slot `index`: a new question to
    /// tell, or that there is none any more.
    pub(crate) fn ask(&mut self, index: usize, err: &Error) -> Option<Change> {
        let Error::NewFormat { was, now, .. } = *err else {
            self.slots[index].asked = None;
            return None;
        };
        if self.is_asked(index, now) {
            return None;
        }
        self.slots[index].asked = Some(Asked {
            was,
            now,
            declined: false,
        });
        self.question(index).map(Change::Asks)
    }

    fn question(&self, index: usize) -> Option<RateQuestion> {
        let asked = self.slots.get(index)?.asked?;
        let target = match index.checked_sub(self.inputs.len()) {
            None => Target::Input(index),
            Some(bus) => Target::Bus(bus),
        };
        Some(RateQuestion {
            target,
            label: self.own_label(index),
            was: asked.was,
            now: asked.now,
            declined: asked.declined,
        })
    }

    /// The devices that are back in another format and wait for an answer, or got a no.
    #[must_use]
    pub fn rate_questions(&self) -> Vec<RateQuestion> {
        (0..self.slots.len())
            .filter_map(|index| self.question(index))
            .collect()
    }

    /// A line of `show` for each of them.
    pub(crate) fn waiting_lines(&self) -> Vec<String> {
        let line = |asked: &RateQuestion| {
            let (now, was) = (asked.now, asked.was);
            waiting_line(&asked.label, &asked.name(), now, was, asked.declined)
        };
        self.rate_questions().iter().map(line).collect()
    }

    /// Answers the question about the device of `target`; with `rate`, only if it still is about
    /// that one.
    ///
    /// # Errors
    ///
    /// A message when nothing is asked there, or by now something else.
    pub fn take_rate(
        &mut self,
        target: Target,
        rate: Option<u32>,
        accept: bool,
    ) -> Result<Vec<String>, String> {
        let mut asked = self.rate_questions();
        let question = asked.swap_remove(answered(&asked, target, rate)?);
        let index = match target {
            Target::Input(input) => input,
            Target::Bus(bus) => self.inputs.len() + bus,
        };
        let slot = &mut self.slots[index];
        if accept {
            slot.accepted = Some(question.now);
            slot.asked = None;
            slot.look_now(Instant::now());
            return Ok(vec![format!(
                "{}: taken at {}",
                question.label, question.now
            )]);
        }
        if let Some(asked) = &mut slot.asked {
            asked.declined = true;
        }
        Ok(vec![format!("{} stays away", question.label)])
    }

    /// What happens with a device that comes back in another format.
    #[must_use]
    pub fn on_new_rate(&self) -> OnNewRate {
        self.spec.on_new_rate
    }

    /// Sets that. A device that waits for an answer is looked at again.
    pub fn set_on_new_rate(&mut self, on: OnNewRate) -> Vec<String> {
        self.spec.on_new_rate = on;
        let now = Instant::now();
        for slot in &mut self.slots {
            if slot.asked.is_some() || slot.refused.is_some() {
                slot.look_now(now);
            }
        }
        vec![on.line().to_owned()]
    }
}

#[cfg(test)]
mod tests {
    use std::cell::Cell;

    use cpal::{SampleFormat, SupportedBufferSize};
    use pult_core::control::Command;
    use pult_core::{InputControls, Mixer};

    use super::*;
    use crate::slot::Slot;
    use crate::{BusSpec, InputSpec, Offline, Role, RouteSpec, profile};

    const MIC: usize = 0;
    const BUS: usize = 1;

    const fn format(rate: u32, channels: usize) -> Format {
        Format { rate, channels }
    }

    fn config(rate: u32) -> SupportedStreamConfig {
        SupportedStreamConfig::new(2, rate, SupportedBufferSize::Unknown, SampleFormat::F32)
    }

    /// A route of one input and one bus at 48 kHz with closed slots, as when both devices are gone.
    fn gone(on: OnNewRate) -> Running {
        let mut spec: RouteSpec = profile::parse(
            "[[bus]]\nname = \"A1\"\ndevice = \"out\"\n[[input]]\ndevice = \"mic\"\nbuses = \
             [\"A1\"]\n",
        )
        .expect("a profile");
        spec.inputs = vec![InputSpec::new("mic", 0.0, vec![0])];
        spec.buses = vec![BusSpec::new("A1", "out")];
        spec.on_new_rate = on;
        let mut running = Offline::new(&spec, 48_000, 2)
            .expect("the route builds")
            .into_running();
        let now = Instant::now();
        let feed = InputFeed {
            stage: InputStage::new(Arc::new(InputControls::default()), 2, 48_000),
            captures: Vec::new(),
        };
        let (mixer, _handle) = Mixer::new(Vec::new(), 2);
        running.slots = vec![
            Slot::new(Role::Input, "mic", Feed::Input(Box::new(feed)), now),
            Slot::new(Role::Output, "out", Feed::Bus(Box::new(mixer)), now),
        ];
        running
    }

    /// Lets the device of the input come back, and what `supervise` says of it.
    fn mic_back(running: &mut Running, now: Format) -> Option<Change> {
        match running.fit_input(MIC, "mic", now) {
            Ok(()) => running.untold.pop(),
            Err(err) => running.refuse(MIC, "[1] mic".to_owned(), &err),
        }
    }

    #[test]
    fn an_input_in_another_format_is_rebuilt_without_a_question() {
        let mut running = gone(OnNewRate::Rebuild);
        assert_eq!(mic_back(&mut running, format(48_000, 2)), None);
        let told = mic_back(&mut running, format(44_100, 2)).expect("told");
        assert_eq!(
            told.to_string(),
            "[1] mic runs at 44100 Hz instead of 48000 Hz now; its buffers were made anew"
        );
        assert_eq!(running.inputs[MIC].sample_rate, 44_100);
        // The same format again is nothing new, other channels are.
        assert_eq!(mic_back(&mut running, format(44_100, 2)), None);
        let told = mic_back(&mut running, format(44_100, 1)).expect("told");
        assert!(told.to_string().contains("44100 Hz, 1 channel instead of"));
        assert_eq!(running.inputs[MIC].channels, 1);
    }

    #[test]
    fn an_input_in_another_format_stays_away_when_the_route_says_so() {
        let mut running = gone(OnNewRate::Refuse);
        let told = mic_back(&mut running, format(44_100, 2)).expect("told");
        assert!(matches!(told, Change::Refused { .. }));
        assert!(told.to_string().contains("44100 Hz instead of 48000 Hz"));
        assert_eq!(mic_back(&mut running, format(44_100, 2)), None, "once");
        let told = mic_back(&mut running, format(48_000, 1)).expect("told");
        assert!(told.to_string().contains("1 channels instead of 2"));
        assert_eq!(running.inputs[MIC].sample_rate, 48_000);
        assert_eq!(running.rate_questions(), []);
    }

    #[test]
    fn a_question_is_told_once_and_a_yes_takes_the_device() {
        let mut running = gone(OnNewRate::Ask);
        let told = mic_back(&mut running, format(44_100, 2)).expect("told");
        assert_eq!(
            told.to_string(),
            "[1] mic is back at 44100 Hz instead of 48000 Hz; it stays away until you say: rate \
             accept 1, or rate decline 1"
        );
        assert_eq!(mic_back(&mut running, format(44_100, 2)), None, "once");
        assert_eq!(running.rate_questions().len(), 1);
        let shown = running.apply(&Command::Show).expect("show");
        assert_eq!(
            shown[0],
            "[1] mic waits at 44100 Hz instead of 48000 Hz (rate accept 1)"
        );
        assert_eq!(running.inputs[MIC].sample_rate, 48_000, "nothing yet");

        let yes = Command::TakeRate(Target::Input(MIC), true);
        running.apply(&yes).expect("a yes");
        assert_eq!(running.rate_questions(), []);
        assert!(running.apply(&yes).is_err(), "nothing is asked any more");
        let told = mic_back(&mut running, format(44_100, 2)).expect("told");
        assert!(matches!(told, Change::NewRate { .. }));
        assert_eq!(running.inputs[MIC].sample_rate, 44_100);
    }

    #[test]
    fn a_no_keeps_the_device_away_and_can_be_taken_back() {
        let mut running = gone(OnNewRate::Ask);
        mic_back(&mut running, format(44_100, 2)).expect("asks");
        running
            .apply(&Command::TakeRate(Target::Input(MIC), false))
            .expect("a no");
        assert_eq!(mic_back(&mut running, format(44_100, 2)), None);
        assert!(running.rate_questions()[0].declined);
        running
            .take_rate(Target::Input(MIC), Some(44_100), true)
            .expect("a yes after all");
        assert!(mic_back(&mut running, format(44_100, 2)).is_some());
        assert_eq!(running.inputs[MIC].sample_rate, 44_100);
    }

    #[test]
    fn a_device_that_changes_or_goes_while_it_is_asked_about_is_asked_about_anew() {
        let mut running = gone(OnNewRate::Ask);
        mic_back(&mut running, format(44_100, 2)).expect("asks");
        let told = mic_back(&mut running, format(96_000, 2)).expect("asks again");
        assert!(told.to_string().contains("96000 Hz"));
        // The yes to the old question is none to this one.
        let why = running
            .take_rate(Target::Input(MIC), Some(44_100), true)
            .unwrap_err();
        assert!(why.contains("96000 Hz now"), "{why}");
        // Nor does a yes to one rate take the device at the next.
        running
            .take_rate(Target::Input(MIC), Some(96_000), true)
            .expect("a yes");
        assert!(matches!(
            mic_back(&mut running, format(44_100, 2)),
            Some(Change::Asks(_))
        ));
        // Pulled: nothing is asked any more, and asked again when it is back.
        let absent = Error::Select {
            role: Role::Input,
            source: pult_core::SelectError::NotFound {
                wanted: "mic".to_owned(),
            },
        };
        assert_eq!(running.refuse(MIC, "[1] mic".to_owned(), &absent), None);
        assert_eq!(running.rate_questions(), []);
        assert!(mic_back(&mut running, format(44_100, 2)).is_some());
        // Set back to what it was: taken without a word.
        assert_eq!(mic_back(&mut running, format(48_000, 2)), None);
    }

    #[test]
    fn another_setting_answers_what_is_asked() {
        let mut running = gone(OnNewRate::Ask);
        mic_back(&mut running, format(44_100, 2)).expect("asks");
        running
            .apply(&Command::OnNewRate(OnNewRate::Refuse))
            .expect("refuse");
        let told = mic_back(&mut running, format(44_100, 2)).expect("told");
        assert!(matches!(told, Change::Refused { .. }));
        assert_eq!(running.rate_questions(), []);
        running
            .apply(&Command::OnNewRate(OnNewRate::Rebuild))
            .expect("rebuild");
        assert!(matches!(
            mic_back(&mut running, format(44_100, 2)),
            Some(Change::NewRate { .. })
        ));
    }

    #[test]
    fn a_bus_that_hangs_takes_no_more_changes_and_one_without_a_device_takes_all() {
        let rates = |round: usize| [44_100, 48_000][round % 2];
        // Nobody takes the new rings: the first that has no room is refused, and the input stays
        // what it was, so the next look tries again.
        let mut running = gone(OnNewRate::Rebuild);
        let told = (0..10)
            .map(|round| (round, mic_back(&mut running, format(rates(round), 2))))
            .find(|(_, told)| !matches!(told, Some(Change::NewRate { .. })));
        let (round, told) = told.expect("one too many");
        let told = told.expect("told").to_string();
        assert!(told.contains("has not taken its last new input"), "{told}");
        assert_eq!(running.inputs[MIC].sample_rate, rates(round + 1));

        // The mixer of a bus without a stream takes them here, before every change.
        let mut running = gone(OnNewRate::Rebuild);
        let mixer = running.slots[BUS].held_mixer().expect("no stream");
        running.doors = vec![mixer.open_door()];
        for round in 0..10 {
            let told = mic_back(&mut running, format(rates(round), 2));
            assert!(matches!(told, Some(Change::NewRate { .. })), "{told:?}");
        }
    }

    #[test]
    fn a_bus_keeps_its_rate_and_opens_its_device_at_it() {
        let open = |running: &mut Running, rate, offered: bool| {
            let looked = Cell::new(false);
            let opened = running.own_config(BUS, "out", config(rate), |config, wanted| {
                looked.set(true);
                assert_eq!(wanted, 48_000);
                if offered {
                    Ok(self::config(wanted))
                } else {
                    Err(Error::RateChanged {
                        device: "out".to_owned(),
                        rate: config.sample_rate(),
                        expected: wanted,
                    })
                }
            });
            let told = match &opened {
                Ok(config) => {
                    assert_eq!(config.sample_rate(), 48_000);
                    running.tell_converted(BUS, format(rate, 2));
                    running.untold.pop()
                }
                Err(err) => running.refuse(BUS, "A1 out".to_owned(), err),
            };
            (told.map(|told| told.to_string()), looked.get())
        };
        let mut running = gone(OnNewRate::Rebuild);
        assert_eq!(open(&mut running, 48_000, true), (None, false));
        let (told, _) = open(&mut running, 44_100, true);
        assert_eq!(
            told.as_deref(),
            Some(
                "A1 out runs at 44100 Hz now; the bus stays at 48000 Hz and the audio system \
                 converts"
            )
        );
        // Where nobody converts, the device has to be set back.
        let (told, _) = open(&mut running, 44_100, false);
        assert!(told.expect("told").contains("set it back"));

        let mut running = gone(OnNewRate::Ask);
        let (told, _) = open(&mut running, 44_100, false);
        assert!(
            told.expect("no question a yes would not help")
                .contains("set it back")
        );
        assert_eq!(running.rate_questions(), []);
        let (told, _) = open(&mut running, 44_100, true);
        assert!(told.expect("asks").contains("rate accept A1"));
        assert_eq!(
            open(&mut running, 44_100, true),
            (None, false),
            "asked: the formats are not read every second"
        );
        running
            .apply(&Command::TakeRate(Target::Bus(0), true))
            .expect("a yes");
        assert!(open(&mut running, 44_100, true).0.is_some());
        // It goes and comes: the yes to this rate holds.
        let (told, _) = open(&mut running, 44_100, true);
        assert!(told.expect("told").contains("converts"));

        let mut running = gone(OnNewRate::Refuse);
        let (told, looked) = open(&mut running, 44_100, true);
        assert!(told.expect("told").contains("44100 Hz instead of 48000 Hz"));
        assert!(!looked);
    }
}
