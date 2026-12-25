//! What pult does with a device that comes back in another format than its route was made for:
//! the setting ([`OnNewRate`]) and the question it may ask ([`RateQuestion`]).

use std::fmt;

use serde::{Deserialize, Serialize};

use crate::control::Target;

/// What happens with a device that comes back at another sample rate, or an input with other
/// channels.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum OnNewRate {
    /// It plays on: the rings of an input are made anew, the audio system converts for a bus.
    #[default]
    Rebuild,
    /// It stays away until someone says whether to take it.
    Ask,
    /// It stays away until it is back in its old format.
    Refuse,
}

impl OnNewRate {
    /// All of them, in the order an interface shows them.
    pub const ALL: [Self; 3] = [Self::Rebuild, Self::Ask, Self::Refuse];
    /// Their words, for a message.
    pub const WORDS: &str = "rebuild, ask or refuse";

    /// Its word in a profile and in a command.
    #[must_use]
    pub const fn word(self) -> &'static str {
        match self {
            Self::Rebuild => "rebuild",
            Self::Ask => "ask",
            Self::Refuse => "refuse",
        }
    }

    /// The setting of this word, whatever its case.
    #[must_use]
    pub fn from_word(word: &str) -> Option<Self> {
        Self::ALL
            .into_iter()
            .find(|one| one.word().eq_ignore_ascii_case(word))
    }

    /// What it does, as a console says it.
    #[must_use]
    pub const fn line(self) -> &'static str {
        match self {
            Self::Rebuild => "a device that comes back at another rate plays on",
            Self::Ask => {
                "a device that comes back at another rate stays away until you say (rate accept \
                 <target>)"
            }
            Self::Refuse => {
                "a device that comes back at another rate stays away until it is set back"
            }
        }
    }
}

/// The sample rate and the channels of a device.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct Format {
    /// In Hz.
    pub rate: u32,
    /// Channels per frame.
    pub channels: usize,
}

impl fmt::Display for Format {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let s = if self.channels == 1 { "" } else { "s" };
        write!(f, "{} Hz, {} channel{s}", self.rate, self.channels)
    }
}

/// A device that is back in another format and waits for an answer.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RateQuestion {
    /// The input or bus it belongs to.
    pub target: Target,
    /// The two as the console names them (`[1] Mic`, `A1 Focusrite`).
    pub label: String,
    /// What the route was made for.
    pub was: Format,
    /// What it is now.
    pub now: Format,
    /// Someone said no; the device stays away, and may still be taken.
    pub declined: bool,
}

impl RateQuestion {
    /// What a command calls its input (`2`) or bus (`A1`).
    #[must_use]
    pub fn name(&self) -> String {
        match self.target {
            Target::Input(input) => (input + 1).to_string(),
            Target::Bus(_) => self.label.split(' ').next().unwrap_or("").to_owned(),
        }
    }

    /// What changed: `44100 Hz instead of 48000 Hz`, the channels only where they differ.
    #[must_use]
    pub fn difference(&self) -> String {
        difference(self.now, self.was)
    }

    /// What taking it means, in a sentence.
    #[must_use]
    pub fn consequence(&self) -> String {
        match self.target {
            Target::Input(_) => {
                "Its buffers are made anew; fader, routing and effects stay as they are.".to_owned()
            }
            Target::Bus(_) => format!(
                "The bus stays at {} Hz, and the audio system converts its sound for the device.",
                self.was.rate
            ),
        }
    }
}

/// The line of `show` about a device that waits for an answer; `name` is what a command calls its
/// input or bus.
#[must_use]
pub fn waiting_line(label: &str, name: &str, now: Format, was: Format, declined: bool) -> String {
    let state = if declined { "stays away" } else { "waits" };
    format!(
        "{label} {state} at {} (rate accept {name})",
        difference(now, was)
    )
}

/// The place in `questions` of the one an answer about `target` is for, given the `rate` the one
/// who answers read.
///
/// # Errors
///
/// A message when nothing is asked about `target`, or the device has another rate again: the answer
/// was to another question.
pub fn answered(
    questions: &[RateQuestion],
    target: Target,
    rate: Option<u32>,
) -> Result<usize, String> {
    let Some(index) = questions.iter().position(|asked| asked.target == target) else {
        return Err(
            "there is no device in another format to decide about there; the setting is rate \
             rebuild|ask|refuse"
                .to_owned(),
        );
    };
    let asked = &questions[index];
    if rate.is_some_and(|rate| rate != asked.now.rate) {
        return Err(format!(
            "{} is at {} Hz now; answer again",
            asked.label, asked.now.rate
        ));
    }
    Ok(index)
}

/// `now` against `was`, naming only what differs.
#[must_use]
pub fn difference(now: Format, was: Format) -> String {
    if now.channels == was.channels {
        format!("{} Hz instead of {} Hz", now.rate, was.rate)
    } else {
        format!("{now} instead of {was}")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_setting_has_a_word_that_reads_back() {
        for one in OnNewRate::ALL {
            assert_eq!(OnNewRate::from_word(one.word()), Some(one));
            assert!(OnNewRate::WORDS.contains(one.word()));
            let json = serde_json::to_string(&one).expect("a word");
            assert_eq!(json, format!("\"{}\"", one.word()));
        }
        assert_eq!(OnNewRate::from_word("ASK"), Some(OnNewRate::Ask));
        assert_eq!(OnNewRate::from_word("maybe"), None);
        assert_eq!(OnNewRate::default(), OnNewRate::Rebuild);
    }

    #[test]
    fn an_answer_to_a_question_that_changed_since_is_refused() {
        let format = |rate| Format { rate, channels: 2 };
        let asked = [RateQuestion {
            target: Target::Bus(1),
            label: "B1 Headset".to_owned(),
            was: format(48_000),
            now: format(96_000),
            declined: false,
        }];
        assert_eq!(answered(&asked, Target::Bus(1), None), Ok(0));
        assert_eq!(answered(&asked, Target::Bus(1), Some(96_000)), Ok(0));
        let why = answered(&asked, Target::Bus(1), Some(44_100)).unwrap_err();
        assert!(why.contains("96000 Hz now"), "{why}");
        assert!(answered(&asked, Target::Input(1), None).is_err());
        assert!(answered(&[], Target::Bus(1), None).is_err());
    }

    #[test]
    fn a_question_names_the_channels_only_when_they_differ() {
        let format = |rate, channels| Format { rate, channels };
        let mut question = RateQuestion {
            target: Target::Input(0),
            label: "[1] Mic".to_owned(),
            was: format(48_000, 2),
            now: format(44_100, 2),
            declined: false,
        };
        assert_eq!(question.difference(), "44100 Hz instead of 48000 Hz");
        question.now = format(48_000, 1);
        assert_eq!(
            question.difference(),
            "48000 Hz, 1 channel instead of 48000 Hz, 2 channels"
        );
    }
}
