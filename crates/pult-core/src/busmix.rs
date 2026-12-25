//! What a bus does with its left and right side at the end of its tone chain: as they are, both
//! summed to mono, one of them on both sides, or swapped.
//!
//! It works on the first two channels of the bus; a bus with one channel has nothing to mix. The
//! way from one mode to the next is a glide of [`SWITCH_MS`], so no switch clicks.

use std::sync::atomic::{AtomicU8, Ordering};

use serde::{Deserialize, Serialize};

use crate::ramp::Ramp;

/// Milliseconds from one mode to the next.
pub const SWITCH_MS: u32 = 20;

/// What a bus does with its two sides. Profiles, commands and the control interface use the words
/// `stereo`, `mono`, `left`, `right` and `swap`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum MixMode {
    /// Both sides as they are.
    #[default]
    Stereo,
    /// (L+R)/2 on both sides. Never louder than the louder side, and quieter where the sides
    /// differ: what is on one side only comes out 6 dB down.
    Mono,
    /// The left side on both.
    Left,
    /// The right side on both.
    Right,
    /// The sides swapped.
    Swap,
}

impl MixMode {
    /// All of them, in the order interfaces show them.
    pub const ALL: [Self; 5] = [
        Self::Stereo,
        Self::Mono,
        Self::Left,
        Self::Right,
        Self::Swap,
    ];

    /// The words of [`Self::ALL`], for a message.
    pub const WORDS: &str = "stereo, mono, left, right or swap";

    /// The word for it.
    #[must_use]
    pub fn word(self) -> &'static str {
        match self {
            Self::Stereo => "stereo",
            Self::Mono => "mono",
            Self::Left => "left",
            Self::Right => "right",
            Self::Swap => "swap",
        }
    }

    /// The mode `word` names, ignoring case.
    #[must_use]
    pub fn from_word(word: &str) -> Option<Self> {
        Self::ALL
            .into_iter()
            .find(|mode| mode.word().eq_ignore_ascii_case(word))
    }

    /// Whether the sides stay as they are, as on every bus at first.
    #[must_use]
    pub fn is_stereo(&self) -> bool {
        *self == Self::Stereo
    }

    /// What a line about a bus says of it: nothing while it is stereo.
    #[must_use]
    pub fn summary(self) -> String {
        if self.is_stereo() {
            String::new()
        } else {
            format!("  mix {}", self.word())
        }
    }

    /// How much of (left, right) goes to the left side, then the same for the right side.
    fn shares(self) -> [f32; 4] {
        match self {
            Self::Stereo => [1.0, 0.0, 0.0, 1.0],
            Self::Mono => [0.5; 4],
            Self::Left => [1.0, 0.0, 1.0, 0.0],
            Self::Right => [0.0, 1.0, 0.0, 1.0],
            Self::Swap => [0.0, 1.0, 1.0, 0.0],
        }
    }
}

/// The mode of one bus, set by the control thread.
#[derive(Debug, Default)]
pub struct MixControls(AtomicU8);

impl MixControls {
    /// Asks for `mode`.
    pub fn set(&self, mode: MixMode) {
        self.0.store(mode as u8, Ordering::Relaxed);
    }

    /// What is asked for now.
    #[must_use]
    pub fn get(&self) -> MixMode {
        MixMode::ALL
            .get(usize::from(self.0.load(Ordering::Relaxed)))
            .copied()
            .unwrap_or_default()
    }
}

/// Mixes the two sides of one bus, in its output callback.
#[derive(Debug)]
pub struct BusMix {
    shares: [Ramp; 4],
    mode: MixMode,
    fresh: bool,
}

impl BusMix {
    /// A mix at `rate` frames per second, which stands at the mode it sees first.
    #[must_use]
    pub fn new(rate: u32) -> Self {
        Self {
            shares: MixMode::Stereo.shares().map(|share| Ramp::new(rate, share)),
            mode: MixMode::Stereo,
            fresh: true,
        }
    }

    /// Stands at the mode it sees next: nothing played for a while, so nothing can click.
    pub fn start_over(&mut self) {
        self.fresh = true;
    }

    /// Mixes the first two of the `channels` interleaved channels of `out` as `controls` ask.
    pub fn process(&mut self, controls: &MixControls, out: &mut [f32], channels: usize) {
        let mode = controls.get();
        if std::mem::take(&mut self.fresh) {
            self.mode = mode;
            for (ramp, share) in self.shares.iter_mut().zip(mode.shares()) {
                ramp.snap(share);
            }
        } else if mode != self.mode {
            self.mode = mode;
            for (ramp, share) in self.shares.iter_mut().zip(mode.shares()) {
                ramp.aim(share, SWITCH_MS);
            }
        }
        let steady = self.shares.iter().all(Ramp::is_steady);
        if channels < 2 || (steady && mode.is_stereo()) {
            return;
        }
        for frame in out.chunks_exact_mut(channels) {
            let [left_left, right_left, left_right, right_right] =
                self.shares.each_mut().map(Ramp::next_value);
            let (left, right) = (frame[0], frame[1]);
            frame[0] = left * left_left + right * right_left;
            frame[1] = left * left_right + right * right_right;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// `frames` frames of a constant left 0.8 and right 0.2, mixed as `mode` once it has settled.
    fn settled(mode: MixMode, channels: usize) -> Vec<f32> {
        let controls = MixControls::default();
        let mut mix = BusMix::new(48_000);
        let frame: Vec<f32> = [0.8, 0.2, 0.7].into_iter().take(channels).collect();
        mix.process(&controls, &mut frame.repeat(16), channels);
        controls.set(mode);
        mix.process(&controls, &mut frame.repeat(4_800), channels);
        let mut out = frame;
        mix.process(&controls, &mut out, channels);
        out
    }

    #[test]
    fn every_mode_puts_the_sides_where_its_word_says() {
        assert_eq!(settled(MixMode::Stereo, 2), [0.8, 0.2]);
        assert_eq!(settled(MixMode::Mono, 2), [0.5, 0.5]);
        assert_eq!(settled(MixMode::Left, 2), [0.8, 0.8]);
        assert_eq!(settled(MixMode::Right, 2), [0.2, 0.2]);
        assert_eq!(settled(MixMode::Swap, 2), [0.2, 0.8]);
    }

    #[test]
    fn one_channel_and_the_channels_past_the_second_stay_as_they_are() {
        for mode in MixMode::ALL {
            assert_eq!(settled(mode, 1), [0.8]);
            assert_eq!(settled(mode, 3)[2], 0.7);
        }
    }

    #[test]
    fn a_switch_glides_and_a_start_stands_at_once() {
        let controls = MixControls::default();
        controls.set(MixMode::Left);
        let mut mix = BusMix::new(48_000);
        let mut out = [1.0, 0.0].repeat(4);
        mix.process(&controls, &mut out, 2);
        assert_eq!(out[1], 1.0, "a fresh bus stands at its mode");

        controls.set(MixMode::Right);
        let mut out = [1.0, 0.0].repeat(1_200);
        mix.process(&controls, &mut out, 2);
        let left: Vec<f32> = out.iter().copied().step_by(2).collect();
        let step = left
            .windows(2)
            .map(|pair| (pair[1] - pair[0]).abs())
            .fold(0.0, f32::max);
        assert!(step < 0.002, "a step of {step}");
        assert!(left[480] > 0.4 && left[480] < 0.6, "half way at 10 ms");
        assert_eq!(left[960], 0.0, "there after 20 ms");

        mix.start_over();
        controls.set(MixMode::Left);
        let mut out = [1.0, 0.0];
        mix.process(&controls, &mut out, 2);
        assert_eq!(out, [1.0, 1.0]);
    }

    #[test]
    fn a_word_names_its_mode_and_nothing_else_does() {
        for mode in MixMode::ALL {
            assert_eq!(MixMode::from_word(mode.word()), Some(mode));
            let controls = MixControls::default();
            controls.set(mode);
            assert_eq!(controls.get(), mode);
            assert!(MixMode::WORDS.contains(mode.word()));
            assert_eq!(serde_json::to_value(mode).ok(), Some(mode.word().into()));
        }
        assert_eq!(MixMode::from_word("MONO"), Some(MixMode::Mono));
        assert_eq!(MixMode::from_word("surround"), None);
    }
}
