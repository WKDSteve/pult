//! The single values of the gate and the compressor of an input, beside their one knob.
//!
//! The knob stays the plain way: it sets every value at once ([`GateParams::simple`],
//! [`CompressorParams::simple`]). Whoever changes one value after that has values of their own
//! ([`OwnDynamics`]), all of them, starting from where the knob stood; from off, from the values a
//! gate or a compressor starts with. Own values are switched on. The next turn of the knob
//! replaces them, and says so.

use std::fmt::Write as _;

use serde::{Deserialize, Serialize};

use crate::dynamics::{
    COMPRESSOR_ATTACK_MS, COMPRESSOR_MAKEUP_DB, COMPRESSOR_RATIO, COMPRESSOR_RELEASE_MS,
    COMPRESSOR_THRESHOLD_DB, GATE_ATTACK_MS, GATE_HOLD_MS, GATE_RANGE_DB, GATE_RELEASE_MS,
    GATE_THRESHOLD_DB,
};
use crate::{CompressorParams, GateParams};

/// One value of the gate or the compressor of an input.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum DynamicsParam {
    /// The level in dB above which the gate opens.
    GateThreshold,
    /// How far the gate turns down when closed, in dB.
    GateRange,
    /// Milliseconds the gate takes to open.
    GateAttack,
    /// Milliseconds the gate stays open below its threshold.
    GateHold,
    /// Milliseconds the gate takes to close.
    GateRelease,
    /// The level in dB above which the compressor turns down.
    CompThreshold,
    /// How many dB above the threshold become one.
    CompRatio,
    /// Milliseconds the compressor takes to turn down.
    CompAttack,
    /// Milliseconds the compressor takes to let go.
    CompRelease,
    /// Gain in dB behind the compressor.
    CompMakeup,
}

impl DynamicsParam {
    /// Every value of a gate, in the order a panel shows them.
    pub const GATE: [Self; 5] = [
        Self::GateThreshold,
        Self::GateRange,
        Self::GateAttack,
        Self::GateHold,
        Self::GateRelease,
    ];
    /// Every value of a compressor, in the order a panel shows them.
    pub const COMP: [Self; 5] = [
        Self::CompThreshold,
        Self::CompRatio,
        Self::CompAttack,
        Self::CompRelease,
        Self::CompMakeup,
    ];

    /// Every value of both.
    pub fn all() -> impl Iterator<Item = Self> {
        Self::GATE.into_iter().chain(Self::COMP)
    }

    /// Whether it belongs to the gate; else to the compressor.
    #[must_use]
    pub fn is_gate(self) -> bool {
        Self::GATE.contains(&self)
    }

    /// `gate` or `comp`, as a command and an address begin.
    #[must_use]
    pub fn owner(self) -> &'static str {
        if self.is_gate() { "gate" } else { "comp" }
    }

    /// Its own word in a command: `threshold`, `ratio`.
    #[must_use]
    pub fn word(self) -> &'static str {
        // The address is `<owner>/<word>`.
        &self.address()[self.owner().len() + 1..]
    }

    /// The value of the gate (`gate`) or the compressor that `word` names, ignoring case.
    #[must_use]
    pub fn from_word(gate: bool, word: &str) -> Option<Self> {
        let params = if gate { Self::GATE } else { Self::COMP };
        params
            .into_iter()
            .find(|param| param.word().eq_ignore_ascii_case(word))
    }

    /// Its words in the address of an input: `gate/threshold`.
    #[must_use]
    pub fn address(self) -> &'static str {
        match self {
            Self::GateThreshold => "gate/threshold",
            Self::GateRange => "gate/range",
            Self::GateAttack => "gate/attack",
            Self::GateHold => "gate/hold",
            Self::GateRelease => "gate/release",
            Self::CompThreshold => "comp/threshold",
            Self::CompRatio => "comp/ratio",
            Self::CompAttack => "comp/attack",
            Self::CompRelease => "comp/release",
            Self::CompMakeup => "comp/makeup",
        }
    }

    /// The value those words name.
    #[must_use]
    pub fn from_address(words: &str) -> Option<Self> {
        Self::all().find(|param| param.address() == words)
    }

    /// What it is called for assistive technology: `gate threshold`.
    #[must_use]
    pub fn title(self) -> String {
        let owner = if self.is_gate() { "gate" } else { "compressor" };
        format!("{owner} {}", self.word())
    }

    /// The range of its numbers.
    #[must_use]
    pub fn range(self) -> (f32, f32) {
        match self {
            Self::GateThreshold => GATE_THRESHOLD_DB,
            Self::GateRange => GATE_RANGE_DB,
            Self::GateAttack => GATE_ATTACK_MS,
            Self::GateHold => GATE_HOLD_MS,
            Self::GateRelease => GATE_RELEASE_MS,
            Self::CompThreshold => COMPRESSOR_THRESHOLD_DB,
            Self::CompRatio => COMPRESSOR_RATIO,
            Self::CompAttack => COMPRESSOR_ATTACK_MS,
            Self::CompRelease => COMPRESSOR_RELEASE_MS,
            Self::CompMakeup => COMPRESSOR_MAKEUP_DB,
        }
    }

    /// Whether a control turns it by octaves, as times and ratios are heard; a hold starts at
    /// nothing and turns evenly, like the levels.
    #[must_use]
    pub fn by_octaves(self) -> bool {
        matches!(
            self,
            Self::GateAttack
                | Self::GateRelease
                | Self::CompRatio
                | Self::CompAttack
                | Self::CompRelease
        )
    }

    /// The change that sets it to `value`.
    #[must_use]
    pub fn change(self, value: f32) -> DynamicsChange {
        DynamicsChange { param: self, value }
    }

    /// `value` with its unit: `-32.0 dB`, `4.0:1`, `12 ms`.
    #[must_use]
    pub fn shown(self, value: f32) -> String {
        match self {
            Self::GateThreshold | Self::GateRange | Self::CompThreshold | Self::CompMakeup => {
                format!("{value:.1} dB")
            }
            Self::CompRatio => format!("{value:.1}:1"),
            _ if value < 10.0 => format!("{value:.1} ms"),
            _ => format!("{value:.0} ms"),
        }
    }
}

/// One change of one value of a gate or a compressor.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct DynamicsChange {
    /// Which value.
    pub param: DynamicsParam,
    /// What it becomes.
    pub value: f32,
}

impl DynamicsChange {
    /// The change when its value is inside its range: nothing is clamped, as with a gain.
    ///
    /// # Errors
    ///
    /// A message naming the range otherwise.
    pub fn checked(self) -> Result<Self, String> {
        let (low, high) = self.param.range();
        if (low..=high).contains(&self.value) {
            return Ok(self);
        }
        Err(format!(
            "the {} must be {} to {}, not {}",
            self.param.title(),
            self.param.shown(low),
            self.param.shown(high),
            self.value
        ))
    }

    /// What it sets, as a reply says it: `gate threshold -32.0 dB`.
    #[must_use]
    pub fn said(self) -> String {
        format!(
            "{} {} {}",
            self.param.owner(),
            self.param.word(),
            self.param.shown(self.value)
        )
    }
}

/// The own values of the gate and the compressor of an input; `None` where the knob says all.
#[derive(Debug, Clone, Copy, PartialEq, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct OwnDynamics {
    /// Of its gate.
    pub gate: Option<GateParams>,
    /// Of its compressor.
    pub comp: Option<CompressorParams>,
}

impl OwnDynamics {
    /// The values the gate works with, `knob` being its one knob.
    #[must_use]
    pub fn gate_at(&self, knob: f32) -> GateParams {
        self.gate.unwrap_or_else(|| {
            if knob > 0.0 {
                GateParams::simple(knob)
            } else {
                GateParams::default()
            }
        })
    }

    /// The values the compressor works with, `knob` being its one knob.
    #[must_use]
    pub fn comp_at(&self, knob: f32) -> CompressorParams {
        self.comp.unwrap_or_else(|| {
            if knob > 0.0 {
                CompressorParams::simple(knob)
            } else {
                CompressorParams::default()
            }
        })
    }

    /// The value of `param`, `gate` and `comp` being the knobs; for one that is off, the value it
    /// would start with.
    #[must_use]
    pub fn read(&self, param: DynamicsParam, gate: f32, comp: f32) -> f32 {
        let (gate, comp) = (self.gate_at(gate), self.comp_at(comp));
        match param {
            DynamicsParam::GateThreshold => gate.threshold_db,
            DynamicsParam::GateRange => gate.range_db,
            DynamicsParam::GateAttack => gate.attack_ms,
            DynamicsParam::GateHold => gate.hold_ms,
            DynamicsParam::GateRelease => gate.release_ms,
            DynamicsParam::CompThreshold => comp.threshold_db,
            DynamicsParam::CompRatio => comp.ratio,
            DynamicsParam::CompAttack => comp.attack_ms,
            DynamicsParam::CompRelease => comp.release_ms,
            DynamicsParam::CompMakeup => comp.makeup_db,
        }
    }

    /// Makes one change, unchecked ([`DynamicsChange::checked`] checks): the gate or the
    /// compressor it belongs to has own values from now on, the others where its knob had them.
    pub fn apply(&mut self, change: DynamicsChange, gate: f32, comp: f32) {
        let value = change.value;
        if change.param.is_gate() {
            let mut own = self.gate_at(gate);
            match change.param {
                DynamicsParam::GateThreshold => own.threshold_db = value,
                DynamicsParam::GateRange => own.range_db = value,
                DynamicsParam::GateAttack => own.attack_ms = value,
                DynamicsParam::GateHold => own.hold_ms = value,
                _ => own.release_ms = value,
            }
            self.gate = Some(own);
        } else {
            let mut own = self.comp_at(comp);
            match change.param {
                DynamicsParam::CompThreshold => own.threshold_db = value,
                DynamicsParam::CompRatio => own.ratio = value,
                DynamicsParam::CompAttack => own.attack_ms = value,
                DynamicsParam::CompRelease => own.release_ms = value,
                _ => own.makeup_db = value,
            }
            self.comp = Some(own);
        }
    }

    /// The gate and the compressor as a line of `show` has them, `gate` and `comp` being the knobs:
    /// the knob, or all the own values; nothing for what is off.
    #[must_use]
    pub fn summary(&self, gate: f32, comp: f32) -> String {
        let mut line = String::new();
        let parts = [
            ("gate", gate, DynamicsParam::GATE),
            ("comp", comp, DynamicsParam::COMP),
        ];
        for (what, amount, params) in parts {
            if self.has(what == "gate") {
                let values = params.map(|param| {
                    let value = self.read(param, gate, comp);
                    format!("{} {}", param.word(), param.shown(value))
                });
                let _ = write!(line, "  {what} own ({})", values.join(", "));
            } else if amount > 0.0 {
                let _ = write!(line, "  {what} {amount:.1}");
            }
        }
        line
    }

    /// Whether the gate (`gate`) or the compressor has own values.
    #[must_use]
    pub fn has(&self, gate: bool) -> bool {
        if gate {
            self.gate.is_some()
        } else {
            self.comp.is_some()
        }
    }

    /// Gives the gate (`gate`) or the compressor back to its knob; what a reply adds about the
    /// own values that are gone, nothing when there were none.
    pub fn give_back(&mut self, gate: bool) -> &'static str {
        let had = self.has(gate);
        if gate {
            self.gate = None;
        } else {
            self.comp = None;
        }
        if had { REPLACED } else { "" }
    }

    /// The same values if every one is inside its range.
    ///
    /// # Errors
    ///
    /// A message naming the first that is not, and its range.
    pub fn checked(self) -> Result<Self, String> {
        for param in DynamicsParam::all().filter(|param| self.has(param.is_gate())) {
            param.change(self.read(param, 0.0, 0.0)).checked()?;
        }
        Ok(self)
    }
}

/// What a reply adds when the knob replaces own values.
pub const REPLACED: &str = " (replaces its own values)";

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_value_has_its_word_and_its_address() {
        assert_eq!(DynamicsParam::all().count(), 10);
        for param in DynamicsParam::all() {
            assert_eq!(DynamicsParam::from_address(param.address()), Some(param));
            let word = param.word().to_uppercase();
            assert_eq!(
                DynamicsParam::from_word(param.is_gate(), &word),
                Some(param)
            );
            assert_eq!(
                param.address(),
                format!("{}/{}", param.owner(), param.word())
            );
        }
        assert_eq!(DynamicsParam::from_word(true, "ratio"), None);
        assert_eq!(DynamicsParam::from_word(false, "hold"), None);
        assert_eq!(DynamicsParam::from_address("gate"), None);
    }

    #[test]
    fn a_change_sets_its_value_and_leaves_the_others_where_the_knob_had_them() {
        for param in DynamicsParam::all() {
            for knob in [0.0, 4.0] {
                let start = OwnDynamics::default();
                let mut own = start;
                let value = param.range().1;
                own.apply(param.change(value), knob, knob);
                assert_eq!(own.has(true), param.is_gate());
                assert_eq!(own.has(false), !param.is_gate());
                for other in DynamicsParam::all() {
                    let expected = if other == param {
                        value
                    } else {
                        start.read(other, knob, knob)
                    };
                    let read = own.read(other, knob, knob);
                    assert_eq!(read, expected, "{param:?} on {other:?} at {knob}");
                }
            }
        }
    }

    #[test]
    fn the_knob_takes_the_own_values_back_and_says_so_once() {
        let mut own = OwnDynamics::default();
        assert_eq!(own.give_back(true), "");
        own.apply(DynamicsParam::GateHold.change(300.0), 2.0, 0.0);
        own.apply(DynamicsParam::CompRatio.change(6.0), 2.0, 0.0);
        assert_eq!(
            own.summary(2.0, 0.0),
            "  gate own (threshold -52.0 dB, range -80.0 dB, attack 1.0 ms, hold 300 ms, release \
             200 ms)  comp own (threshold -18.0 dB, ratio 6.0:1, attack 10 ms, release 150 ms, \
             makeup 0.0 dB)"
        );
        assert_eq!(own.give_back(true), REPLACED);
        assert!(own.summary(2.0, 0.0).starts_with("  gate 2.0  comp own ("));
        assert_eq!(OwnDynamics::default().summary(0.0, 3.0), "  comp 3.0");
        assert_eq!(own.give_back(true), "");
        assert_eq!(own.gate_at(2.0), GateParams::simple(2.0));
        assert_eq!(own.comp_at(0.0).ratio, 6.0, "the compressor keeps its own");
    }

    #[test]
    fn a_value_outside_its_range_is_refused_with_the_range() {
        for param in DynamicsParam::all() {
            let (low, high) = param.range();
            for value in [low, high] {
                assert!(param.change(value).checked().is_ok());
            }
            for value in [low - 0.05, high + 0.5, f32::NAN] {
                assert!(param.change(value).checked().is_err(), "{param:?} {value}");
                let mut own = OwnDynamics::default();
                own.apply(param.change(value), 0.0, 0.0);
                assert!(own.checked().is_err(), "{param:?} {value}");
            }
        }
        let why = DynamicsParam::CompRatio.change(30.0).checked();
        assert_eq!(
            why.expect_err("too much"),
            "the compressor ratio must be 1.0:1 to 20.0:1, not 30"
        );
    }
}
