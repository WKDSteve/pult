//! Profiles: a route written down as a TOML file.
//!
//! ```toml
//! latency_ms = 40              # optional, default 40
//! record_dir = 'D:\Takes'      # optional: the folder recordings go to, a full path; without it
//!                              # the folder pult in your music
//! pfl = false                  # optional: true lets solo on a monitor bus listen before the fader
//! events_on = false            # optional: true lets the [[event]] tables below act
//!
//! [[bus]]
//! name = "A1"                  # 1 to 8 letters, digits, - or _
//! device = "Focusrite"         # a unique part of the output's name
//! backup = "Headset"           # optional: the output the bus plays on while `device` is gone
//! label = "Boxen"              # optional, what the window calls it
//! gain_db = 0                  # optional
//! mute = false                 # optional
//! recall_safe = false          # optional: true lets scenes leave the bus alone; the same key on
//!                              # an input and a VCA
//! automix = false              # optional: one of the microphones that share one gain
//! automix_weight_db = 0        # optional, -12 to 12: its priority in the automixer
//! sends = [{ bus = "A1", gain_db = -6, pre = true }]
//!                              # optional: the level of a crossing (an aux send); pre = before
//!                              # the fader, so it keeps its level when the fader moves
//! eq_on = true                 # optional: false switches the equalizer off, keeping its bands
//! monitor = false              # optional: the monitor bus, the only one solo acts on
//! comp = 0                     # optional, 0 (off) to 10: the bus compressor on the sum
//! comp_mix = 100               # optional, 0 (dry) to 100 (all compressed): parallel compression
//! comp_hpf_hz = 20             # optional, 20 to 500: the sidechain filter, keeps bass from pumping
//! mix = "stereo"               # optional: stereo, mono ((L+R)/2 on both sides, so it can get
//!                              # quieter), left, right (one side on both) or swap
//! dim_db = 20                  # optional, 0 to 60: how far `dim` (and talking, on a monitor bus)
//!                              # turns it down
//! mb_low = 0                   # optional, 0 (off) to 10: the low band of the multiband compressor;
//! mb_mid = 0                   # its middle band and
//! mb_high = 0                  # its high band
//! mb_low_hz = 200              # optional, 60 to 1000: the corner between low and middle
//! mb_high_hz = 2000            # optional, 1000 to 10000: the corner between middle and high
//! delay_ms = 12                # optional, 0 to 250: holds the bus back, against an offset to another output
//! minus = 2                    # optional: a mix-minus (N-1) bus for input 2, a caller: it gets
//!                              # everything but that input, which can never be routed to it
//! limit_on = true              # optional: false switches the limiter off
//! limit_db = -0.3              # optional: the ceiling of the limiter, -20 to 0
//! limit_lookahead_ms = 1       # optional: how much later the sound leaves, 0 to 5
//!
//! [[bus.eq]]                   # optional: one band of this bus's equalizer
//! band = 2                     # 1 to 4: low shelf, two bells, high shelf to start with
//! kind = "bell"                # optional: low, bell or high
//! freq_hz = 500                # optional, 20 to 20000
//! gain_db = 3                  # optional, -24 to 24
//! q = 0.7                      # optional, 0.1 to 10: higher is narrower
//! threshold_db = -30           # optional, -60 to 0 (off): the band is dynamic, its gain comes
//!                              # in while the level in its range is above this, all of it 12 dB
//!                              # higher
//!
//! [[input]]
//! device = "CABLE Output"
//! buses = ["A1"]               # the matrix: which buses this input feeds
//! label = "Musik"              # optional, what the window calls it
//! latency_ms = 20              # optional, its own buffering instead of the route's
//! gain_db = -3                 # optional
//! pan = 0                      # optional, -1 left to 1 right
//! gate = 0                     # optional, 0 (off) to 10: quiet below a level
//! comp = 0                     # optional, 0 (off) to 10: more even, and louder
//! gate_threshold_db = -40      # optional: single values of the gate beside its knob, also
//!                              # gate_range_db, gate_attack_ms, gate_hold_ms, gate_release_ms;
//!                              # what is not named stays where the knob has it
//! comp_ratio = 4               # optional: the same for the compressor, also comp_threshold_db,
//!                              # comp_attack_ms, comp_release_ms, comp_makeup_db
//! mute = false                 # optional
//! talkback = false             # optional: a talkback microphone, silent until `talk on`
//! eq_on = true                 # optional: false switches the equalizer of the input off
//! eq_pre = false               # optional: true puts it before gate and compressor
//! limit_on = false             # optional: true switches the limiter of the input on
//! limit_db = -0.3              # optional: its ceiling, -20 to 0 (it has no lookahead)
//! polarity = false             # optional: true turns the polarity over
//! hpf_hz = 20                  # optional, 20 (off) to 1000: the high-pass of the channel strip
//! lpf_hz = 20000               # optional, 1000 to 20000 (off): its low-pass
//! delay_ms = 0                 # optional, 0 to 250: holds the input back to line it up
//! width = 100                  # optional, 0 (mono) to 200: the width of a stereo input
//! duck_by = 2                  # optional: input 2 turns this one down while it sounds
//! duck_db = 12                 # optional, 0 (off) to 60: how far; 12 with duck_by alone
//! duck_threshold_db = -40      # optional, -70 to 0: the level of input 2 above which it ducks
//! duck_attack_ms = 60          # optional, 1 to 1000: how fast it turns down
//! duck_hold_ms = 400           # optional, 0 to 5000: how long it stays down after input 2
//! duck_release_ms = 800        # optional, 10 to 5000: how fast it comes back
//! sidechain_by = 2             # optional: its gate and compressor listen to input 2
//! sidechain_hpf_hz = 20        # optional, 20 (off) to 10000: a high-pass before its detectors
//! sidechain_lpf_hz = 20000     # optional, 100 to 20000 (off): a low-pass before them
//! deess_db = -30               # optional, -60 to 0 (off): its de-esser turns the band of the
//!                              # sibilants down while that band is above this level
//! deess_hz = 6000              # optional, 2000 to 12000: where that band begins
//!
//! [[input.eq]]                 # optional: one band of this input's equalizer, as [[bus.eq]]
//! band = 1
//! gain_db = -6
//!
//! [[input]]
//! process = "Spotify"          # instead of device: the sound of a program
//! buses = ["A1"]
//!
//! [[vca]]                      # optional: a fader over several inputs and buses, without a sound
//!                              # of its own; they play that much louder or quieter
//! name = "Band"                # `vca band -6`, `vca band mute`
//! inputs = [1, 2]              # their places in the route, as in input/2/gain
//! buses = ["A1"]               # optional; one of the two lists names a member
//! gain_db = 0                  # optional
//! mute = false                 # optional
//!
//! [[scene]]
//! name = "abend"               # `scene abend` changes to it
//! blend_ms = 500               # optional, how long the change takes
//!
//! [[scene.input]]
//! input = 2                    # its place in the route, as in input/2/gain
//! gain_db = -12                # only what differs; also pan, mute, gate, comp, buses
//!
//! [[scene.vca]]
//! vca = "Band"
//! gain_db = -6                 # also mute
//!
//! [[scene.bus]]
//! bus = "A1"
//! mute = false                 # also gain_db, eq_on, mix
//!
//! [[scene.bus.eq]]             # one band of this bus's equalizer
//! band = 2
//! gain_db = 3                  # only what differs; also kind, freq_hz, q
//!
//! [[event]]                    # what happens by itself, with events_on = true
//! when = "device_lost"         # or device_back, program_start, program_end
//! of = 1                       # optional: the input, or a bus by its name; else any
//! scene = "abend"              # either a scene, or one setting of a target:
//!
//! [[event]]
//! when = "program_start"
//! target = "input/2"           # also "bus/A1", "vca/Band"
//! gain_db = -12                # or mute = true
//! ramp_ms = 500                # optional
//! ```
//!
//! Unknown keys are errors, so a typo does not silently fall back to a default.

use std::collections::BTreeMap;
use std::fmt;
use std::ops::RangeInclusive;
use std::path::Path;

use serde::Deserialize;
use toml::Spanned;

use std::fmt::Write as _;

use pult_core::busmix::MixMode;
use pult_core::control::Target;
use pult_core::deess::DeessSettings;
use pult_core::duck::{DuckChange, DuckSettings};
use pult_core::eq::BandChange;
use pult_core::limiter::{DEFAULT_CEILING_DB, DEFAULT_LOOKAHEAD_MS, LimitSettings};
use pult_core::multiband::MultibandSettings;
use pult_core::own_values::{DynamicsParam, OwnDynamics};
use pult_core::sidechain::{SidechainChange, SidechainSettings};
use pult_core::strip::StripSettings;
use pult_core::{Band, BandKind, EQ_BANDS, MAX_RAMP_MS};
use toml_edit::{Array, ArrayOfTables, DocumentMut, Item, Table, Value};

use crate::events::{EventAction, EventSpec, EventTarget, Trigger};
use crate::live::quoted;
use crate::{
    BusSpec, Error, InputKind, InputSpec, RouteSpec, SceneBus, SceneInput, SceneSpec, SceneVca,
    SendSpec, VcaSpec,
};

/// Buffering per input when a profile or the command line names none.
pub const DEFAULT_LATENCY_MS: u32 = 40;

/// The buffering a route may ask for, in milliseconds.
pub const LATENCY_MS: RangeInclusive<u32> = 1..=2000;

/// The gain an input or a bus may have, in dB: the range of the view contract, so the
/// interface and the engine accept the same values.
pub const GAIN_DB: RangeInclusive<f32> =
    pult_core::view::GAIN_RANGE_DB.0..=pult_core::view::GAIN_RANGE_DB.1;

/// Longest bus name: it is a column of the status line.
const MAX_BUS_NAME: usize = 8;

/// Why a profile cannot be used.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ProfileError(pub String);

impl fmt::Display for ProfileError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

impl std::error::Error for ProfileError {}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct File {
    latency_ms: Option<u32>,
    #[serde(default)]
    pfl: bool,
    record_dir: Option<String>,
    #[serde(default)]
    bus: Vec<BusEntry>,
    #[serde(default)]
    input: Vec<InputEntry>,
    #[serde(default)]
    scene: Vec<SceneEntry>,
    #[serde(default)]
    vca: Vec<VcaEntry>,
    #[serde(default)]
    event: Vec<EventEntry>,
    #[serde(default)]
    events_on: bool,
}

/// The input or the bus an event is about.
#[derive(Debug, Deserialize)]
#[serde(untagged)]
enum SourceEntry {
    Input(i64),
    Bus(String),
}

#[derive(Debug, Deserialize)]
struct EventEntry {
    when: Option<String>,
    of: Option<SourceEntry>,
    scene: Option<String>,
    target: Option<String>,
    mute: Option<bool>,
    gain_db: Option<f32>,
    ramp_ms: Option<u32>,
    /// Any other key, so the error can say what an event may do.
    #[serde(flatten)]
    other: BTreeMap<String, toml::Value>,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct VcaEntry {
    // Each with its place in the text, so an error can name the line.
    name: Spanned<String>,
    #[serde(default)]
    inputs: Vec<Spanned<usize>>,
    #[serde(default)]
    buses: Vec<Spanned<String>>,
    #[serde(default)]
    gain_db: f32,
    #[serde(default)]
    mute: bool,
    #[serde(default)]
    recall_safe: bool,
}

/// The single values of a gate and a compressor that a table names, each with what it sets. The
/// table of an input and that of a scene have the same keys, and serde can not share them between
/// tables that refuse unknown ones.
macro_rules! own_named {
    ($entry:expr) => {
        [
            (DynamicsParam::GateThreshold, $entry.gate_threshold_db),
            (DynamicsParam::GateRange, $entry.gate_range_db),
            (DynamicsParam::GateAttack, $entry.gate_attack_ms),
            (DynamicsParam::GateHold, $entry.gate_hold_ms),
            (DynamicsParam::GateRelease, $entry.gate_release_ms),
            (DynamicsParam::CompThreshold, $entry.comp_threshold_db),
            (DynamicsParam::CompRatio, $entry.comp_ratio),
            (DynamicsParam::CompAttack, $entry.comp_attack_ms),
            (DynamicsParam::CompRelease, $entry.comp_release_ms),
            (DynamicsParam::CompMakeup, $entry.comp_makeup_db),
        ]
    };
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct SceneEntry {
    name: String,
    #[serde(default)]
    blend_ms: u32,
    #[serde(default)]
    input: Vec<SceneInputEntry>,
    #[serde(default)]
    bus: Vec<SceneBusEntry>,
    #[serde(default)]
    vca: Vec<SceneVcaEntry>,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct SceneVcaEntry {
    vca: String,
    gain_db: Option<f32>,
    mute: Option<bool>,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct SceneInputEntry {
    input: usize,
    gain_db: Option<f32>,
    pan: Option<f32>,
    mute: Option<bool>,
    buses: Option<Vec<String>>,
    gate: Option<f32>,
    comp: Option<f32>,
    gate_threshold_db: Option<f32>,
    gate_range_db: Option<f32>,
    gate_attack_ms: Option<f32>,
    gate_hold_ms: Option<f32>,
    gate_release_ms: Option<f32>,
    comp_threshold_db: Option<f32>,
    comp_ratio: Option<f32>,
    comp_attack_ms: Option<f32>,
    comp_release_ms: Option<f32>,
    comp_makeup_db: Option<f32>,
    automix: Option<bool>,
    #[serde(default)]
    sends: Vec<SendEntry>,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct SceneBusEntry {
    bus: String,
    gain_db: Option<f32>,
    mute: Option<bool>,
    eq_on: Option<bool>,
    mix: Option<MixMode>,
    #[serde(default)]
    eq: Vec<EqEntry>,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct BusEntry {
    name: String,
    device: String,
    backup: Option<String>,
    label: Option<String>,
    #[serde(default)]
    gain_db: f32,
    #[serde(default)]
    mute: bool,
    #[serde(default)]
    recall_safe: bool,
    eq_on: Option<bool>,
    limit_on: Option<bool>,
    limit_db: Option<f32>,
    limit_lookahead_ms: Option<f32>,
    #[serde(default)]
    comp: f32,
    comp_mix: Option<f32>,
    comp_hpf_hz: Option<f32>,
    #[serde(default)]
    mix: MixMode,
    #[serde(default)]
    mb_low: f32,
    #[serde(default)]
    mb_mid: f32,
    #[serde(default)]
    mb_high: f32,
    mb_low_hz: Option<f32>,
    mb_high_hz: Option<f32>,
    dim_db: Option<f32>,
    #[serde(default)]
    delay_ms: f32,
    #[serde(default)]
    monitor: bool,
    minus: Option<usize>,
    #[serde(default)]
    eq: Vec<EqEntry>,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct EqEntry {
    band: usize,
    kind: Option<BandKind>,
    freq_hz: Option<f32>,
    gain_db: Option<f32>,
    q: Option<f32>,
    threshold_db: Option<f32>,
}

#[allow(clippy::struct_excessive_bools)] // The switches of an input, each a key of its own.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct InputEntry {
    device: Option<String>,
    process: Option<String>,
    buses: Vec<String>,
    label: Option<String>,
    latency_ms: Option<u32>,
    #[serde(default)]
    gain_db: f32,
    #[serde(default)]
    pan: f32,
    #[serde(default)]
    gate: f32,
    #[serde(default)]
    comp: f32,
    gate_threshold_db: Option<f32>,
    gate_range_db: Option<f32>,
    gate_attack_ms: Option<f32>,
    gate_hold_ms: Option<f32>,
    gate_release_ms: Option<f32>,
    comp_threshold_db: Option<f32>,
    comp_ratio: Option<f32>,
    comp_attack_ms: Option<f32>,
    comp_release_ms: Option<f32>,
    comp_makeup_db: Option<f32>,
    #[serde(default)]
    mute: bool,
    #[serde(default)]
    recall_safe: bool,
    #[serde(default)]
    automix: bool,
    #[serde(default)]
    automix_weight_db: f32,
    #[serde(default)]
    sends: Vec<SendEntry>,
    #[serde(default)]
    talkback: bool,
    eq_on: Option<bool>,
    #[serde(default)]
    eq_pre: bool,
    #[serde(default)]
    limit_on: bool,
    limit_db: Option<f32>,
    #[serde(default)]
    eq: Vec<EqEntry>,
    #[serde(default)]
    polarity: bool,
    hpf_hz: Option<f32>,
    lpf_hz: Option<f32>,
    #[serde(default)]
    delay_ms: f32,
    width: Option<f32>,
    duck_by: Option<usize>,
    duck_db: Option<f32>,
    duck_threshold_db: Option<f32>,
    duck_attack_ms: Option<f32>,
    duck_hold_ms: Option<f32>,
    duck_release_ms: Option<f32>,
    sidechain_by: Option<usize>,
    sidechain_hpf_hz: Option<f32>,
    sidechain_lpf_hz: Option<f32>,
    deess_db: Option<f32>,
    deess_hz: Option<f32>,
}

impl InputEntry {
    /// The own values of its gate and compressor, those it does not name where its knobs have
    /// them; none when it names none.
    fn own(&self, what: &str) -> Result<OwnDynamics, ProfileError> {
        own_values(what, own_named!(self), self.gate, self.comp)
    }

    /// Its de-esser, with both numbers checked.
    fn deess(&self, what: &str) -> Result<DeessSettings, ProfileError> {
        let neutral = DeessSettings::default();
        DeessSettings {
            threshold_db: self.deess_db.unwrap_or(neutral.threshold_db),
            freq_hz: self.deess_hz.unwrap_or(neutral.freq_hz),
        }
        .checked()
        .map_err(|why| ProfileError(format!("{what}: {why}")))
    }

    /// Its sidechain, with every corner checked; the key is checked with the route
    /// ([`RouteSpec::validate`]).
    fn sidechain(&self, what: &str) -> Result<SidechainSettings, ProfileError> {
        let mut sidechain = SidechainSettings::default();
        let changes = [
            self.sidechain_by.map(SidechainChange::Key),
            self.sidechain_hpf_hz.map(SidechainChange::Hpf),
            self.sidechain_lpf_hz.map(SidechainChange::Lpf),
        ];
        for change in changes.into_iter().flatten() {
            sidechain.apply(change);
        }
        sidechain
            .checked()
            .map_err(|why| ProfileError(format!("{what}: {why}")))
    }

    /// Its ducker, with every number checked; the key is checked with the route
    /// ([`RouteSpec::validate`]), which knows how many inputs there are.
    fn duck(&self, what: &str) -> Result<DuckSettings, ProfileError> {
        let mut duck = DuckSettings::default();
        // The key first: alone, it brings its depth along.
        let changes = [
            self.duck_by.map(DuckChange::Key),
            self.duck_db.map(DuckChange::Depth),
            self.duck_threshold_db.map(DuckChange::Threshold),
            self.duck_attack_ms.map(DuckChange::Attack),
            self.duck_hold_ms.map(DuckChange::Hold),
            self.duck_release_ms.map(DuckChange::Release),
        ];
        for change in changes.into_iter().flatten() {
            duck.apply(change);
        }
        duck.checked()
            .map_err(|why| ProfileError(format!("{what}: {why}")))
    }

    /// Its channel strip, checked.
    fn strip(&self, what: &str) -> Result<StripSettings, ProfileError> {
        let neutral = StripSettings::default();
        StripSettings {
            polarity: self.polarity,
            hpf_hz: self.hpf_hz.unwrap_or(neutral.hpf_hz),
            lpf_hz: self.lpf_hz.unwrap_or(neutral.lpf_hz),
            delay_ms: self.delay_ms,
            width: self.width.unwrap_or(neutral.width),
        }
        .checked()
        .map_err(|why| ProfileError(format!("{what}: {why}")))
    }
}

/// One send of an input or of a scene's input: `{ bus = "A1", gain_db = -6, pre = true }`.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct SendEntry {
    bus: String,
    #[serde(default)]
    gain_db: f32,
    #[serde(default)]
    pre: bool,
}

/// The sends of `entries`, checked: a bus that exists, once, a gain in range.
fn sends(
    place: &str,
    entries: Vec<SendEntry>,
    buses: &[BusSpec],
) -> Result<Vec<SendSpec>, ProfileError> {
    let mut out: Vec<SendSpec> = Vec::with_capacity(entries.len());
    for entry in entries {
        let bus = bus_index(place, &entry.bus, buses)?;
        if out.iter().any(|send| send.bus == bus) {
            return fail(format!("{place} has two sends to bus {}", entry.bus));
        }
        check_gain(&format!("{place}, send to {}", entry.bus), entry.gain_db)?;
        out.push(SendSpec {
            bus,
            gain_db: entry.gain_db,
            pre: entry.pre,
        });
    }
    out.sort_by_key(|send| send.bus);
    Ok(out)
}

fn fail<T>(message: String) -> Result<T, ProfileError> {
    Err(ProfileError(message))
}

fn check_gain(what: &str, gain_db: f32) -> Result<(), ProfileError> {
    if GAIN_DB.contains(&gain_db) {
        Ok(())
    } else {
        fail(format!(
            "{what}: gain_db must be {} to {} dB, not {gain_db}",
            GAIN_DB.start(),
            GAIN_DB.end()
        ))
    }
}

fn check_label(what: &str, label: Option<&String>) -> Result<(), ProfileError> {
    if label.is_some_and(|label| label.trim().is_empty()) {
        return fail(format!("{what}: label must not be empty"));
    }
    Ok(())
}

fn check_pan(what: &str, pan: f32) -> Result<(), ProfileError> {
    if (-1.0..=1.0).contains(&pan) {
        Ok(())
    } else {
        fail(format!("{what}: pan must be -1 to 1, not {pan}"))
    }
}

/// The index of the bus called `name`, or an error for `what` listing the buses there are.
fn bus_index(what: &str, name: &str, buses: &[BusSpec]) -> Result<usize, ProfileError> {
    buses.iter().position(|b| b.name == name).ok_or_else(|| {
        let known: Vec<&str> = buses.iter().map(|b| b.name.as_str()).collect();
        ProfileError(format!(
            "{what} names bus \"{name}\", which is not defined (buses: {})",
            known.join(", ")
        ))
    })
}

/// What a scene `what` changes of the input at `index`.
fn scene_input(
    what: &str,
    index: usize,
    input: SceneInputEntry,
    buses: &[BusSpec],
) -> Result<SceneInput, ProfileError> {
    let place = format!("{what}, input {}", input.input);
    if let Some(gain_db) = input.gain_db {
        check_gain(&place, gain_db)?;
    }
    if let Some(pan) = input.pan {
        check_pan(&place, pan)?;
    }
    let routed = match input.buses {
        Some(names) => {
            if names.is_empty() {
                return fail(format!("{place} would feed no bus; mute it instead"));
            }
            let mut routed = Vec::with_capacity(names.len());
            for name in &names {
                let bus = bus_index(&place, name, buses)?;
                if routed.contains(&bus) {
                    return fail(format!("{place} names bus {name} twice"));
                }
                routed.push(bus);
            }
            routed.sort_unstable();
            if let Some(&bus) = routed.iter().find(|&&bus| buses[bus].minus == Some(index)) {
                return fail(format!(
                    "{place} routes the input to {}, its mix-minus bus",
                    buses[bus].name
                ));
            }
            Some(routed)
        }
        None => None,
    };
    for (key, amount) in [("gate", input.gate), ("comp", input.comp)] {
        if let Some(amount) = amount {
            pult_core::view::check_amount(key, amount)
                .map_err(|why| ProfileError(format!("{place}: {why}")))?;
        }
    }
    // Over the knobs the scene names, else over their start: what a scene brings must not hang on
    // what was there before it.
    let own = own_values(
        &place,
        own_named!(input),
        input.gate.unwrap_or(0.0),
        input.comp.unwrap_or(0.0),
    )?;
    if input.gain_db.is_none()
        && input.pan.is_none()
        && input.mute.is_none()
        && routed.is_none()
        && input.gate.is_none()
        && input.comp.is_none()
        && own == OwnDynamics::default()
        && input.automix.is_none()
        && input.sends.is_empty()
    {
        return fail(format!("{place} changes nothing"));
    }
    let scene_sends = sends(&place, input.sends, buses)?;
    Ok(SceneInput {
        input: index,
        gain_db: input.gain_db,
        pan: input.pan,
        muted: input.mute,
        buses: routed,
        gate: input.gate,
        comp: input.comp,
        own,
        automix: input.automix,
        sends: scene_sends,
    })
}

/// The own values `named` in the table `what`, over what the knobs `gate` and `comp` of that table
/// say, each checked.
fn own_values(
    what: &str,
    named: [(DynamicsParam, Option<f32>); 10],
    gate: f32,
    comp: f32,
) -> Result<OwnDynamics, ProfileError> {
    let mut own = OwnDynamics::default();
    for (param, value) in named {
        if let Some(value) = value {
            let change = (param.change(value).checked())
                .map_err(|why| ProfileError(format!("{what}: {why}")))?;
            own.apply(change, gate, comp);
        }
    }
    Ok(own)
}

/// The key of a single value of a gate or a compressor.
fn own_key(param: DynamicsParam) -> &'static str {
    match param {
        DynamicsParam::GateThreshold => "gate_threshold_db",
        DynamicsParam::GateRange => "gate_range_db",
        DynamicsParam::GateAttack => "gate_attack_ms",
        DynamicsParam::GateHold => "gate_hold_ms",
        DynamicsParam::GateRelease => "gate_release_ms",
        DynamicsParam::CompThreshold => "comp_threshold_db",
        DynamicsParam::CompRatio => "comp_ratio",
        DynamicsParam::CompAttack => "comp_attack_ms",
        DynamicsParam::CompRelease => "comp_release_ms",
        DynamicsParam::CompMakeup => "comp_makeup_db",
    }
}

/// The lines of the own values of a gate and a compressor. All of one that has any, also those the
/// knob would give: a file says them exactly then, whatever becomes of the knob.
fn render_own(text: &mut String, own: &OwnDynamics) {
    for param in DynamicsParam::all().filter(|param| own.has(param.is_gate())) {
        let _ = writeln!(text, "{} = {}", own_key(param), own.read(param, 0.0, 0.0));
    }
}

/// The own values of an input into its table; without any their keys go.
fn set_own(table: &mut Table, input: &InputSpec) {
    for param in DynamicsParam::all() {
        let key = own_key(param);
        if input.own.has(param.is_gate()) {
            // One the file does not name yet is written, as in [`render_own`].
            set_number_from(table, key, input.own.read(param, 0.0, 0.0), f32::NAN);
        } else {
            table.remove(key);
        }
    }
}

/// What a scene changes of the bands of a bus: each setting it names, with its band from 0.
fn scene_bands(
    what: &str,
    entries: Vec<EqEntry>,
) -> Result<Vec<(usize, BandChange)>, ProfileError> {
    let mut changes = Vec::new();
    let mut named = [false; EQ_BANDS];
    for entry in entries {
        let Some(index) = entry.band.checked_sub(1).filter(|&index| index < EQ_BANDS) else {
            return fail(format!(
                "{what} names band {}; bands are 1 to {EQ_BANDS}",
                entry.band
            ));
        };
        if std::mem::replace(&mut named[index], true) {
            return fail(format!("{what} names band {} twice", entry.band));
        }
        let settings = [
            entry.kind.map(BandChange::Kind),
            entry.freq_hz.map(BandChange::Freq),
            entry.gain_db.map(BandChange::Gain),
            entry.q.map(BandChange::Q),
            entry.threshold_db.map(BandChange::Threshold),
        ];
        let before = changes.len();
        for setting in settings.into_iter().flatten() {
            let setting = setting
                .checked()
                .map_err(|why| ProfileError(format!("{what}, band {}: {why}", entry.band)))?;
            changes.push((index, setting));
        }
        if changes.len() == before {
            return fail(format!("{what}, band {} changes nothing", entry.band));
        }
    }
    Ok(changes)
}

/// The scene `entry` against what the route has; `count` is its number of inputs.
fn scene(entry: SceneEntry, route: &RouteSpec) -> Result<SceneSpec, ProfileError> {
    let (count, buses) = (route.inputs.len(), &route.buses);
    if entry.name.is_empty() || entry.name != entry.name.trim() {
        return fail(format!(
            "scene \"{}\": a name must not be empty or start or end with a space",
            entry.name
        ));
    }
    let what = format!("scene \"{}\"", entry.name);
    if entry.blend_ms > MAX_RAMP_MS {
        return fail(format!(
            "{what}: blend_ms must be at most {MAX_RAMP_MS}, not {}",
            entry.blend_ms
        ));
    }
    if entry.input.is_empty() && entry.bus.is_empty() && entry.vca.is_empty() {
        return fail(format!("{what} changes nothing"));
    }
    let mut inputs: Vec<SceneInput> = Vec::with_capacity(entry.input.len());
    for input in entry.input {
        let Some(index) = input.input.checked_sub(1).filter(|&index| index < count) else {
            return fail(format!(
                "{what} names input {}; inputs are 1 to {count}",
                input.input
            ));
        };
        if inputs.iter().any(|known| known.input == index) {
            return fail(format!("{what} names input {} twice", input.input));
        }
        inputs.push(scene_input(&what, index, input, buses)?);
    }
    let mut scene_buses: Vec<SceneBus> = Vec::with_capacity(entry.bus.len());
    for bus in entry.bus {
        let index = bus_index(&what, &bus.bus, buses)?;
        if scene_buses.iter().any(|known| known.bus == index) {
            return fail(format!("{what} names bus {} twice", bus.bus));
        }
        let place = format!("{what}, bus {}", bus.bus);
        if let Some(gain_db) = bus.gain_db {
            check_gain(&place, gain_db)?;
        }
        let eq = scene_bands(&place, bus.eq)?;
        if bus.gain_db.is_none()
            && bus.mute.is_none()
            && bus.eq_on.is_none()
            && bus.mix.is_none()
            && eq.is_empty()
        {
            return fail(format!("{place} changes nothing"));
        }
        scene_buses.push(SceneBus {
            bus: index,
            gain_db: bus.gain_db,
            muted: bus.mute,
            eq_on: bus.eq_on,
            mix: bus.mix,
            eq,
        });
    }
    Ok(SceneSpec {
        name: entry.name,
        blend_ms: entry.blend_ms,
        inputs,
        buses: scene_buses,
        vcas: scene_vcas(&what, entry.vca, &route.vcas)?,
    })
}

/// What a scene (`what`) changes of the VCAs of the route.
fn scene_vcas(
    what: &str,
    entries: Vec<SceneVcaEntry>,
    vcas: &[VcaSpec],
) -> Result<Vec<SceneVca>, ProfileError> {
    let mut changes: Vec<SceneVca> = Vec::with_capacity(entries.len());
    for entry in entries {
        let vca = pult_core::vca::find(&entry.vca, vcas.iter().map(|vca| &vca.name))
            .map_err(|why| ProfileError(format!("{what}: {why}")))?;
        let place = format!("{what}, vca {}", vcas[vca].name);
        if changes.iter().any(|known| known.vca == vca) {
            return fail(format!("{what} names vca {} twice", vcas[vca].name));
        }
        if let Some(gain_db) = entry.gain_db {
            check_gain(&place, gain_db)?;
        }
        if entry.gain_db.is_none() && entry.mute.is_none() {
            return fail(format!("{place} changes nothing"));
        }
        changes.push(SceneVca {
            vca,
            gain_db: entry.gain_db,
            muted: entry.mute,
        });
    }
    Ok(changes)
}

/// Refuses a buffering outside [`LATENCY_MS`].
fn check_latency(ms: u32) -> Result<(), String> {
    if LATENCY_MS.contains(&ms) {
        return Ok(());
    }
    Err(format!(
        "latency_ms must be {} to {}, not {ms}",
        LATENCY_MS.start(),
        LATENCY_MS.end()
    ))
}

/// The inputs of a profile, checked, with the buses they feed as indices into `buses`.
fn inputs(entries: Vec<InputEntry>, buses: &[BusSpec]) -> Result<Vec<InputSpec>, ProfileError> {
    let mut inputs = Vec::with_capacity(entries.len());
    for (number, mut entry) in entries.into_iter().enumerate() {
        let (name, kind) = match (entry.device.take(), entry.process.take()) {
            (Some(device), None) => (device, InputKind::Device),
            (None, Some(program)) => (program, InputKind::Process),
            (Some(_), Some(_)) => {
                return fail(format!(
                    "input {}: give either device or process, not both",
                    number + 1
                ));
            }
            (None, None) => {
                return fail(format!("input {}: needs a device or a process", number + 1));
            }
        };
        let what = format!("input \"{name}\"");
        check_gain(&what, entry.gain_db)?;
        check_label(&what, entry.label.as_ref())?;
        if let Some(ms) = entry.latency_ms {
            check_latency(ms).map_err(|why| ProfileError(format!("{what}: {why}")))?;
        }
        check_pan(&what, entry.pan)?;
        for (key, amount) in [("gate", entry.gate), ("comp", entry.comp)] {
            pult_core::view::check_amount(key, amount)
                .map_err(|why| ProfileError(format!("{what}: {why}")))?;
        }
        let mut routed = Vec::with_capacity(entry.buses.len());
        for name in &entry.buses {
            let Some(index) = buses.iter().position(|b| &b.name == name) else {
                let known: Vec<&str> = buses.iter().map(|b| b.name.as_str()).collect();
                return fail(format!(
                    "{what} feeds bus \"{name}\", which is not defined (buses: {})",
                    known.join(", ")
                ));
            };
            routed.push(index);
        }
        let strip = entry.strip(&what)?;
        let eq = bands(&what, std::mem::take(&mut entry.eq))?;
        let limit_db = match entry.limit_db {
            Some(db) => match pult_core::limiter::LimitChange::Ceiling(db).checked() {
                Ok(_) => db,
                Err(why) => return fail(format!("{what}: {why}")),
            },
            None => pult_core::limiter::LimitSettings::INPUT.ceiling_db,
        };
        let own = entry.own(&what)?;
        let duck = entry.duck(&what)?;
        let sidechain = entry.sidechain(&what)?;
        let deess = entry.deess(&what)?;
        inputs.push(InputSpec {
            device: name,
            kind,
            label: entry.label,
            latency_ms: entry.latency_ms,
            gain_db: entry.gain_db,
            pan: entry.pan,
            gate: entry.gate,
            comp: entry.comp,
            own,
            muted: entry.mute,
            recall_safe: entry.recall_safe,
            automix: entry.automix,
            automix_weight_db: {
                if !(-12.0..=12.0).contains(&entry.automix_weight_db) {
                    return fail(format!(
                        "{what}: automix_weight_db must be -12 to 12, not {}",
                        entry.automix_weight_db
                    ));
                }
                entry.automix_weight_db
            },
            sends: sends(&what, entry.sends, buses)?,
            strip,
            talkback: entry.talkback,
            eq_on: entry.eq_on.unwrap_or(true),
            eq,
            eq_pre: entry.eq_pre,
            limit_on: entry.limit_on,
            limit_db,
            duck,
            sidechain,
            deess,
            buses: routed,
        });
    }
    Ok(inputs)
}

/// The bands of a bus from its `[[bus.eq]]` entries; a band without an entry stays flat.
fn bands(what: &str, entries: Vec<EqEntry>) -> Result<[Band; EQ_BANDS], ProfileError> {
    let mut bands = Band::all_flat();
    let mut named = [false; EQ_BANDS];
    for entry in entries {
        let Some(index) = entry.band.checked_sub(1).filter(|&index| index < EQ_BANDS) else {
            return fail(format!(
                "{what} names band {}; bands are 1 to {EQ_BANDS}",
                entry.band
            ));
        };
        if std::mem::replace(&mut named[index], true) {
            return fail(format!("{what} names band {} twice", entry.band));
        }
        let start = bands[index];
        bands[index] = Band {
            kind: entry.kind.unwrap_or(start.kind),
            freq_hz: entry.freq_hz.unwrap_or(start.freq_hz),
            gain_db: entry.gain_db.unwrap_or(start.gain_db),
            q: entry.q.unwrap_or(start.q),
            threshold_db: entry.threshold_db.unwrap_or(start.threshold_db),
        }
        .checked()
        .map_err(|why| ProfileError(format!("{what}, band {}: {why}", entry.band)))?;
    }
    Ok(bands)
}

/// The buses of a profile, each checked.
fn buses(entries: Vec<BusEntry>) -> Result<Vec<BusSpec>, ProfileError> {
    let mut buses: Vec<BusSpec> = Vec::with_capacity(entries.len());
    for entry in entries {
        if !valid_bus_name(&entry.name) {
            return fail(format!(
                "bus name \"{}\" must be 1 to {MAX_BUS_NAME} letters, digits, - or _",
                entry.name
            ));
        }
        if buses.iter().any(|b| b.name == entry.name) {
            return fail(format!("bus \"{}\" is defined twice", entry.name));
        }
        check_gain(&format!("bus {}", entry.name), entry.gain_db)?;
        check_label(&format!("bus {}", entry.name), entry.label.as_ref())?;
        let (comp, comp_mix, comp_hpf_hz) = bus_comp_of(&entry)?;
        let multiband = multiband_of(&entry)?;
        let dim_db = match entry.dim_db.map(pult_core::view::check_dim).transpose() {
            Ok(db) => db.unwrap_or(pult_core::view::DEFAULT_DIM_DB),
            Err(why) => return fail(format!("bus {}: {why}", entry.name)),
        };
        let delay_ms = match pult_core::busdelay::check_delay(entry.delay_ms) {
            Ok(ms) => ms,
            Err(why) => return fail(format!("bus {}: {why}", entry.name)),
        };
        let eq = bands(&format!("bus {}", entry.name), entry.eq)?;
        let limit = LimitSettings {
            on: entry.limit_on.unwrap_or(true),
            ceiling_db: entry.limit_db.unwrap_or(DEFAULT_CEILING_DB),
            lookahead_ms: entry.limit_lookahead_ms.unwrap_or(DEFAULT_LOOKAHEAD_MS),
        };
        for change in limit.levels() {
            if let Err(why) = change.checked() {
                return fail(format!("bus {}: {why}", entry.name));
            }
        }
        buses.push(BusSpec {
            name: entry.name,
            device: entry.device,
            backup: entry.backup,
            label: entry.label,
            gain_db: entry.gain_db,
            muted: entry.mute,
            recall_safe: entry.recall_safe,
            eq_on: entry.eq_on.unwrap_or(true),
            eq,
            limit,
            monitor: entry.monitor,
            // A number from 1 here; checked against the inputs once they are read.
            minus: entry.minus,
            comp,
            comp_mix,
            comp_hpf_hz,
            mix: entry.mix,
            multiband,
            dim_db,
            delay_ms,
        });
    }
    Ok(buses)
}

fn valid_bus_name(name: &str) -> bool {
    (1..=MAX_BUS_NAME).contains(&name.len())
        && name
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_')
}

/// Reads a profile from TOML text.
///
/// # Errors
///
/// [`ProfileError`] for a syntax error (with line and column), an unknown key, a value out
/// of range, a bad or repeated bus name, an input feeding an unknown bus, a scene naming what
/// the route does not have, or a route that [`RouteSpec::validate`] refuses.
pub fn parse(text: &str) -> Result<RouteSpec, ProfileError> {
    let file: File = toml::from_str(text).map_err(|e| ProfileError(e.to_string()))?;
    let latency_ms = file.latency_ms.unwrap_or(DEFAULT_LATENCY_MS);
    check_latency(latency_ms).map_err(ProfileError)?;

    let buses = buses(file.bus)?;

    let inputs = inputs(file.input, &buses)?;

    let buses = minus_buses(buses, &inputs)?;

    let mut spec = RouteSpec {
        inputs,
        buses,
        latency_ms,
        scenes: Vec::with_capacity(file.scene.len()),
        pfl: file.pfl,
        vcas: Vec::with_capacity(file.vca.len()),
        record_dir: file.record_dir,
        events: Vec::with_capacity(file.event.len()),
        events_on: file.events_on,
    };
    for entry in file.vca {
        vca(text, entry, &mut spec)?;
    }
    for entry in file.scene {
        let scene = scene(entry, &spec)?;
        if spec
            .scenes
            .iter()
            .any(|known| known.name.eq_ignore_ascii_case(&scene.name))
        {
            return fail(format!("scene \"{}\" is defined twice", scene.name));
        }
        spec.scenes.push(scene);
    }
    for (index, entry) in file.event.into_iter().enumerate() {
        let event = event(index + 1, &entry, &spec)?;
        spec.events.push(event);
    }
    spec.validate().map_err(|err| match err {
        Error::InvalidRoute(why) => ProfileError(why),
        other => ProfileError(other.to_string()),
    })?;
    Ok(spec)
}

/// The event `entry`, the `number`th of the profile, against what the route `spec` has.
fn event(number: usize, entry: &EventEntry, spec: &RouteSpec) -> Result<EventSpec, ProfileError> {
    let words = Trigger::ALL.map(Trigger::word).join(", ");
    let Some(word) = &entry.when else {
        return fail(format!("event {number} has no when; it is one of {words}"));
    };
    let Some(when) = Trigger::ALL.into_iter().find(|t| t.word() == word) else {
        return fail(format!(
            "event {number}: when = \"{word}\" is none of {words}"
        ));
    };
    let what = format!("event {number} ({when})");
    if let Some(key) = entry.other.keys().next() {
        return fail(format!(
            "{what}: \"{key}\" is nothing an event can do or knows; it changes to a scene, or sets \
             mute or gain_db (with ramp_ms) of its target, and of says whose event it is"
        ));
    }
    let of = match &entry.of {
        None => None,
        Some(SourceEntry::Bus(name)) => Some(Target::Bus(bus_index(&what, name, &spec.buses)?)),
        Some(SourceEntry::Input(place)) => Some(event_input(&what, &place.to_string(), spec)?),
    };
    let program = |index: usize| spec.inputs[index].kind == InputKind::Process;
    match of {
        Some(Target::Input(index)) if program(index) != when.is_program() => {
            let (is, use_it) = if program(index) {
                ("a program", "program_start or program_end")
            } else {
                ("a device", "device_lost or device_back")
            };
            return fail(format!("{what}: input {} is {is}; use {use_it}", index + 1));
        }
        Some(Target::Bus(_)) if when.is_program() => {
            return fail(format!(
                "{what}: a bus is no program; use device_lost or device_back"
            ));
        }
        None if when.is_program() && !(0..spec.inputs.len()).any(program) => {
            return fail(format!("{what}: no input is a program"));
        }
        _ => {}
    }
    let action = event_action(&what, entry, spec)?;
    Ok(EventSpec { when, of, action })
}

/// The input at the place `number` (from 1) that the event `what` names.
fn event_input(what: &str, number: &str, spec: &RouteSpec) -> Result<Target, ProfileError> {
    let count = spec.inputs.len();
    match number.parse::<usize>() {
        Ok(place) if (1..=count).contains(&place) => Ok(Target::Input(place - 1)),
        _ => fail(format!(
            "{what} names input {number}; inputs are 1 to {count}"
        )),
    }
}

/// The one thing the event `what` does.
fn event_action(
    what: &str,
    entry: &EventEntry,
    spec: &RouteSpec,
) -> Result<EventAction, ProfileError> {
    if entry.ramp_ms.is_some() && entry.gain_db.is_none() {
        return fail(format!("{what}: ramp_ms goes with gain_db only"));
    }
    match (&entry.scene, entry.mute, entry.gain_db) {
        (Some(name), None, None) => {
            if entry.target.is_some() {
                return fail(format!("{what}: a scene needs no target"));
            }
            let same = |scene: &&SceneSpec| scene.name.eq_ignore_ascii_case(name);
            match spec.scenes.iter().find(same) {
                Some(scene) => Ok(EventAction::Scene(scene.name.clone())),
                None => fail(format!("{what}: there is no scene \"{name}\"")),
            }
        }
        (None, Some(on), None) => Ok(EventAction::Mute(event_target(what, entry, spec)?, on)),
        (None, None, Some(gain_db)) => {
            check_gain(what, gain_db)?;
            let ramp_ms = entry.ramp_ms.unwrap_or(0);
            if ramp_ms > MAX_RAMP_MS {
                return fail(format!(
                    "{what}: ramp_ms must be at most {MAX_RAMP_MS}, not {ramp_ms}"
                ));
            }
            let target = event_target(what, entry, spec)?;
            Ok(EventAction::Gain(target, gain_db, ramp_ms))
        }
        _ => fail(format!(
            "{what} needs exactly one of scene, mute and gain_db"
        )),
    }
}

/// Whose setting the event `what` changes: `input/2`, `bus/A1` or `vca/Band`.
fn event_target(
    what: &str,
    entry: &EventEntry,
    spec: &RouteSpec,
) -> Result<EventTarget, ProfileError> {
    let Some(target) = &entry.target else {
        return fail(format!(
            "{what} needs a target: \"input/2\", \"bus/A1\" or \"vca/Band\""
        ));
    };
    match target.split_once('/') {
        Some(("input", number)) => event_input(what, number, spec).map(EventTarget::Strip),
        Some(("bus", name)) => {
            let bus = bus_index(what, name, &spec.buses)?;
            Ok(EventTarget::Strip(Target::Bus(bus)))
        }
        Some(("vca", name)) => {
            let vca = pult_core::vca::find(name, spec.vcas.iter().map(|vca| &vca.name))
                .map_err(|why| ProfileError(format!("{what}: {why}")))?;
            Ok(EventTarget::Vca(spec.vcas[vca].name.clone()))
        }
        _ => fail(format!(
            "{what}: \"{target}\" is no target; it is \"input/2\", \"bus/A1\" or \"vca/Band\""
        )),
    }
}

/// The line of `text` that byte `at` is in, from 1.
fn line_of(text: &str, at: usize) -> usize {
    text.get(..at)
        .map_or(1, |before| before.matches('\n').count() + 1)
}

/// Reads the VCA `entry` of the profile `text` into `spec`, whose inputs and buses are there.
fn vca(text: &str, entry: VcaEntry, spec: &mut RouteSpec) -> Result<(), ProfileError> {
    let line = line_of(text, entry.name.span().start);
    let name = entry.name.into_inner();
    let mut inputs = Vec::with_capacity(entry.inputs.len());
    for number in entry.inputs {
        let line = line_of(text, number.span().start);
        let number = number.into_inner();
        if number == 0 || number > spec.inputs.len() {
            return fail(format!(
                "line {line}: vca \"{name}\": there is no input {number}; inputs are 1 to {}",
                spec.inputs.len()
            ));
        }
        inputs.push(number - 1);
    }
    let mut buses = Vec::with_capacity(entry.buses.len());
    for bus in entry.buses {
        let line = line_of(text, bus.span().start);
        let bus = bus.into_inner();
        let Some(index) = spec.buses.iter().position(|known| known.name == bus) else {
            let known: Vec<&str> = spec.buses.iter().map(|bus| bus.name.as_str()).collect();
            return fail(format!(
                "line {line}: vca \"{name}\": there is no bus \"{bus}\"; buses: {}",
                known.join(", ")
            ));
        };
        buses.push(index);
    }
    spec.vcas.push(VcaSpec {
        name,
        inputs,
        buses,
        gain_db: entry.gain_db,
        muted: entry.mute,
        recall_safe: entry.recall_safe,
    });
    match spec.vca_problem(spec.vcas.len() - 1) {
        Some(why) => fail(format!("line {line}: {why}")),
        None => Ok(()),
    }
}

/// The `[[vca]]` tables of `spec`.
fn render_vcas(text: &mut String, spec: &RouteSpec) {
    for vca in &spec.vcas {
        let _ = write!(text, "\n[[vca]]\nname = {}\n", quoted(&vca.name));
        if !vca.inputs.is_empty() {
            let numbers: Vec<String> = vca.inputs.iter().map(|i| (i + 1).to_string()).collect();
            let _ = writeln!(text, "inputs = [{}]", numbers.join(", "));
        }
        if !vca.buses.is_empty() {
            let names: Vec<String> = vca
                .buses
                .iter()
                .map(|&bus| quoted(&spec.buses[bus].name))
                .collect();
            let _ = writeln!(text, "buses = [{}]", names.join(", "));
        }
        let _ = writeln!(text, "gain_db = {}\nmute = {}", vca.gain_db, vca.muted);
        if vca.recall_safe {
            text.push_str("recall_safe = true\n");
        }
    }
}

/// The bus compressor of `entry`, checked: knob, mix in percent, sidechain filter in Hz.
fn bus_comp_of(entry: &BusEntry) -> Result<(f32, f32, f32), ProfileError> {
    let (low, high) = pult_core::buscomp::HPF_HZ;
    let comp = pult_core::view::check_amount("comp", entry.comp)
        .map_err(|why| ProfileError(format!("bus {}: {why}", entry.name)))?;
    let mix = entry.comp_mix.unwrap_or(100.0);
    if !(0.0..=100.0).contains(&mix) {
        return fail(format!(
            "bus {}: comp_mix must be 0 to 100, not {mix}",
            entry.name
        ));
    }
    let hz = entry.comp_hpf_hz.unwrap_or(low);
    if !(low..=high).contains(&hz) {
        return fail(format!(
            "bus {}: comp_hpf_hz must be {low} to {high}, not {hz}",
            entry.name
        ));
    }
    Ok((comp, mix, hz))
}

/// The multiband compressor of a bus entry, checked.
fn multiband_of(entry: &BusEntry) -> Result<MultibandSettings, ProfileError> {
    let start = MultibandSettings::default();
    MultibandSettings {
        bands: [entry.mb_low, entry.mb_mid, entry.mb_high],
        low_hz: entry.mb_low_hz.unwrap_or(start.low_hz),
        high_hz: entry.mb_high_hz.unwrap_or(start.high_hz),
    }
    .checked()
    .map_err(|why| ProfileError(format!("bus {}: {why}", entry.name)))
}

/// The keys of a multiband compressor with their values and what they start as.
fn multiband_keys(settings: &MultibandSettings) -> [(&'static str, f32, f32); 5] {
    let start = MultibandSettings::default();
    [
        ("mb_low", settings.bands[0], 0.0),
        ("mb_mid", settings.bands[1], 0.0),
        ("mb_high", settings.bands[2], 0.0),
        ("mb_low_hz", settings.low_hz, start.low_hz),
        ("mb_high_hz", settings.high_hz, start.high_hz),
    ]
}

/// The lines of a bus compressor that is not as it starts.
#[allow(clippy::float_cmp)] // Exactly: as it starts, or written down.
fn render_comp(text: &mut String, bus: &BusSpec) {
    if bus.comp != 0.0 {
        let _ = writeln!(text, "comp = {}", bus.comp);
    }
    if bus.comp_mix != 100.0 {
        let _ = writeln!(text, "comp_mix = {}", bus.comp_mix);
    }
    if bus.comp_hpf_hz != pult_core::buscomp::HPF_HZ.0 {
        let _ = writeln!(text, "comp_hpf_hz = {}", bus.comp_hpf_hz);
    }
    for (key, value, start) in multiband_keys(&bus.multiband) {
        if value != start {
            let _ = writeln!(text, "{key} = {value}");
        }
    }
    if !bus.mix.is_stereo() {
        let _ = writeln!(text, "mix = \"{}\"", bus.mix.word());
    }
    if bus.dim_db != pult_core::view::DEFAULT_DIM_DB {
        let _ = writeln!(text, "dim_db = {}", bus.dim_db);
    }
    if bus.delay_ms != 0.0 {
        let _ = writeln!(text, "delay_ms = {}", bus.delay_ms);
    }
}

fn render_limit(text: &mut String, bus: &BusSpec) {
    if !bus.limit.on {
        text.push_str("limit_on = false\n");
    }
    #[allow(clippy::float_cmp)] // Exactly: as it starts, or written down.
    if bus.limit.ceiling_db != DEFAULT_CEILING_DB {
        let _ = writeln!(text, "limit_db = {}", bus.limit.ceiling_db);
    }
    #[allow(clippy::float_cmp)] // Exactly: as it starts, or written down.
    if bus.limit.lookahead_ms != DEFAULT_LOOKAHEAD_MS {
        let _ = writeln!(text, "limit_lookahead_ms = {}", bus.limit.lookahead_ms);
    }
}

/// Writes `spec` as a profile that [`parse`] reads back to the same spec.
#[must_use]
pub fn render(spec: &RouteSpec) -> String {
    // Writing into a String cannot fail.
    let mut text = String::from("# pult profile, saved from a running route.\n\n");
    let _ = writeln!(text, "latency_ms = {}", spec.latency_ms);
    if spec.pfl {
        let _ = writeln!(text, "pfl = true");
    }
    if spec.events_on {
        let _ = writeln!(text, "events_on = true");
    }
    text.push_str(&text_line("record_dir", spec.record_dir.as_ref()));
    for bus in &spec.buses {
        let _ = write!(
            text,
            "\n[[bus]]\nname = {}\ndevice = {}\n{}{}gain_db = {}\nmute = {}\n",
            quoted(&bus.name),
            quoted(&bus.device),
            text_line("backup", bus.backup.as_ref()),
            text_line("label", bus.label.as_ref()),
            bus.gain_db,
            bus.muted
        );
        if !bus.eq_on {
            text.push_str("eq_on = false\n");
        }
        if bus.recall_safe {
            text.push_str("recall_safe = true\n");
        }
        if bus.monitor {
            text.push_str("monitor = true\n");
        }
        if let Some(input) = bus.minus {
            let _ = writeln!(text, "minus = {}", input + 1);
        }
        render_limit(&mut text, bus);
        render_comp(&mut text, bus);
        // Only the bands that are not as they start: most buses have none.
        for (index, band) in bus.eq.iter().enumerate() {
            if *band != Band::at(index) {
                let _ = write!(
                    text,
                    "\n[[bus.eq]]\nband = {}\nkind = {}\nfreq_hz = {}\ngain_db = {}\nq = {}\n",
                    index + 1,
                    quoted(band.kind.word()),
                    band.freq_hz,
                    band.gain_db,
                    band.q
                );
                render_threshold(&mut text, band);
            }
        }
    }
    for input in &spec.inputs {
        render_input(&mut text, spec, input);
    }
    render_vcas(&mut text, spec);
    for scene in &spec.scenes {
        render_scene(&mut text, spec, scene);
    }
    for event in &spec.events {
        render_event(&mut text, spec, event);
    }
    text
}

/// The `[[event]]` table of `event`.
fn render_event(text: &mut String, spec: &RouteSpec, event: &EventSpec) {
    let _ = write!(text, "\n[[event]]\nwhen = \"{}\"\n", event.when);
    let _ = match event.of {
        None => Ok(()),
        Some(Target::Input(index)) => writeln!(text, "of = {}", index + 1),
        Some(Target::Bus(index)) => writeln!(text, "of = {}", quoted(&spec.buses[index].name)),
    };
    let target = |target: &EventTarget| {
        quoted(&match target {
            EventTarget::Strip(Target::Input(index)) => format!("input/{}", index + 1),
            EventTarget::Strip(Target::Bus(index)) => format!("bus/{}", spec.buses[*index].name),
            EventTarget::Vca(name) => format!("vca/{name}"),
        })
    };
    let _ = match &event.action {
        EventAction::Scene(name) => writeln!(text, "scene = {}", quoted(name)),
        EventAction::Mute(whose, on) => {
            writeln!(text, "target = {}\nmute = {on}", target(whose))
        }
        EventAction::Gain(whose, gain_db, ramp_ms) => {
            let _ = writeln!(text, "target = {}\ngain_db = {gain_db}", target(whose));
            if *ramp_ms > 0 {
                writeln!(text, "ramp_ms = {ramp_ms}")
            } else {
                Ok(())
            }
        }
    };
}

/// The `[[scene]]` table of `scene` with what it changes.
fn render_scene(text: &mut String, spec: &RouteSpec, scene: &SceneSpec) {
    let _ = write!(text, "\n[[scene]]\nname = {}\n", quoted(&scene.name));
    if scene.blend_ms > 0 {
        let _ = writeln!(text, "blend_ms = {}", scene.blend_ms);
    }
    for input in &scene.inputs {
        let _ = write!(text, "\n[[scene.input]]\ninput = {}\n", input.input + 1);
        render_changes(text, input.gain_db, input.pan, input.muted);
        for (key, amount) in [("gate", input.gate), ("comp", input.comp)] {
            if let Some(amount) = amount {
                let _ = writeln!(text, "{key} = {amount}");
            }
        }
        render_own(text, &input.own);
        if let Some(buses) = &input.buses {
            let names: Vec<String> = buses
                .iter()
                .map(|&bus| quoted(&spec.buses[bus].name))
                .collect();
            let _ = writeln!(text, "buses = [{}]", names.join(", "));
        }
        if let Some(on) = input.automix {
            let _ = writeln!(text, "automix = {on}");
        }
        if !input.sends.is_empty() {
            let _ = writeln!(text, "sends = [{}]", render_sends(spec, &input.sends));
        }
    }
    for vca in &scene.vcas {
        let name = quoted(&spec.vcas[vca.vca].name);
        let _ = write!(text, "\n[[scene.vca]]\nvca = {name}\n");
        render_changes(text, vca.gain_db, None, vca.muted);
    }
    for bus in &scene.buses {
        let name = quoted(&spec.buses[bus.bus].name);
        let _ = write!(text, "\n[[scene.bus]]\nbus = {name}\n");
        render_changes(text, bus.gain_db, None, bus.muted);
        if let Some(on) = bus.eq_on {
            let _ = writeln!(text, "eq_on = {on}");
        }
        if let Some(mode) = bus.mix {
            let _ = writeln!(text, "mix = \"{}\"", mode.word());
        }
        for settings in bus.eq.chunk_by(|a, b| a.0 == b.0) {
            let _ = write!(text, "\n[[scene.bus.eq]]\nband = {}\n", settings[0].0 + 1);
            for (_, setting) in settings {
                let _ = match setting {
                    BandChange::Kind(kind) => {
                        writeln!(text, "kind = {}", quoted(kind.word()))
                    }
                    BandChange::Freq(hz) => writeln!(text, "freq_hz = {hz}"),
                    BandChange::Gain(db) => writeln!(text, "gain_db = {db}"),
                    BandChange::Q(q) => writeln!(text, "q = {q}"),
                    BandChange::Threshold(db) => writeln!(text, "threshold_db = {db}"),
                };
            }
        }
    }
}

/// The `[[input]]` table of `input`.
fn render_input(text: &mut String, spec: &RouteSpec, input: &InputSpec) {
    let key = match input.kind {
        InputKind::Device => "device",
        InputKind::Process => "process",
    };
    let buses: Vec<String> = input
        .buses
        .iter()
        .map(|&bus| quoted(&spec.buses[bus].name))
        .collect();
    let _ = write!(
        text,
        "\n[[input]]\n{key} = {}\nbuses = [{}]\n{}gain_db = {}\npan = {}\n",
        quoted(&input.device),
        buses.join(", "),
        text_line("label", input.label.as_ref()),
        input.gain_db,
        input.pan,
    );
    if let Some(ms) = input.latency_ms {
        let _ = writeln!(text, "latency_ms = {ms}");
    }
    // Only when they are on: most inputs have neither.
    for (key, amount) in [("gate", input.gate), ("comp", input.comp)] {
        if amount > 0.0 {
            let _ = writeln!(text, "{key} = {amount}");
        }
    }
    render_own(text, &input.own);
    let _ = writeln!(text, "mute = {}", input.muted);
    if input.automix {
        let _ = writeln!(text, "automix = true");
    }
    if input.automix_weight_db != 0.0 {
        let _ = writeln!(text, "automix_weight_db = {}", input.automix_weight_db);
    }
    if !input.sends.is_empty() {
        let _ = writeln!(text, "sends = [{}]", render_sends(spec, &input.sends));
    }
    render_strip(text, &input.strip);
    if input.recall_safe {
        let _ = writeln!(text, "recall_safe = true");
    }
    if input.talkback {
        let _ = writeln!(text, "talkback = true");
    }
    render_duck(text, &input.duck);
    render_sidechain(text, &input.sidechain);
    render_deess(text, input.deess);
    render_input_eq(text, input);
}

/// The lines of the equalizer and the limiter of an input that are not as they start; the bands
/// last, since a table of them ends the keys of the input.
#[allow(clippy::float_cmp)] // Exactly: as it starts, or written down.
fn render_threshold(text: &mut String, band: &Band) {
    if band.is_dynamic() {
        let _ = writeln!(text, "threshold_db = {}", band.threshold_db);
    }
}

fn render_input_eq(text: &mut String, input: &InputSpec) {
    if !input.eq_on {
        text.push_str("eq_on = false\n");
    }
    if input.eq_pre {
        text.push_str("eq_pre = true\n");
    }
    if input.limit_on {
        text.push_str("limit_on = true\n");
    }
    if input.limit_db != pult_core::limiter::LimitSettings::INPUT.ceiling_db {
        let _ = writeln!(text, "limit_db = {}", input.limit_db);
    }
    for (index, band) in input.eq.iter().enumerate() {
        if *band != Band::at(index) {
            let _ = write!(
                text,
                "\n[[input.eq]]\nband = {}\nkind = {}\nfreq_hz = {}\ngain_db = {}\nq = {}\n",
                index + 1,
                quoted(band.kind.word()),
                band.freq_hz,
                band.gain_db,
                band.q
            );
            render_threshold(text, band);
        }
    }
}

/// The lines of a de-esser that is not as it starts.
#[allow(clippy::float_cmp)] // Exactly: as it starts, or written down.
fn render_deess(text: &mut String, deess: DeessSettings) {
    let neutral = DeessSettings::default();
    if deess.threshold_db != neutral.threshold_db {
        let _ = writeln!(text, "deess_db = {}", deess.threshold_db);
    }
    if deess.freq_hz != neutral.freq_hz {
        let _ = writeln!(text, "deess_hz = {}", deess.freq_hz);
    }
}

/// The lines of a sidechain that is not as it starts.
#[allow(clippy::float_cmp)] // Exactly: as it starts, or written down.
fn render_sidechain(text: &mut String, sidechain: &SidechainSettings) {
    let neutral = SidechainSettings::default();
    if sidechain.key > 0 {
        let _ = writeln!(text, "sidechain_by = {}", sidechain.key);
    }
    if sidechain.hpf_hz != neutral.hpf_hz {
        let _ = writeln!(text, "sidechain_hpf_hz = {}", sidechain.hpf_hz);
    }
    if sidechain.lpf_hz != neutral.lpf_hz {
        let _ = writeln!(text, "sidechain_lpf_hz = {}", sidechain.lpf_hz);
    }
}

/// The lines of a ducker that is not as it starts. With a key its depth is always written: a
/// key alone would read back with the depth a first key brings.
#[allow(clippy::float_cmp)] // Exactly: as it starts, or written down.
fn render_duck(text: &mut String, duck: &DuckSettings) {
    let neutral = DuckSettings::default();
    if duck.key > 0 {
        let _ = writeln!(text, "duck_by = {}", duck.key);
    }
    if duck.key > 0 || duck.depth_db != neutral.depth_db {
        let _ = writeln!(text, "duck_db = {}", duck.depth_db);
    }
    for (key, value, start) in [
        ("duck_threshold_db", duck.threshold_db, neutral.threshold_db),
        ("duck_attack_ms", duck.attack_ms, neutral.attack_ms),
        ("duck_hold_ms", duck.hold_ms, neutral.hold_ms),
        ("duck_release_ms", duck.release_ms, neutral.release_ms),
    ] {
        if value != start {
            let _ = writeln!(text, "{key} = {value}");
        }
    }
}

/// The lines of a channel strip that is not as it starts.
#[allow(clippy::float_cmp)] // Exactly: as it starts, or written down.
fn render_strip(text: &mut String, strip: &StripSettings) {
    let neutral = StripSettings::default();
    if strip.polarity {
        let _ = writeln!(text, "polarity = true");
    }
    for (key, value, start) in [
        ("hpf_hz", strip.hpf_hz, neutral.hpf_hz),
        ("lpf_hz", strip.lpf_hz, neutral.lpf_hz),
        ("delay_ms", strip.delay_ms, neutral.delay_ms),
        ("width", strip.width, neutral.width),
    ] {
        if value != start {
            let _ = writeln!(text, "{key} = {value}");
        }
    }
}

/// The buses with their `minus` from a number from 1 to an index, checked: an input that is
/// there, and that does not feed the bus it is the caller of.
fn minus_buses(
    mut buses: Vec<BusSpec>,
    inputs: &[InputSpec],
) -> Result<Vec<BusSpec>, ProfileError> {
    for (index, bus) in buses.iter_mut().enumerate() {
        let Some(number) = bus.minus else { continue };
        if number == 0 || number > inputs.len() {
            return fail(format!(
                "bus {}: minus = {number} names no input (inputs are 1 to {})",
                bus.name,
                inputs.len()
            ));
        }
        let input = number - 1;
        if inputs[input].buses.contains(&index) {
            return fail(format!(
                "bus {} is the mix-minus of input {number}, which must not feed it",
                bus.name
            ));
        }
        bus.minus = Some(input);
    }
    Ok(buses)
}

/// Sends as the inline tables of a profile: `{ bus = "A1", gain_db = -6, pre = true }, ...`.
fn render_sends(spec: &RouteSpec, sends: &[SendSpec]) -> String {
    sends
        .iter()
        .map(|send| {
            let pre = if send.pre { ", pre = true" } else { "" };
            format!(
                "{{ bus = {}, gain_db = {}{pre} }}",
                quoted(&spec.buses[send.bus].name),
                send.gain_db
            )
        })
        .collect::<Vec<_>>()
        .join(", ")
}

/// The lines of what a scene changes; what it leaves alone has none.
fn render_changes(text: &mut String, gain_db: Option<f32>, pan: Option<f32>, muted: Option<bool>) {
    if let Some(gain_db) = gain_db {
        let _ = writeln!(text, "gain_db = {gain_db}");
    }
    if let Some(pan) = pan {
        let _ = writeln!(text, "pan = {pan}");
    }
    if let Some(muted) = muted {
        let _ = writeln!(text, "mute = {muted}");
    }
}

/// Writes `spec` into `existing`, the text of a profile with the same buses and inputs: only
/// values that differ change, so comments, order, commented-out examples and scenes stay. Any
/// other text, or one that would not read back to `spec`, gives way to [`render`].
#[must_use]
pub fn merge(existing: &str, spec: &RouteSpec) -> String {
    merged(existing, spec)
        .filter(|text| parse(text).as_ref() == Ok(spec))
        .unwrap_or_else(|| render(spec))
}

/// The channel strip of an input into its table.
fn set_strip(table: &mut Table, strip: &StripSettings) {
    let neutral = StripSettings::default();
    set_switch(table, "polarity", strip.polarity);
    set_number_from(table, "hpf_hz", strip.hpf_hz, neutral.hpf_hz);
    set_number_from(table, "lpf_hz", strip.lpf_hz, neutral.lpf_hz);
    set_number_from(table, "delay_ms", strip.delay_ms, neutral.delay_ms);
    set_number_from(table, "width", strip.width, neutral.width);
}

/// The de-esser of an input into its table.
fn set_deess(table: &mut Table, deess: DeessSettings) {
    let neutral = DeessSettings::default();
    set_number_from(table, "deess_db", deess.threshold_db, neutral.threshold_db);
    set_number_from(table, "deess_hz", deess.freq_hz, neutral.freq_hz);
}

/// The sidechain of an input into its table.
fn set_sidechain(table: &mut Table, sidechain: &SidechainSettings) {
    let neutral = SidechainSettings::default();
    if sidechain.key > 0 {
        let number = i64::try_from(sidechain.key).unwrap_or(i64::MAX);
        if table.get("sidechain_by").and_then(Item::as_integer) != Some(number) {
            set(table, "sidechain_by", number.into());
        }
    } else {
        table.remove("sidechain_by");
    }
    set_number_from(table, "sidechain_hpf_hz", sidechain.hpf_hz, neutral.hpf_hz);
    set_number_from(table, "sidechain_lpf_hz", sidechain.lpf_hz, neutral.lpf_hz);
}

/// The ducker of an input into its table. A depth the file does not name reads as the one a
/// first key brings when there is a key, else as none.
fn set_duck(table: &mut Table, duck: &DuckSettings) {
    let neutral = DuckSettings::default();
    let unnamed_depth = if duck.key > 0 {
        let number = i64::try_from(duck.key).unwrap_or(i64::MAX);
        if table.get("duck_by").and_then(Item::as_integer) != Some(number) {
            set(table, "duck_by", number.into());
        }
        pult_core::duck::FIRST_DEPTH_DB
    } else {
        table.remove("duck_by");
        neutral.depth_db
    };
    set_number_from(table, "duck_db", duck.depth_db, unnamed_depth);
    set_number_from(
        table,
        "duck_threshold_db",
        duck.threshold_db,
        neutral.threshold_db,
    );
    set_number_from(table, "duck_attack_ms", duck.attack_ms, neutral.attack_ms);
    set_number_from(table, "duck_hold_ms", duck.hold_ms, neutral.hold_ms);
    set_number_from(
        table,
        "duck_release_ms",
        duck.release_ms,
        neutral.release_ms,
    );
}

/// The settings of `bus` into its table, all but its name, device and equalizer.
fn set_bus(table: &mut Table, bus: &BusSpec) {
    set_text(table, "backup", bus.backup.as_ref());
    set_text(table, "label", bus.label.as_ref());
    set_number(table, "gain_db", bus.gain_db);
    set_switch(table, "mute", bus.muted);
    set_switch(table, "recall_safe", bus.recall_safe);
    // On unless the file says otherwise.
    if table.get("eq_on").and_then(Item::as_bool).unwrap_or(true) != bus.eq_on {
        set(table, "eq_on", bus.eq_on.into());
    }
    if table
        .get("limit_on")
        .and_then(Item::as_bool)
        .unwrap_or(true)
        != bus.limit.on
    {
        set(table, "limit_on", bus.limit.on.into());
    }
    set_number_from(table, "limit_db", bus.limit.ceiling_db, DEFAULT_CEILING_DB);
    set_number_from(
        table,
        "limit_lookahead_ms",
        bus.limit.lookahead_ms,
        DEFAULT_LOOKAHEAD_MS,
    );
    set_switch(table, "monitor", bus.monitor);
    set_number_from(table, "comp", bus.comp, 0.0);
    set_number_from(table, "comp_mix", bus.comp_mix, 100.0);
    set_number_from(
        table,
        "comp_hpf_hz",
        bus.comp_hpf_hz,
        pult_core::buscomp::HPF_HZ.0,
    );
    for (key, value, start) in multiband_keys(&bus.multiband) {
        set_number_from(table, key, value, start);
    }
    set_number_from(table, "dim_db", bus.dim_db, pult_core::view::DEFAULT_DIM_DB);
    set_number_from(table, "delay_ms", bus.delay_ms, 0.0);
    // Stereo unless the file says otherwise.
    if table.get("mix").and_then(Item::as_str).unwrap_or("stereo") != bus.mix.word() {
        set(table, "mix", bus.mix.word().into());
    }
    match bus.minus {
        Some(input) => {
            let number = i64::try_from(input + 1).unwrap_or(i64::MAX);
            if table.get("minus").and_then(Item::as_integer) != Some(number) {
                set(table, "minus", number.into());
            }
        }
        None => {
            table.remove("minus");
        }
    }
}

/// The faders and mutes of the VCAs into their tables. A run neither makes one nor changes who is
/// in it, and [`merge`] compares the outcome in any case. A file without VCAs stays without.
fn set_vcas(file: &mut DocumentMut, spec: &RouteSpec) -> Option<()> {
    if spec.vcas.is_empty() {
        return Some(());
    }
    let vcas = file.get_mut("vca")?.as_array_of_tables_mut()?;
    if vcas.len() != spec.vcas.len() {
        return None;
    }
    for (table, vca) in vcas.iter_mut().zip(&spec.vcas) {
        set_number(table, "gain_db", vca.gain_db);
        set_switch(table, "mute", vca.muted);
        set_switch(table, "recall_safe", vca.recall_safe);
    }
    Some(())
}

/// The merge itself; `None` when `existing` is not a profile of these buses and inputs.
fn merged(existing: &str, spec: &RouteSpec) -> Option<String> {
    let mut file: DocumentMut = existing.parse().ok()?;

    if file.get("latency_ms").is_some() || spec.latency_ms != DEFAULT_LATENCY_MS {
        let same =
            file.get("latency_ms").and_then(Item::as_integer) == Some(i64::from(spec.latency_ms));
        if !same {
            set(
                file.as_table_mut(),
                "latency_ms",
                i64::from(spec.latency_ms).into(),
            );
        }
    }

    set_switch(file.as_table_mut(), "pfl", spec.pfl);
    set_switch(file.as_table_mut(), "events_on", spec.events_on);
    set_text(file.as_table_mut(), "record_dir", spec.record_dir.as_ref());

    let buses = file.get_mut("bus")?.as_array_of_tables_mut()?;
    if buses.len() != spec.buses.len() {
        return None;
    }
    for (table, bus) in buses.iter_mut().zip(&spec.buses) {
        if text_of(table, "name") != Some(&bus.name)
            || text_of(table, "device") != Some(&bus.device)
        {
            return None;
        }
        set_bus(table, bus);
        set_bands(table, &bus.eq)?;
    }

    let inputs = file.get_mut("input")?.as_array_of_tables_mut()?;
    if inputs.len() != spec.inputs.len() {
        return None;
    }
    for (table, input) in inputs.iter_mut().zip(&spec.inputs) {
        let key = match input.kind {
            InputKind::Device => "device",
            InputKind::Process => "process",
        };
        if text_of(table, key) != Some(&input.device) {
            return None;
        }
        let routed: Vec<&str> = input
            .buses
            .iter()
            .map(|&bus| spec.buses[bus].name.as_str())
            .collect();
        let listed: Option<Vec<&str>> = table
            .get("buses")
            .and_then(Item::as_array)
            .map(|list| list.iter().filter_map(Value::as_str).collect());
        if listed.as_ref() != Some(&routed) {
            set(table, "buses", Array::from_iter(routed).into());
        }
        set_text(table, "label", input.label.as_ref());
        match input.latency_ms.map(i64::from) {
            Some(ms) if table.get("latency_ms").and_then(Item::as_integer) != Some(ms) => {
                set(table, "latency_ms", ms.into());
            }
            Some(_) => {}
            None => {
                table.remove("latency_ms");
            }
        }
        set_number(table, "gain_db", input.gain_db);
        set_number(table, "pan", input.pan);
        set_number(table, "gate", input.gate);
        set_number(table, "comp", input.comp);
        set_own(table, input);
        set_switch(table, "mute", input.muted);
        set_switch(table, "recall_safe", input.recall_safe);
        set_switch(table, "automix", input.automix);
        set_number_from(table, "automix_weight_db", input.automix_weight_db, 0.0);
        set_sends(table, spec, &input.sends);
        set_strip(table, &input.strip);
        set_switch(table, "talkback", input.talkback);
        if table.get("eq_on").and_then(Item::as_bool).unwrap_or(true) != input.eq_on {
            set(table, "eq_on", input.eq_on.into());
        }
        set_switch(table, "eq_pre", input.eq_pre);
        set_switch(table, "limit_on", input.limit_on);
        set_number_from(
            table,
            "limit_db",
            input.limit_db,
            pult_core::limiter::LimitSettings::INPUT.ceiling_db,
        );
        set_bands(table, &input.eq)?;
        set_duck(table, &input.duck);
        set_sidechain(table, &input.sidechain);
        set_deess(table, input.deess);
    }
    set_vcas(&mut file, spec)?;
    // The parser reads line ends as \n; a Windows file keeps its own.
    let text = file.to_string();
    Some(if existing.contains("\r\n") {
        text.replace("\r\n", "\n").replace('\n', "\r\n")
    } else {
        text
    })
}

/// Writes the bands of a bus into its table: an entry the file has changes in place, value by
/// value, so its comments stay; a band without an entry gets one when it is not as it starts.
/// `None` when the file's `eq` is no list of tables.
fn set_bands(table: &mut Table, bands: &[Band; EQ_BANDS]) -> Option<()> {
    if table.get("eq").is_none() {
        if bands
            .iter()
            .enumerate()
            .all(|(index, band)| *band == Band::at(index))
        {
            return Some(());
        }
        table.insert("eq", Item::ArrayOfTables(ArrayOfTables::new()));
    }
    let entries = table.get_mut("eq")?.as_array_of_tables_mut()?;
    for (index, band) in bands.iter().enumerate() {
        let number = i64::try_from(index + 1).ok()?;
        let start = Band::at(index);
        let found = entries
            .iter_mut()
            .find(|entry| entry.get("band").and_then(Item::as_integer) == Some(number));
        if let Some(entry) = found {
            // What an entry does not name is as the band starts.
            let kind = text_of(entry, "kind").map_or(start.kind.word(), |word| word);
            if kind != band.kind.word() {
                set(entry, "kind", band.kind.word().into());
            }
            set_number_from(entry, "freq_hz", band.freq_hz, start.freq_hz);
            set_number_from(entry, "gain_db", band.gain_db, start.gain_db);
            set_number_from(entry, "q", band.q, start.q);
            set_number_from(entry, "threshold_db", band.threshold_db, start.threshold_db);
        } else if *band != start {
            let mut entry = Table::new();
            entry.insert("band", Item::Value(number.into()));
            entry.insert("kind", Item::Value(band.kind.word().into()));
            entry.insert("freq_hz", Item::Value(shortest(band.freq_hz)));
            entry.insert("gain_db", Item::Value(shortest(band.gain_db)));
            entry.insert("q", Item::Value(shortest(band.q)));
            if band.is_dynamic() {
                entry.insert("threshold_db", Item::Value(shortest(band.threshold_db)));
            }
            entry.decor_mut().set_prefix("\n");
            entries.push(entry);
        }
    }
    Some(())
}

/// `number` as a TOML value through its text, so -3.7 stays -3.7 and does not grow the digits
/// of an f32, and 500 stays a whole number.
fn shortest(number: f32) -> Value {
    let shown = number.to_string();
    shown.parse::<i64>().map_or_else(
        |_| shown.parse::<f64>().map_or(Value::from(0.0), Value::from),
        Value::from,
    )
}

/// Sets a number that reads as `unnamed` when the table does not name it, unless it reads as
/// `number` already.
fn set_number_from(table: &mut Table, key: &str, number: f32, unnamed: f32) {
    let old = table.get(key).and_then(|item| {
        item.as_float()
            .or_else(|| item.as_integer().map(|whole| whole as f64))
    });
    // Exactly: parse reads the file's number to this very f32 if it did not change.
    #[allow(clippy::cast_possible_truncation, clippy::float_cmp)]
    let same = old.map_or(number == unnamed, |old| old as f32 == number);
    if !same {
        set(table, key, shortest(number));
    }
}

fn text_of<'a>(table: &'a Table, key: &str) -> Option<&'a str> {
    table.get(key).and_then(Item::as_str)
}

/// Sets `key`, keeping the comment behind an old value.
fn set(table: &mut Table, key: &str, value: Value) {
    match table.get_mut(key).and_then(Item::as_value_mut) {
        Some(old) => {
            let decor = old.decor().clone();
            *old = value;
            *old.decor_mut() = decor;
        }
        None => {
            table.insert(key, Item::Value(value));
        }
    }
}

fn set_text(table: &mut Table, key: &str, text: Option<&String>) {
    match text {
        Some(text) if text_of(table, key) != Some(text) => {
            set(table, key, text.as_str().into());
        }
        Some(_) => {}
        None => {
            table.remove(key);
        }
    }
}

/// Sets a number that defaults to 0, unless it reads as `number` already.
fn set_number(table: &mut Table, key: &str, number: f32) {
    let old = table.get(key).and_then(|item| {
        item.as_float()
            .or_else(|| item.as_integer().map(|whole| whole as f64))
    });
    // Exactly: parse reads the file's number to this very f32 if it did not change.
    #[allow(clippy::cast_possible_truncation, clippy::float_cmp)]
    let same = old.map_or(number == 0.0, |old| old as f32 == number);
    if !same {
        // Through the text, so -3.7 stays -3.7 and does not grow the digits of an f32.
        let shown = number.to_string();
        let value = shown.parse::<i64>().map_or_else(
            |_| shown.parse::<f64>().map_or(Value::from(0.0), Value::from),
            Value::from,
        );
        set(table, key, value);
    }
}

/// Sets a switch that defaults to off.
/// The `sends` of an input in its table: written when it changed, removed when there are none.
fn set_sends(table: &mut Table, spec: &RouteSpec, sends: &[SendSpec]) {
    if sends.is_empty() {
        table.remove("sends");
        return;
    }
    let mut array = Array::new();
    for send in sends {
        let mut entry = toml_edit::InlineTable::new();
        entry.insert("bus", spec.buses[send.bus].name.as_str().into());
        entry.insert("gain_db", f64::from(send.gain_db).into());
        if send.pre {
            entry.insert("pre", true.into());
        }
        array.push(entry);
    }
    let same = table
        .get("sends")
        .and_then(Item::as_array)
        .is_some_and(|old| old.to_string().trim() == array.to_string().trim());
    if !same {
        set(table, "sends", array.into());
    }
}

fn set_switch(table: &mut Table, key: &str, on: bool) {
    let same = table
        .get(key)
        .and_then(Item::as_bool)
        .map_or(!on, |old| old == on);
    if !same {
        set(table, key, on.into());
    }
}

/// The line of an optional text in a rendered profile; empty without one.
fn text_line(key: &str, text: Option<&String>) -> String {
    text.map_or_else(String::new, |text| format!("{key} = {}\n", quoted(text)))
}

/// Reads the profile at `path`.
///
/// # Errors
///
/// [`ProfileError`] when the file cannot be read or [`parse`] refuses it; the message
/// names the file.
pub fn load(path: &Path) -> Result<RouteSpec, ProfileError> {
    let text = std::fs::read_to_string(path)
        .map_err(|e| ProfileError(format!("cannot read {}: {e}", path.display())))?;
    parse(&text).map_err(|e| ProfileError(format!("{}: {e}", path.display())))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn error(text: &str) -> String {
        match parse(text) {
            Err(ProfileError(message)) => message,
            Ok(spec) => panic!("expected an error, got {spec:?}"),
        }
    }

    const EVENTS: &str = r#"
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
inputs = [1]

[[scene]]
name = "abend"

[[scene.input]]
input = 1
gain_db = -12
"#;

    #[test]
    fn events_change_to_a_scene_mute_or_set_a_gain_and_survive_a_save() {
        let text = format!(
            "events_on = true\n{EVENTS}\n\
             [[event]]\nwhen = \"device_lost\"\nof = 1\nscene = \"ABEND\"\n\
             [[event]]\nwhen = \"device_back\"\nof = \"A1\"\ntarget = \"bus/A1\"\nmute = false\n\
             [[event]] # a comment\nwhen = \"program_start\"\ntarget = \"input/1\"\ngain_db = -12.5\n\
             ramp_ms = 300\n\
             [[event]]\nwhen = \"program_end\"\nof = 2\ntarget = \"vca/band\"\ngain_db = 0\n"
        );
        let spec = parse(&text).expect("a valid profile");
        assert!(spec.events_on);
        let strip = EventTarget::Strip;
        let event = |when, of, action| EventSpec { when, of, action };
        assert_eq!(
            spec.events,
            [
                event(
                    Trigger::DeviceLost,
                    Some(Target::Input(0)),
                    EventAction::Scene("abend".into())
                ),
                event(
                    Trigger::DeviceBack,
                    Some(Target::Bus(0)),
                    EventAction::Mute(strip(Target::Bus(0)), false)
                ),
                event(
                    Trigger::ProgramStart,
                    None,
                    EventAction::Gain(strip(Target::Input(0)), -12.5, 300)
                ),
                event(
                    Trigger::ProgramEnd,
                    Some(Target::Input(1)),
                    EventAction::Gain(EventTarget::Vca("Band".into()), 0.0, 0)
                ),
            ]
        );
        assert_eq!(parse(&render(&spec)).as_ref(), Ok(&spec));

        // Switched off in the run and saved: the events and their comments stay.
        let mut off = spec;
        off.events_on = false;
        let saved = merge(&text, &off);
        assert!(saved.contains("[[event]] # a comment"), "{saved}");
        assert_eq!(parse(&saved).as_ref(), Ok(&off));
        assert!(
            !parse(EVENTS).expect("no events").events_on,
            "off is the default"
        );
    }

    #[test]
    fn the_events_of_the_example_are_valid() {
        let text = EXAMPLE
            .replace("\r\n", "\n")
            .replace("# events_on = true\n", "events_on = true\n");
        let (rest, events) = text.split_once("# [[event]]\n").expect("events");
        let events = events.replace("\n# ", "\n").replace("\n#\n", "\n");
        let events = events.trim_start_matches("# ");
        let spec = parse(&format!("{rest}[[event]]\n{events}")).expect("valid events");
        assert!(spec.events_on);
        assert_eq!(spec.events.len(), 2);
    }

    #[test]
    fn an_event_can_do_nothing_else() {
        let why = |lines: &str| error(&format!("{EVENTS}\n[[event]]\n{lines}"));
        let lost = |lines: &str| why(&format!("when = \"device_lost\"\n{lines}"));
        for other in [
            "save = true",
            "stop = true",
            "run = \"calc.exe\"",
            "pan = 0.5",
        ] {
            let key = other.split_once(' ').expect("a key").0;
            let why = lost(other);
            assert!(
                why.contains(&format!(
                    "event 1 (device_lost): \"{key}\" is nothing an event can do"
                )) && why.contains("scene")
                    && why.contains("mute or gain_db"),
                "{why}"
            );
        }
        assert!(lost("scene = \"abend\"\nsave = true").contains("\"save\" is nothing"));
        for (lines, said) in [
            ("", "exactly one of scene, mute and gain_db"),
            ("scene = \"abend\"\nmute = true", "exactly one of"),
            (
                "target = \"input/1\"\nmute = true\ngain_db = 0",
                "exactly one of",
            ),
            ("scene = \"laut\"", "there is no scene \"laut\""),
            (
                "scene = \"abend\"\ntarget = \"input/1\"",
                "a scene needs no target",
            ),
            ("mute = true", "needs a target"),
            ("target = \"input/3\"\nmute = true", "inputs are 1 to 2"),
            ("target = \"bus/A2\"\nmute = true", "names bus \"A2\""),
            ("target = \"vca/Drums\"\nmute = true", "Drums"),
            ("target = \"input/1/eq\"\nmute = true", "inputs are 1 to 2"),
            ("target = \"talk\"\nmute = true", "\"talk\" is no target"),
            ("target = \"input/1\"\ngain_db = 99", "99"),
            (
                "target = \"input/1\"\nmute = true\nramp_ms = 5",
                "ramp_ms goes with gain_db",
            ),
            (
                "target = \"input/1\"\ngain_db = 0\nramp_ms = 60001",
                "at most",
            ),
            ("of = 0\nscene = \"abend\"", "inputs are 1 to 2"),
            ("of = -1\nscene = \"abend\"", "inputs are 1 to 2"),
            (
                "of = 2\nscene = \"abend\"",
                "input 2 is a program; use program_start",
            ),
        ] {
            let why = lost(lines);
            assert!(why.contains(said), "{lines}: {why}");
        }
        let program = |of: &str| {
            why(&format!(
                "when = \"program_end\"\nof = {of}\nscene = \"abend\""
            ))
        };
        assert!(program("1").contains("input 1 is a device; use device_lost"));
        assert!(program("\"A1\"").contains("a bus is no program"));
        assert!(why("scene = \"abend\"").contains("event 1 has no when"));
        assert!(
            why("when = \"12:00\"\nscene = \"abend\"").contains("none of device_lost, device_back")
        );
        let devices = EVENTS.replace("process =", "device =");
        let none = error(&format!(
            "{devices}\n[[event]]\nwhen = \"program_end\"\nscene = \"abend\""
        ));
        assert!(none.contains("no input is a program"), "{none}");
    }

    const TWO_BUSES: &str = r#"
        [[bus]]
        name = "A1"
        device = "Focusrite"

        [[bus]]
        name = "A2"
        device = "Headset"
        gain_db = -6
        mute = true

        [[input]]
        device = "CABLE Output"
        buses = ["A1", "A2"]

        [[input]]
        device = "Analogue 1 + 2"
        buses = ["A2"]
        gain_db = -3.5
        pan = -0.25
        mute = true
    "#;

    #[test]
    fn reads_buses_inputs_and_the_matrix() {
        let spec = parse(TWO_BUSES).expect("valid profile");
        assert_eq!(spec.latency_ms, DEFAULT_LATENCY_MS);
        assert_eq!(
            spec.buses,
            [
                BusSpec::new("A1", "Focusrite"),
                BusSpec {
                    gain_db: -6.0,
                    muted: true,
                    ..BusSpec::new("A2", "Headset")
                }
            ]
        );
        assert_eq!(
            spec.inputs,
            [
                InputSpec::new("CABLE Output", 0.0, vec![0, 1]),
                InputSpec {
                    pan: -0.25,
                    muted: true,
                    ..InputSpec::new("Analogue 1 + 2", -3.5, vec![1])
                }
            ]
        );
    }

    #[test]
    fn an_input_is_a_device_or_a_program() {
        let bus = "[[bus]]\nname = \"A1\"\ndevice = \"x\"\n[[input]]\nbuses = [\"A1\"]\n";
        let spec = parse(&format!("{bus}process = \"Spotify\"")).expect("a program input");
        assert_eq!(spec.inputs[0].kind, InputKind::Process);
        assert_eq!(spec.inputs[0].device, "Spotify");
        assert!(error(&format!("{bus}process = \"a\"\ndevice = \"b\"")).contains("not both"));
        assert!(error(bus).contains("input 1: needs a device or a process"));
    }

    #[test]
    fn render_reads_back_to_the_same_route() {
        let mut spec = parse(TWO_BUSES).expect("valid profile");
        spec.inputs[0].kind = InputKind::Process;
        spec.inputs[0].device = "Spo\"ti\\fy".into();
        spec.inputs[1].gain_db = -96.0;
        spec.inputs[1].label = Some("Mu\"sik".into());
        spec.buses[0].gain_db = 24.0;
        spec.buses[1].label = Some("Kopfhörer".into());
        spec.latency_ms = 80;
        let text = render(&spec);
        // A gate or a compressor that is off has no line.
        assert!(!text.contains("gate") && !text.contains("comp"), "{text}");
        assert_eq!(parse(&text).as_ref(), Ok(&spec), "{text}");
        spec.inputs[0].gate = 2.5;
        spec.inputs[1].comp = 10.0;
        assert!(!text.contains("eq"), "a flat equalizer has no line: {text}");
        spec.buses[0].eq_on = false;
        spec.buses[0].eq[3] = Band {
            kind: BandKind::Peak,
            freq_hz: 6300.0,
            gain_db: -2.5,
            q: 1.4,
            threshold_db: 0.0,
        };
        spec.buses[1].eq[0].gain_db = 4.0;
        let text = render(&spec);
        assert!(text.contains("eq_on = false\n"), "{text}");
        assert!(
            text.contains(
                "[[bus.eq]]\nband = 4\nkind = \"bell\"\nfreq_hz = 6300\ngain_db = -2.5\nq = 1.4\n"
            ),
            "{text}"
        );
        assert!(text.contains("gate = 2.5\n") && text.contains("comp = 10\n"));
        assert_eq!(parse(&text), Ok(spec), "{text}");
    }

    #[test]
    fn own_values_of_gate_and_compressor_survive_a_save_exactly() {
        let old = "[[bus]]\nname = \"A1\"\ndevice = \"out\"\n\n# the microphone\n[[input]]\n\
                   device = \"mic\"\nbuses = [\"A1\"]\ngate = 3 # a noisy room\n";
        let plain = parse(old).expect("a profile without them");
        assert_eq!(plain.inputs[0].own, OwnDynamics::default());
        assert_eq!(merge(old, &plain), old, "nothing changed, nothing written");

        let mut spec = plain.clone();
        let own = &mut spec.inputs[0].own;
        own.apply(DynamicsParam::GateThreshold.change(-33.3), 3.0, 0.0);
        // The value a compressor starts with: own all the same, and on.
        own.apply(DynamicsParam::CompRatio.change(3.0), 3.0, 0.0);
        assert_eq!(parse(&render(&spec)).expect("written"), spec);
        let saved = merge(old, &spec);
        assert_eq!(parse(&saved).expect("saved"), spec, "{saved}");
        assert!(saved.contains("# the microphone") && saved.contains("gate = 3 # a noisy room"));
        assert_eq!(merge(&saved, &spec), saved);
        assert_eq!(
            merge(&saved, &plain),
            old,
            "the knob took over: the keys are gone"
        );

        // By hand one key is enough; the others are where the knob has them.
        let by_hand = parse(&format!("{old}gate_hold_ms = 300\n")).expect("one key");
        let gate = by_hand.inputs[0].own.gate.expect("own values");
        assert_eq!(gate.hold_ms, 300.0);
        assert_eq!(
            gate.threshold_db,
            pult_core::GateParams::simple(3.0).threshold_db
        );
        assert_eq!(by_hand.inputs[0].own.comp, None);
        let why = parse(&format!("{old}comp_ratio = 0.5\n")).expect_err("out of range");
        assert!(
            why.to_string().contains("the compressor ratio must be"),
            "{why}"
        );
    }

    #[test]
    fn a_backup_is_optional_and_survives_a_save() {
        let text = "[[bus]]\nname = \"A1\"\ndevice = \"x\"\nbackup = \"y\" # the headset\n\
                    [[input]]\ndevice = \"m\"\nbuses = [\"A1\"]\n";
        let mut spec = parse(text).expect("a backup");
        assert_eq!(spec.buses[0].backup.as_deref(), Some("y"));
        assert_eq!(parse(TWO_BUSES).expect("none").buses[0].backup, None);
        assert_eq!(parse(&render(&spec)).expect("rendered"), spec);
        spec.buses[0].gain_db = -3.0;
        let kept = merged(text, &spec).expect("the same route");
        assert!(kept.contains("backup = \"y\" # the headset"), "{kept}");
        assert_eq!(parse(&kept).expect("merged"), spec);
        assert!(error(&text.replace("\"y\"", "\"X\"")).contains("is the device of bus A1"));
    }

    #[test]
    fn an_input_may_have_its_own_latency_and_a_save_keeps_it() {
        let text = "latency_ms = 60\n[[bus]]\nname = \"A1\"\ndevice = \"x\"\n\
                    [[input]]\ndevice = \"mic\"\nbuses = [\"A1\"]\nlatency_ms = 15 # short\n\
                    [[input]]\ndevice = \"cable\"\nbuses = [\"A1\"]\n";
        let mut spec = parse(text).expect("a latency of its own");
        assert_eq!(spec.latency_ms, 60);
        assert_eq!(spec.inputs[0].latency_ms, Some(15));
        assert_eq!(spec.inputs[1].latency_ms, None);
        assert_eq!(parse(&render(&spec)).expect("rendered"), spec);
        spec.inputs[0].gain_db = -3.0;
        let kept = merged(text, &spec).expect("the same route");
        assert!(kept.contains("latency_ms = 15 # short"), "{kept}");
        assert_eq!(parse(&kept).expect("merged"), spec);
        spec.inputs[0].latency_ms = None;
        spec.inputs[1].latency_ms = Some(80);
        let changed = merged(text, &spec).expect("the same route");
        assert_eq!(parse(&changed).expect("merged"), spec);
        for ms in ["0", "2001"] {
            let why = error(&text.replace("= 15", &format!("= {ms}")));
            assert!(
                why.contains(&format!(
                    "input \"mic\": latency_ms must be 1 to 2000, not {ms}"
                )),
                "{why}"
            );
        }
    }

    #[test]
    fn a_label_is_optional_but_not_empty() {
        let spec = parse(
            "[[bus]]\nname = \"A1\"\ndevice = \"x\"\nlabel = \"Boxen\"\n\
             [[input]]\ndevice = \"m\"\nbuses = [\"A1\"]\nlabel = \"Musik\"",
        )
        .expect("labels");
        assert_eq!(spec.buses[0].label.as_deref(), Some("Boxen"));
        assert_eq!(spec.inputs[0].label.as_deref(), Some("Musik"));
        assert_eq!(parse(TWO_BUSES).expect("no labels").inputs[0].label, None);
        assert!(
            error("[[bus]]\nname = \"A1\"\ndevice = \"x\"\nlabel = \" \"")
                .contains("bus A1: label must not be empty")
        );
        assert!(
            error(
                "[[bus]]\nname = \"A1\"\ndevice = \"x\"\n\
                 [[input]]\ndevice = \"m\"\nbuses = [\"A1\"]\nlabel = \"\""
            )
            .contains("input \"m\": label must not be empty")
        );
    }

    const EXAMPLE: &str = include_str!("../../../examples/pult.toml");

    #[test]
    fn the_folder_of_recordings_is_kept_and_changed_in_place() {
        let text = "# mine\nrecord_dir = 'D:\\Takes'\n\n[[bus]]\nname = \"A1\"\ndevice = \"out\"\n\
                    \n[[input]]\ndevice = \"in\"\nbuses = [\"A1\"]\n";
        let mut spec = parse(text).expect("valid");
        assert_eq!(spec.record_dir.as_deref(), Some("D:\\Takes"));
        assert_eq!(parse(&render(&spec)).as_ref(), Ok(&spec));
        assert_eq!(merge(text, &spec), text);
        for dir in [Some("E:\\Neu"), None, Some("/takes")] {
            spec.record_dir = dir.map(str::to_owned);
            let merged = merge(text, &spec);
            assert_eq!(parse(&merged).as_ref(), Ok(&spec), "{merged}");
            assert_eq!(merged.starts_with("# mine"), dir.is_some(), "{merged}");
        }
    }

    #[test]
    fn merge_changes_only_what_differs_and_keeps_the_rest() {
        let mut spec = parse(EXAMPLE).expect("example");
        assert_eq!(merge(EXAMPLE, &spec), EXAMPLE, "nothing changed");

        spec.inputs[0].gain_db = -3.7;
        spec.inputs[0].pan = 0.5;
        spec.inputs[0].label = Some("Musik".into());
        spec.inputs[0].gate = 3.0;
        spec.inputs[1].comp = 4.5;
        spec.inputs[1].muted = false;
        spec.buses[0].gain_db = -6.0;
        spec.latency_ms = 80;
        let text = merge(EXAMPLE, &spec);
        assert_eq!(parse(&text).as_ref(), Ok(&spec), "{text}");
        assert!(text.contains("gate = 3\n"), "{text}");
        assert!(text.contains("comp = 4.5\n"), "{text}");

        // Every comment line of the example is still there, in its order.
        let comments = |text: &str| -> Vec<String> {
            text.lines()
                .filter(|line| line.starts_with('#'))
                .map(str::to_owned)
                .collect()
        };
        assert_eq!(comments(&text), comments(EXAMPLE));
        assert!(text.contains("# process = \"Spotify\""));
        assert!(text.contains("gain_db = -3.7\n"), "{text}");
        assert!(text.contains("latency_ms = 80\n"), "{text}");
    }

    #[test]
    fn reads_the_bands_of_an_equalizer_and_refuses_what_does_not_fit() {
        let bus = |extra: &str| {
            format!(
                "[[bus]]\nname = \"A1\"\ndevice = \"x\"\n{extra}\n\
                 [[input]]\ndevice = \"m\"\nbuses = [\"A1\"]\n"
            )
        };
        let default = parse(&bus("")).expect("no limiter named");
        assert!(default.buses[0].limit.on);
        assert_eq!(default.buses[0].limit.ceiling_db, DEFAULT_CEILING_DB);
        assert_eq!(default.buses[0].limit.lookahead_ms, DEFAULT_LOOKAHEAD_MS);
        let named = parse(&bus(
            "limit_on = false\nlimit_db = -6\nlimit_lookahead_ms = 2.5\n",
        ))
        .expect("a limiter");
        assert!(!named.buses[0].limit.on);
        assert_eq!(named.buses[0].limit.ceiling_db, -6.0);
        assert_eq!(named.buses[0].limit.lookahead_ms, 2.5);
        // What it wrote, it reads back; what stands as it starts, it does not write.
        assert_eq!(parse(&render(&named)).expect("itself"), named);
        assert!(!render(&default).contains("limit"));
        for wrong in [
            "limit_db = 3\n",
            "limit_db = -21\n",
            "limit_lookahead_ms = 6\n",
        ] {
            assert!(parse(&bus(wrong)).is_err(), "{wrong}");
        }
        let spec = parse(&bus("eq_on = false\n[[bus.eq]]\nband = 2\ngain_db = 3\n\
             [[bus.eq]]\nband = 4\nkind = \"bell\"\nfreq_hz = 9000\nq = 2"))
        .expect("an equalizer");
        assert!(!spec.buses[0].eq_on);
        assert_eq!(spec.buses[0].eq[0], Band::at(0));
        assert_eq!(spec.buses[0].eq[1], Band::at(1).with_gain(3.0));
        assert_eq!(
            spec.buses[0].eq[3],
            Band {
                kind: BandKind::Peak,
                freq_hz: 9000.0,
                gain_db: 0.0,
                q: 2.0,
                threshold_db: 0.0,
            }
        );
        assert!(parse(&bus("")).expect("no equalizer").buses[0].eq_on);

        let band = |extra: &str| error(&bus(&format!("[[bus.eq]]\n{extra}")));
        assert!(band("band = 5").contains("bus A1 names band 5; bands are 1 to 4"));
        assert!(band("band = 0").contains("names band 0"));
        assert!(band("gain_db = 3").contains("missing field `band`"));
        assert!(band("band = 1\n[[bus.eq]]\nband = 1").contains("names band 1 twice"));
        assert!(
            band("band = 1\ngain_db = 30")
                .contains("bus A1, band 1: the gain of a band must be -24 to 24 dB")
        );
        assert!(band("band = 1\nkind = \"notch\"").contains("unknown variant"));
        assert!(band("band = 1\nslope = 2").contains("unknown field"));
    }

    #[test]
    fn merge_writes_the_bands_of_an_equalizer_under_their_bus() {
        let existing = "# two outputs\n\
             [[bus]]\nname = \"A1\"\ndevice = \"x\" # the speakers\n\n\
             [[bus]]\nname = \"A2\"\ndevice = \"y\"\n\n\
             # the cable\n[[input]]\ndevice = \"m\"\nbuses = [\"A1\"]\n";
        let mut spec = parse(existing).expect("profile");
        assert_eq!(merge(existing, &spec), existing, "nothing changed");

        // A band of the first bus: it has to land under that bus, not at the end of the file.
        spec.buses[0].eq[1] = Band::at(1).with_gain(6.0);
        let text = merge(existing, &spec);
        assert_eq!(parse(&text).as_ref(), Ok(&spec), "{text}");
        assert!(text.contains("# two outputs"), "{text}");
        assert!(text.contains("# the speakers"), "{text}");
        assert!(text.contains("# the cable"), "{text}");
        let band = text.find("[[bus.eq]]").expect("a band");
        assert!(
            band < text.find("\"A2\"").expect("the second bus"),
            "{text}"
        );

        // Switched off, another band changed, the first one flat again.
        spec.buses[0].eq_on = false;
        spec.buses[0].eq[1] = Band::at(1);
        spec.buses[0].eq[0].freq_hz = 80.0;
        let text = merge(&text, &spec);
        assert_eq!(parse(&text).as_ref(), Ok(&spec), "{text}");
        assert!(text.contains("eq_on = false"), "{text}");
        assert!(text.contains("freq_hz = 80\n"), "{text}");
        assert!(text.contains("# the speakers"), "{text}");

        // All back: the entries stay, with the values of a flat start.
        spec.buses[0].eq_on = true;
        spec.buses[0].eq = Band::all_flat();
        let text = merge(&text, &spec);
        assert_eq!(parse(&text).as_ref(), Ok(&spec), "{text}");
        assert!(text.contains("eq_on = true"), "{text}");
        assert!(text.contains("# the cable"), "{text}");

        // The limiter goes in only once it differs, and stays where the file named it.
        assert!(!text.contains("limit"), "{text}");
        spec.buses[1].limit.on = false;
        spec.buses[1].limit.ceiling_db = -6.0;
        spec.buses[1].limit.lookahead_ms = 2.5;
        let text = merge(&text, &spec);
        assert_eq!(parse(&text).as_ref(), Ok(&spec), "{text}");
        assert!(text.contains("limit_on = false"), "{text}");
        assert!(text.contains("limit_db = -6"), "{text}");
        assert!(text.contains("# the cable"), "{text}");
        spec.buses[1].limit.on = true;
        spec.buses[1].limit.ceiling_db = DEFAULT_CEILING_DB;
        spec.buses[1].limit.lookahead_ms = DEFAULT_LOOKAHEAD_MS;
        let text = merge(&text, &spec);
        assert_eq!(parse(&text).as_ref(), Ok(&spec), "{text}");
    }

    #[test]
    fn merge_changes_a_band_in_place_and_keeps_the_comments_of_all() {
        let existing = "[[bus]]\nname = \"A1\"\ndevice = \"x\"\n\n\
             # warm the bass\n[[bus.eq]]\nband = 1\ngain_db = 3 # just a bit\n\n\
             # presence\n[[bus.eq]]\nband = 3\ngain_db = 2\nq = 1.4\n\n\
             [[input]]\ndevice = \"m\"\nbuses = [\"A1\"]\n";
        let mut spec = parse(existing).expect("profile");
        assert_eq!(merge(existing, &spec), existing, "nothing changed");

        spec.buses[0].eq[2].gain_db = 4.0;
        spec.buses[0].eq[2].kind = BandKind::HighShelf;
        spec.buses[0].eq[3].freq_hz = 9000.0;
        let text = merge(existing, &spec);
        assert_eq!(parse(&text).as_ref(), Ok(&spec), "{text}");
        for kept in [
            "# warm the bass\n[[bus.eq]]\nband = 1\ngain_db = 3 # just a bit\n",
            "# presence\n[[bus.eq]]\nband = 3\ngain_db = 4\nq = 1.4\nkind = \"high\"\n",
            "band = 4\nkind = \"high\"\nfreq_hz = 9000\n",
        ] {
            assert!(text.contains(kept), "{kept:?} in\n{text}");
        }
    }

    #[test]
    fn merge_keeps_the_comments_of_a_file_with_a_value_out_of_range() {
        // Changed by hand while the route ran: no profile any more, until the merge sets it.
        let existing = "[[bus]]\nname = \"A1\"\ndevice = \"x\" # the speakers\n\
             [[input]]\ndevice = \"m\"\nbuses = [\"A1\"]\npan = 2\n";
        assert!(parse(existing).is_err());
        let spec = parse(&existing.replace("pan = 2", "pan = 0.5")).expect("profile");
        let text = merge(existing, &spec);
        assert_eq!(parse(&text).as_ref(), Ok(&spec), "{text}");
        assert!(text.contains("# the speakers"), "{text}");
    }

    #[test]
    fn merge_keeps_the_comment_behind_a_value_and_changes_routes() {
        let existing = "[[bus]]\nname = \"A1\"\ndevice = \"x\"\n\
             [[bus]]\nname = \"A2\"\ndevice = \"y\"\n\
             [[input]]\ndevice = \"m\"\nbuses = [\"A1\"] # the matrix\n\
             gain_db = 0 # loud enough\n";
        let mut spec = parse(existing).expect("profile");
        spec.inputs[0].gain_db = -6.0;
        spec.inputs[0].buses = vec![0, 1];
        let text = merge(existing, &spec);
        assert!(text.contains("gain_db = -6 # loud enough"), "{text}");
        assert!(
            text.contains("buses = [\"A1\", \"A2\"] # the matrix"),
            "{text}"
        );
        assert_eq!(parse(&text), Ok(spec));
    }

    #[test]
    fn merge_keeps_the_line_ends_of_a_windows_file() {
        let existing = EXAMPLE.replace("\r\n", "\n").replace('\n', "\r\n");
        let mut spec = parse(&existing).expect("example");
        assert_eq!(merge(&existing, &spec), existing, "nothing changed");
        spec.inputs[0].gain_db = -6.0;
        let text = merge(&existing, &spec);
        assert_eq!(parse(&text), Ok(spec));
        assert_eq!(text.matches('\n').count(), text.matches("\r\n").count());
    }

    const SENDS: &str = r#"
        [[bus]]
        name = "A1"
        device = "Speakers"

        [[bus]]
        name = "B1"
        device = "Headset"

        [[input]]
        device = "Mic"
        buses = ["A1", "B1"]
        # the headphones keep their level when the stream fader moves
        sends = [{ bus = "B1", gain_db = -6, pre = true }]
        automix = true

        [[scene]]
        name = "Leise"
        [[scene.input]]
        input = 1
        sends = [{ bus = "A1", gain_db = -12 }]
    "#;

    #[test]
    fn sends_are_read_rendered_and_merged() {
        let spec = parse(SENDS).expect("valid profile");
        let mic = &spec.inputs[0];
        assert_eq!(
            mic.sends,
            [SendSpec {
                bus: 1,
                gain_db: -6.0,
                pre: true
            }]
        );
        assert!(mic.automix);
        assert_eq!(
            spec.scenes[0].inputs[0].sends,
            [SendSpec {
                bus: 0,
                gain_db: -12.0,
                pre: false
            }]
        );
        // A rendered profile reads back to the same route, sends and automix included.
        assert_eq!(parse(&render(&spec)).as_ref(), Ok(&spec));
        // A change merged into the file keeps its comment.
        let mut changed = spec.clone();
        changed.inputs[0].set_send(SendSpec {
            bus: 0,
            gain_db: -3.0,
            pre: false,
        });
        let merged = merge(SENDS, &changed);
        assert!(merged.contains("# the headphones keep"), "{merged}");
        assert_eq!(parse(&merged).as_ref(), Ok(&changed));
        // Back to the defaults: the input has no sends any more (the scene keeps its own).
        let mut plain = changed.clone();
        plain.inputs[0].sends.clear();
        let merged = merge(SENDS, &plain);
        assert_eq!(parse(&merged).as_ref(), Ok(&plain));
        assert!(!merged.contains("gain_db = -6, pre = true"), "{merged}");
    }

    #[test]
    fn a_send_to_a_bus_that_is_not_there_or_twice_is_refused() {
        let missing = SENDS.replace("bus = \"B1\", gain_db = -6", "bus = \"C9\", gain_db = -6");
        assert!(parse(&missing).unwrap_err().0.contains("C9"));
        let twice = SENDS.replace(
            "sends = [{ bus = \"B1\", gain_db = -6, pre = true }]",
            "sends = [{ bus = \"B1\" }, { bus = \"B1\", gain_db = -1 }]",
        );
        assert!(parse(&twice).unwrap_err().0.contains("two sends"));
    }

    const SCENES: &str = r#"
        [[bus]]
        name = "A1"
        device = "Focusrite"

        [[bus]]
        name = "A2"
        device = "Headset"

        [[input]]
        device = "CABLE Output"
        buses = ["A1"]

        [[input]]
        device = "Analogue 1 + 2"
        buses = ["A1"]

        # For the evening.
        [[scene]]
        name = "Abend"     # the quiet one
        blend_ms = 500

        [[scene.input]]
        input = 2
        gain_db = -12.5    # just the voice
        pan = -0.5
        mute = false
        buses = ["A2", "A1"]

        [[scene.bus]]
        bus = "A2"
        gain_db = -6
        mute = true

        [[scene]]
        name = "Laut"

        [[scene.bus]]
        bus = "A1"
        gain_db = 3
    "#;

    /// `SCENES` with `from` replaced, which has to be there.
    fn scenes_with(from: &str, to: &str) -> String {
        assert!(SCENES.contains(from), "{from}");
        SCENES.replacen(from, to, 1)
    }

    #[test]
    fn reads_scenes_with_only_what_differs() {
        let spec = parse(SCENES).expect("valid profile");
        assert_eq!(
            spec.scenes,
            [
                SceneSpec {
                    vcas: Vec::new(),
                    name: "Abend".into(),
                    blend_ms: 500,
                    inputs: vec![SceneInput {
                        input: 1,
                        gain_db: Some(-12.5),
                        pan: Some(-0.5),
                        muted: Some(false),
                        buses: Some(vec![0, 1]),
                        gate: None,
                        comp: None,
                        own: OwnDynamics::default(),
                        automix: None,
                        sends: Vec::new(),
                    }],
                    buses: vec![SceneBus {
                        bus: 1,
                        gain_db: Some(-6.0),
                        muted: Some(true),
                        eq_on: None,
                        mix: None,
                        eq: Vec::new(),
                    }],
                },
                SceneSpec {
                    vcas: Vec::new(),
                    name: "Laut".into(),
                    blend_ms: 0,
                    inputs: Vec::new(),
                    buses: vec![SceneBus {
                        bus: 0,
                        gain_db: Some(3.0),
                        muted: None,
                        eq_on: None,
                        mix: None,
                        eq: Vec::new(),
                    }],
                },
            ]
        );
    }

    #[test]
    fn a_scene_brings_own_values_of_gate_and_compressor() {
        let with = |keys: &str| scenes_with("input = 2", &format!("input = 2\n{keys}"));
        let spec = parse(&with("gate = 3\ngate_hold_ms = 300\ncomp_ratio = 4\n")).expect("valid");
        let change = &spec.scenes[0].inputs[0];
        let (gate, comp) = (change.own.gate, change.own.comp);
        assert_eq!(
            gate,
            Some(pult_core::GateParams {
                hold_ms: 300.0,
                ..pult_core::GateParams::simple(3.0)
            }),
            "the others from the knob of the scene"
        );
        assert_eq!(
            comp,
            Some(pult_core::CompressorParams {
                ratio: 4.0,
                ..pult_core::CompressorParams::default()
            }),
            "it names no knob"
        );
        assert_eq!(parse(&render(&spec)).expect("written"), spec);
        let why = parse(&with("comp_ratio = 0.5\n")).expect_err("out of range");
        assert!(why.to_string().contains("input 2"), "{why}");
    }

    #[test]
    fn refuses_scenes_that_do_not_fit_the_route() {
        for (from, to, why) in [
            ("input = 2", "input = 3", "names input 3; inputs are 1 to 2"),
            ("input = 2", "input = 0", "names input 0"),
            ("input = 2", "input = -1", "input"),
            (
                "buses = [\"A2\", \"A1\"]",
                "buses = [\"B9\"]",
                "bus \"B9\", which is not defined (buses: A1, A2)",
            ),
            (
                "buses = [\"A2\", \"A1\"]",
                "buses = []",
                "would feed no bus",
            ),
            (
                "buses = [\"A2\", \"A1\"]",
                "buses = [\"A1\", \"A1\"]",
                "names bus A1 twice",
            ),
            (
                "bus = \"A2\"",
                "bus = \"B9\"",
                "bus \"B9\", which is not defined",
            ),
            (
                "gain_db = -12.5",
                "gain_db = 30",
                "input 2: gain_db must be",
            ),
            ("gain_db = -6", "gain_db = -200", "bus A2: gain_db must be"),
            ("gain_db = -12.5", "gain_db = nan", "gain_db must be"),
            ("pan = -0.5", "pan = 2", "pan must be -1 to 1"),
            (
                "blend_ms = 500",
                "blend_ms = 60001",
                "blend_ms must be at most 60000",
            ),
            ("blend_ms = 500", "blend_ms = -1", "blend_ms"),
            ("blend_ms = 500", "blend = 500", "unknown field"),
            ("mute = false", "muted = false", "unknown field"),
            (
                "name = \"Laut\"",
                "name = \"abend\"",
                "scene \"abend\" is defined twice",
            ),
            ("name = \"Laut\"", "name = \"\"", "must not be empty"),
            (
                "name = \"Laut\"",
                "name = \" Laut\"",
                "start or end with a space",
            ),
            ("name = \"Laut\"", "", "missing field"),
        ] {
            let message = error(&scenes_with(from, to));
            assert!(message.contains(why), "{from} -> {to}: {message}");
        }
        let nothing = "[[bus]]\nname = \"A1\"\ndevice = \"x\"\n\
                       [[input]]\ndevice = \"m\"\nbuses = [\"A1\"]\n\
                       [[scene]]\nname = \"leer\"\n";
        assert!(error(nothing).contains("scene \"leer\" changes nothing"));
        assert!(
            error(&format!("{nothing}[[scene.input]]\ninput = 1\n"))
                .contains("input 1 changes nothing")
        );
        assert!(
            error(&format!("{nothing}[[scene.bus]]\nbus = \"A1\"\n"))
                .contains("bus A1 changes nothing")
        );
        assert!(
            error(&format!(
                "{nothing}[[scene.input]]\ninput = 1\nmute = true\n\
                 [[scene.input]]\ninput = 1\nmute = false\n"
            ))
            .contains("names input 1 twice")
        );
        assert!(
            error(&format!(
                "{nothing}[[scene.bus]]\nbus = \"A1\"\nmute = true\n\
                 [[scene.bus]]\nbus = \"A1\"\nmute = false\n"
            ))
            .contains("names bus A1 twice")
        );
    }

    /// A route with one scene of `scene`, which starts inside its `[[scene]]`.
    fn with_scene(scene: &str) -> String {
        format!(
            "[[bus]]\nname = \"A1\"\ndevice = \"x\"\n\
             [[input]]\ndevice = \"m\"\nbuses = [\"A1\"]\n\
             [[scene]]\nname = \"s\"\n{scene}"
        )
    }

    #[test]
    fn a_scene_reads_and_writes_gate_compressor_and_equalizer() {
        let spec = parse(&with_scene(
            "[[scene.input]]\ninput = 1\ngate = 3\ncomp = 0\n\
             [[scene.bus]]\nbus = \"A1\"\neq_on = false\n\
             [[scene.bus.eq]]\nband = 2\ngain_db = 6\nkind = \"high\"\n\
             [[scene.bus.eq]]\nband = 4\nq = 1.4\nfreq_hz = 9000\n",
        ))
        .expect("a scene");
        let scene = &spec.scenes[0];
        assert_eq!(
            (scene.inputs[0].gate, scene.inputs[0].comp),
            (Some(3.0), Some(0.0))
        );
        assert_eq!(scene.buses[0].eq_on, Some(false));
        assert_eq!(
            scene.buses[0].eq,
            [
                (1, BandChange::Kind(BandKind::HighShelf)),
                (1, BandChange::Gain(6.0)),
                (3, BandChange::Freq(9000.0)),
                (3, BandChange::Q(1.4)),
            ]
        );
        let text = render(&spec);
        assert_eq!(parse(&text), Ok(spec), "{text}");
    }

    #[test]
    fn a_scene_refuses_what_does_not_fit_gate_compressor_and_equalizer() {
        let refused = |scene: &str| error(&with_scene(scene));
        assert!(
            refused("[[scene.input]]\ninput = 1\ngate = 11").contains("gate must be 0 (off) to 10")
        );
        assert!(
            refused("[[scene.input]]\ninput = 1\ncomp = -1").contains("comp must be 0 (off) to 10")
        );
        let bus = "[[scene.bus]]\nbus = \"A1\"\n[[scene.bus.eq]]\n";
        assert!(refused(&format!("{bus}band = 5\ngain_db = 1")).contains("bands are 1 to 4"));
        assert!(refused(&format!("{bus}band = 1")).contains("band 1 changes nothing"));
        assert!(refused(&format!("{bus}band = 1\ngain_db = 30")).contains("-24 to 24 dB"));
        assert!(
            refused(&format!(
                "{bus}band = 1\nq = 1\n[[scene.bus.eq]]\nband = 1\nq = 2"
            ))
            .contains("names band 1 twice")
        );
        assert!(refused("[[scene.bus]]\nbus = \"A1\"").contains("changes nothing"));
    }

    #[test]
    fn render_reads_scenes_back() {
        let mut spec = parse(SCENES).expect("valid profile");
        spec.scenes[1].name = "La\"ut".into();
        let text = render(&spec);
        assert_eq!(parse(&text), Ok(spec), "{text}");
        assert!(!text.contains("blend_ms = 0"), "{text}");
    }

    #[test]
    fn merge_leaves_scenes_and_their_comments_alone() {
        let mut spec = parse(SCENES).expect("valid profile");
        assert_eq!(merge(SCENES, &spec), SCENES, "nothing changed");
        spec.inputs[1].gain_db = -3.0;
        spec.buses[1].muted = true;
        let text = merge(SCENES, &spec);
        assert_eq!(parse(&text).as_ref(), Ok(&spec), "{text}");
        let at = |text: &str| text.find("# For the evening.").expect("the scenes");
        assert_eq!(text[at(&text)..], SCENES[at(SCENES)..], "{text}");
    }

    #[test]
    fn merge_writes_anew_what_is_no_profile_of_this_route() {
        let spec = parse(TWO_BUSES).expect("profile");
        let fresh = render(&spec);
        assert_eq!(merge("not = [toml", &spec), fresh);
        assert_eq!(merge("# just a comment\n", &spec), fresh);
        // Another device, another bus count, another input.
        assert_eq!(merge(&TWO_BUSES.replace("Headset", "Boxen"), &spec), fresh);
        assert_eq!(merge(EXAMPLE, &spec), fresh);
        assert_eq!(merge(&TWO_BUSES.replace("CABLE", "VAIO"), &spec), fresh);
    }

    const VCAS: &str = r#"# The desk of the band.
[[bus]]
name = "A1"
device = "Speakers"

[[bus]]
name = "B1"
device = "Headset"

[[input]]
device = "Drums"
buses = ["A1"]

[[input]]
device = "Bass"
buses = ["A1", "B1"]

[[vca]]
name = "Rhythm section" # both of them
inputs = [1, 2]
gain_db = -3 # as on the record

[[vca]]
name = "Out"
buses = ["B1"]
mute = true
"#;

    #[test]
    fn vcas_are_read_rendered_and_merged() {
        let mut spec = parse(VCAS).expect("valid");
        assert_eq!(spec.vcas[0].name, "Rhythm section");
        assert_eq!(spec.vcas[0].inputs, [0, 1]);
        assert_eq!(spec.vcas[1].buses, [1]);
        assert!(spec.vcas[1].muted && !spec.vcas[0].muted);
        assert_eq!(parse(&render(&spec)).as_ref(), Ok(&spec));
        assert_eq!(merge(VCAS, &spec), VCAS);

        spec.vcas[0].gain_db = -4.5;
        spec.vcas[0].muted = true;
        spec.vcas[1].muted = false;
        let merged = merge(VCAS, &spec);
        assert_eq!(parse(&merged).as_ref(), Ok(&spec));
        assert_eq!(parse(&render(&spec)).as_ref(), Ok(&spec));
        let wanted = VCAS
            .replace(
                "gain_db = -3 # as on the record\n",
                "gain_db = -4.5 # as on the record\nmute = true\n",
            )
            .replace("[\"B1\"]\nmute = true\n", "[\"B1\"]\nmute = false\n");
        assert_eq!(merged, wanted);
    }

    #[test]
    fn recall_safe_is_read_rendered_and_merged() {
        let mut spec = parse(VCAS).expect("valid");
        assert!(!render(&spec).contains("recall_safe"));
        spec.inputs[1].recall_safe = true;
        spec.buses[0].recall_safe = true;
        spec.vcas[1].recall_safe = true;
        assert_eq!(parse(&render(&spec)).as_ref(), Ok(&spec));
        let merged = merge(VCAS, &spec);
        assert_eq!(parse(&merged).as_ref(), Ok(&spec));
        assert_eq!(merged.matches("recall_safe = true").count(), 3);
        assert!(merged.contains("# as on the record"), "{merged}");
        // Switched off again it says so in place.
        spec.inputs[1].recall_safe = false;
        let merged = merge(&merged, &spec);
        assert_eq!(parse(&merged).as_ref(), Ok(&spec));
        assert_eq!(merged.matches("recall_safe = false").count(), 1);
    }

    #[test]
    fn a_scene_names_vcas_and_refuses_what_does_not_fit() {
        let with = |vca: &str| format!("{VCAS}\n[[scene]]\nname = \"s\"\n\n[[scene.vca]]\n{vca}\n");
        let text = with("vca = \"rhythm section\"\ngain_db = -6\nmute = true # quiet");
        let mut spec = parse(&text).expect("valid");
        let wanted = SceneVca {
            vca: 0,
            gain_db: Some(-6.0),
            muted: Some(true),
        };
        assert_eq!(spec.scenes[0].vcas, [wanted]);
        assert_eq!(parse(&render(&spec)).as_ref(), Ok(&spec));
        spec.vcas[0].gain_db = 1.0;
        assert!(merge(&text, &spec).contains("mute = true # quiet"));
        for (vca, part) in [
            ("vca = \"Keys\"\ngain_db = 0", "VCAs: Rhythm section, Out"),
            ("vca = \"Out\"", "changes nothing"),
            ("vca = \"Out\"\ngain_db = 25", "scene \"s\", vca Out"),
            ("vca = \"Out\"\nsafe = true", "unknown field"),
            (
                "vca = \"Out\"\nmute = true\n[[scene.vca]]\nvca = \"out\"\nmute = false",
                "names vca Out twice",
            ),
        ] {
            let why = error(&with(vca));
            assert!(why.contains(part), "{why}");
        }
    }

    #[test]
    fn a_profile_without_vcas_is_saved_as_it_was() {
        let old = &VCAS[..VCAS.find("[[vca]]").expect("a vca")];
        let spec = parse(old).expect("valid");
        assert_eq!(merge(old, &spec), old);
        assert!(!render(&spec).contains("vca"));
        let windows = old.replace('\n', "\r\n");
        assert_eq!(merge(&windows, &spec), windows);
    }

    #[test]
    fn a_vca_that_does_not_fit_is_refused_with_its_line() {
        let refused = |from: &str, to: &str| {
            assert!(VCAS.contains(from), "{from}");
            error(&VCAS.replacen(from, to, 1))
        };
        // The name of the first VCA is in line 19, its inputs in line 20; the second in line 24.
        let why = refused("inputs = [1, 2]", "inputs = [1, 3]");
        assert_eq!(
            why,
            "line 20: vca \"Rhythm section\": there is no input 3; inputs are 1 to 2"
        );
        assert!(refused("inputs = [1, 2]", "inputs = [0]").starts_with("line 20: "));
        let several = refused("inputs = [1, 2]", "inputs = [\n  1,\n  9,\n]");
        assert!(several.starts_with("line 22: "), "{several}");
        let why = refused("buses = [\"B1\"]\nmute", "buses = [\"B7\"]\nmute");
        assert_eq!(
            why,
            "line 25: vca \"Out\": there is no bus \"B7\"; buses: A1, B1"
        );
        let why = refused("\"Out\"", "\"rhythm  SECTION\"");
        assert!(
            why.starts_with("line 24: ") && why.contains("twice"),
            "{why}"
        );
        for (from, to, part) in [
            ("[1, 2]", "[1, 1]", "input 1 twice"),
            ("inputs = [1, 2]\n", "", "has no members"),
            ("\"Rhythm section\"", "\" \"", "needs a name"),
            ("\"Rhythm section\"", "\"a\\nb\"", "one line"),
            ("gain_db = -3", "gain_db = 30", "gain_db must be"),
            ("gain_db = -3", "gain_db = nan", "gain_db must be"),
        ] {
            let why = refused(from, to);
            assert!(why.starts_with("line 19: "), "{why}");
            assert!(why.contains(part), "{why}");
        }
        assert!(refused("inputs = [1, 2]", "input = [1, 2]").contains("unknown field"));
    }

    #[test]
    fn the_example_profile_is_valid() {
        let spec = parse(include_str!("../../../examples/pult.toml")).expect("example");
        assert!(!spec.inputs.is_empty() && !spec.buses.is_empty());
    }

    #[test]
    fn refuses_typos_and_values_out_of_range() {
        assert!(error("latency = 40").contains("unknown field"));
        assert!(error("[[bus]]\nname = \"A1\"\ndevice = \"x\"\nmuted = true").contains("muted"));
        assert!(error("latency_ms = 0").contains("latency_ms must be 1 to 2000"));
        assert!(error("[[bus]]\nname = \"A1\"\ndevice = \"x\"\ngain_db = 30").contains("bus A1"));
        let input = |extra: &str| {
            format!(
                "[[bus]]\nname = \"A1\"\ndevice = \"x\"\n[[input]]\ndevice = \"m\"\nbuses = [\"A1\"]\n{extra}"
            )
        };
        assert!(error(&input("pan = 2")).contains("pan must be -1 to 1"));
        assert!(error(&input("gate = 11")).contains("input \"m\": gate must be 0 (off) to 10"));
        assert!(error(&input("comp = -1")).contains("input \"m\": comp must be 0 (off) to 10"));
        assert!(error(&input("compressor = 3")).contains("unknown field"));
        let spec = parse(&input("gate = 2\ncomp = 7.5")).expect("a gate and a compressor");
        assert_eq!((spec.inputs[0].gate, spec.inputs[0].comp), (2.0, 7.5));
        assert!(error(&input("gain_db = -100")).contains("input \"m\""));
        assert!(error("[[bus]]\nname = 1").contains("line 2"));
    }

    #[test]
    fn refuses_bad_bus_names_and_routes() {
        assert!(error("[[bus]]\nname = \"A 1\"\ndevice = \"x\"").contains("letters, digits"));
        assert!(error("[[bus]]\nname = \"Lautsprecher\"\ndevice = \"x\"").contains("1 to 8"));
        assert!(
            error("[[bus]]\nname = \"A1\"\ndevice = \"x\"\n[[bus]]\nname = \"A1\"\ndevice = \"y\"")
                .contains("defined twice")
        );
        let feeds = |buses: &str| {
            format!(
                "[[bus]]\nname = \"A1\"\ndevice = \"x\"\n[[input]]\ndevice = \"m\"\nbuses = {buses}"
            )
        };
        assert!(error(&feeds("[\"B1\"]")).contains("\"B1\", which is not defined (buses: A1)"));
        assert!(error(&feeds("[]")).contains("feeds no bus"));
        assert!(error(&feeds("[\"A1\", \"A1\"]")).contains("twice"));
        assert!(error("[[bus]]\nname = \"A1\"\ndevice = \"x\"").contains("at least one input"));
    }

    #[test]
    fn load_names_the_file() {
        let path = Path::new("no/such/pult.toml");
        assert!(load(path).unwrap_err().0.contains("cannot read no"));
    }
}
