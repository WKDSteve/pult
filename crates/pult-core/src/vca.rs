//! VCA groups: a fader and a mute over several inputs and buses that carries no sound itself.
//!
//! A member plays at its own fader plus the sum of its VCAs in dB, and is silent when it or one
//! of its VCAs is muted. The member's own fader and mute stay as they are: taking a VCA back
//! brings back what was there before. All of this is arithmetic for whoever sets the controls;
//! the audio callback only ever sees the outcome.

use crate::view::GAIN_RANGE_DB;

/// What a VCA is set to.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum VcaChange {
    /// The fader in dB, reached over so many milliseconds.
    Gain(f32, u32),
    /// Muted or not.
    Mute(bool),
    /// Whether a scene leaves it alone (recall safe).
    Safe(bool),
}

/// The gain a member plays at, in dB: its own fader plus every VCA it is in.
///
/// A fader all the way down is silence, not a number to add to: whether it is the member's own
/// or that of a VCA, nothing brings the member up again. The sum is held to the range of a
/// fader at the end, not after each VCA, so +20 and -20 on a fader at +10 leave it at +10.
#[must_use]
pub fn effective_gain_db(own_db: f32, vcas_db: impl IntoIterator<Item = f32>) -> f32 {
    let (low, high) = GAIN_RANGE_DB;
    if own_db <= low {
        return low;
    }
    let mut sum = own_db;
    for db in vcas_db {
        if db <= low {
            return low;
        }
        sum += db;
    }
    sum.clamp(low, high)
}

/// Whether a member is silent: muted itself, or by a VCA it is in.
#[must_use]
pub fn effective_mute(own: bool, vcas: impl IntoIterator<Item = bool>) -> bool {
    own || vcas.into_iter().any(|muted| muted)
}

/// What a change of the VCA called `name` did, as an answer says it.
#[must_use]
pub fn said(name: &str, change: VcaChange) -> String {
    match change {
        VcaChange::Gain(db, 0) => format!("vca {name}: gain {db:.1} dB"),
        VcaChange::Gain(db, ms) => format!("vca {name}: gain {db:.1} dB over {ms} ms"),
        VcaChange::Mute(true) => format!("vca {name}: muted"),
        VcaChange::Mute(false) => format!("vca {name}: unmuted"),
        VcaChange::Safe(on) => format!("vca {name}: {}", safe_words(on)),
    }
}

/// What an answer says of a strip or a VCA made recall safe, or no longer.
#[must_use]
pub fn safe_words(on: bool) -> &'static str {
    if on {
        "recall safe, scenes leave it alone"
    } else {
        "no longer recall safe"
    }
}

/// The line of a VCA in `show`: its fader, its members (`inputs` as numbers from 1) and mute.
#[must_use]
pub fn line(name: &str, gain_db: f32, muted: bool, inputs: &[usize], buses: &[&str]) -> String {
    let inputs = inputs.iter().map(|number| format!("[{number}]"));
    let members: Vec<String> = inputs
        .chain(buses.iter().map(|&bus| bus.to_owned()))
        .collect();
    let muted = if muted { "  muted" } else { "" };
    format!(
        "vca {name}  gain {gain_db:.1} dB  over {}{muted}",
        members.join(", ")
    )
}

/// Why a member is silent, as the end of its line in `show`: by itself, by the muted VCAs
/// `by`, or both. Empty when it is not.
#[must_use]
pub fn muted_words<S: AsRef<str>>(own: bool, by: &[S]) -> String {
    let by: Vec<&str> = by.iter().map(AsRef::as_ref).collect();
    match (own, by.is_empty()) {
        (false, true) => String::new(),
        (true, true) => "  muted".to_owned(),
        (false, false) => format!("  muted by vca {}", by.join(", ")),
        (true, false) => format!("  muted, and by vca {}", by.join(", ")),
    }
}

/// `name` as names are compared: upper and lower case and the width of a gap do not matter.
#[must_use]
pub fn folded(name: &str) -> String {
    let words: Vec<&str> = name.split_whitespace().collect();
    words.join(" ").to_lowercase()
}

/// The index of the VCA called `name` among `names`; upper and lower case do not matter.
///
/// # Errors
///
/// A message naming the VCAs there are.
pub fn find<S: AsRef<str>>(
    name: &str,
    names: impl IntoIterator<Item = S>,
) -> Result<usize, String> {
    let wanted = folded(name);
    let mut known = Vec::new();
    for (index, candidate) in names.into_iter().enumerate() {
        if folded(candidate.as_ref()) == wanted {
            return Ok(index);
        }
        known.push(candidate.as_ref().to_owned());
    }
    Err(if known.is_empty() {
        format!("no VCA \"{name}\"; the profile has none")
    } else {
        format!("no VCA \"{name}\"; VCAs: {}", known.join(", "))
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn near(got: f32, wanted: f32) -> bool {
        (got - wanted).abs() < 1e-4
    }

    #[test]
    fn a_member_plays_at_its_fader_plus_the_sum_of_its_vcas() {
        assert!(near(effective_gain_db(-6.0, []), -6.0));
        assert!(near(effective_gain_db(-6.0, [-4.0]), -10.0));
        assert!(near(effective_gain_db(-6.0, [-4.0, 3.0]), -7.0));
    }

    #[test]
    fn the_sum_is_held_to_the_range_at_the_end_not_after_each_vca() {
        // Held after each: 10 + 20 is cut to 24, less 20 is 4.
        assert!(near(effective_gain_db(10.0, [20.0, -20.0]), 10.0));
        assert!(near(effective_gain_db(-90.0, [-20.0, 24.0]), -86.0));
        assert!(near(effective_gain_db(20.0, [20.0]), 24.0));
        assert!(near(effective_gain_db(-60.0, [-60.0]), -96.0));
    }

    #[test]
    fn a_fader_all_the_way_down_stays_silent() {
        assert!(near(effective_gain_db(-96.0, [10.0]), -96.0));
        assert!(near(effective_gain_db(-96.0, [24.0, 24.0]), -96.0));
        // The same the other way round, wherever the closed VCA stands in the list.
        assert!(near(effective_gain_db(24.0, [-96.0]), -96.0));
        assert!(near(effective_gain_db(24.0, [-96.0, 24.0]), -96.0));
        assert!(near(effective_gain_db(24.0, [24.0, -96.0]), -96.0));
    }

    #[test]
    fn a_member_is_silent_when_it_or_a_vca_is_muted() {
        assert!(!effective_mute(false, []));
        assert!(!effective_mute(false, [false, false]));
        assert!(effective_mute(false, [false, true]));
        assert!(effective_mute(true, [false]));
        assert!(effective_mute(true, [true]));
    }

    #[test]
    fn show_says_who_silences_a_member() {
        assert_eq!(muted_words::<&str>(false, &[]), "");
        assert_eq!(muted_words::<&str>(true, &[]), "  muted");
        assert_eq!(muted_words(false, &["A", "B"]), "  muted by vca A, B");
        assert_eq!(muted_words(true, &["A"]), "  muted, and by vca A");
        assert_eq!(
            line("Band", -3.0, true, &[1, 3], &["A1"]),
            "vca Band  gain -3.0 dB  over [1], [3], A1  muted"
        );
    }

    #[test]
    fn a_vca_is_found_by_its_name_in_any_case() {
        assert_eq!(find("drums", ["Vocals", "Drums"]), Ok(1));
        assert_eq!(find(" alle  STIMMEN", ["Alle Stimmen"]), Ok(0));
        let why = find("Keys", ["Vocals", "Drums"]).expect_err("there is none");
        assert!(why.contains("Vocals, Drums"), "{why}");
        let none = find("Keys", [""; 0]).expect_err("there are none");
        assert!(none.contains("has none"), "{none}");
    }
}
