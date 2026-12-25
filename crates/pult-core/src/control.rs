//! Commands that change a running route: the words typed during `pult run`, and later the
//! vocabulary of the control interface.
//!
//! ```text
//! gain <target> <dB>     gain of an input or bus, for example `gain A1 -6`
//! mute <target>          unmute <target>
//! solo <input>           unsolo <input>
//! pan <input> <-1..1>    pan (mono) or balance (stereo) of an input
//! gate <input> <0..10>   keep an input quiet below a level; 0 or off switches it off
//! gate <input> threshold|range|attack|hold|release <value>
//!                        one value beside the knob, whose next turn replaces it
//! comp <input> <0..10>   even out an input's level and make it louder; 0 or off switches it off
//! polarity <input> on|off turn the polarity of an input over (phase is the same)
//! hpf <input> <Hz>|off   its high-pass, 20 to 1000; lpf <input> <Hz>|off its low-pass, 1000 to
//!                        20000
//! delay <input> <ms>     hold an input back, 0 to 250, to line it up with another
//! width <input> <%>|mono the width of a stereo input, 0 (mono) to 200
//! duck <input> by <key>  turn an input down while another one sounds (duck music by mic);
//!                        duck <input> off undoes it
//! duck <input> depth <dB>
//!                        how far, 0 to 60; also threshold <dB>, attack <ms>, hold <ms>,
//!                        release <ms>
//! sidechain <input> by <key>
//!                        gate and compressor of an input listen to another one; sidechain
//!                        <input> off lets them listen to the input itself again
//! sidechain <input> hpf|lpf <Hz>|off
//!                        filters before its detectors only, 20 to 10000 and 100 to 20000
//! deess <input> <dB>|off
//!                        the de-esser of an input: the band of its sibilants goes down above
//!                        this level, -60 to 0 (0 is off); deess <input> freq <Hz> moves the
//!                        corner, 2000 to 12000
//! mb <bus> low|mid|high <0..10>
//!                        the multiband compressor of a bus, one knob per band; mb <bus> split
//!                        low|high <Hz> moves the corners between them
//! dim <bus> on|off       turn a bus down by its dim level; dim <bus> <dB> sets that level
//! talkback <input> on|off
//!                        make an input a talkback microphone: silent until `talk on`, which
//!                        also dims the monitor buses; talk off ends it
//! pfl on|off             solo on a monitor bus listens before the fader (PFL) or after it
//! rate rebuild|ask|refuse
//!                        what to do with a device that comes back at another sample rate;
//!                        rate accept|decline <target> answers when it asks
//! eq <target> on|off     switch the equalizer of a bus or of an input
//! eq <target> <band> <setting> <value>
//!                        one setting of one of its bands: gain <dB>, freq <Hz>, q <width>,
//!                        kind low|bell|high (eq A1 2 gain 6, eq 2 3 gain -4); threshold
//!                        <dB>|off makes it dynamic: its gain comes in above that level
//! eq <input> pre|post    the equalizer of an input before its gate and compressor, or behind
//! limit <target> on|off  switch the limiter of a bus or of an input
//! limit <target> <dB>    its ceiling, -20 to 0 (limit A1 -3, limit 2 -6)
//! limit <bus> look <ms>  its lookahead, 0 to 5: how gently it turns down, and how much later the
//!                        sound leaves the bus
//! route <input> <bus>    send an input to a bus too; unroute <input> <bus> takes it off
//! vca <name> <dB>        the fader of a VCA group: its members play that much louder or quieter
//! vca <name> mute|unmute silences the members of a VCA group, or lets them back
//! safe <target> on|off   recall safe: scenes leave the input or bus alone; vca <name> safe on|off
//! scene <name>           change to a scene of the profile; scenes lists them
//! learn <target>         the next movement on the MIDI controller binds it; unlearn takes it off
//! show                   current gains, mutes and pans
//! save <file>            the current state as a profile
//! help                   the commands
//! quit                   stop (an empty line too)
//! ```
//!
//! A target is an input by its number (`1`) or a unique part of its name or label (`cable`), or
//! a bus by its name (`A1`) or a unique part of its label (`boxen`). What fits more than one is
//! refused. Keywords ignore case. Ranges are checked where the command is
//! applied, since they belong to the route. A gain or pan can take its time:
//! `gain A1 -6 over 500` gets there in 500 ms.

use std::fmt;

use crate::busmix::MixMode;
use crate::deess::DeessChange;
use crate::duck::DuckChange;
use crate::eq::{BandChange, BandKind, EQ_BANDS};
use crate::limiter::LimitChange;
use crate::multiband::{BAND_WORDS, MultibandChange};
use crate::newrate::OnNewRate;
use crate::own_values::{DynamicsChange, DynamicsParam};
use crate::select::{SelectError, select};
use crate::sidechain::SidechainChange;
use crate::strip::{HPF_RANGE_HZ, LPF_RANGE_HZ, StripChange};
use crate::vca::VcaChange;
use crate::view::Rec;

/// An input or a bus of the running route.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Target {
    /// An input, by index.
    Input(usize),
    /// A bus, by index.
    Bus(usize),
}

/// One command.
#[derive(Debug, Clone, PartialEq)]
pub enum Command {
    /// Sets the gain in dB, reached in so many milliseconds (0: at once, free of clicks).
    Gain(Target, f32, u32),
    /// Mutes (true) or unmutes (false).
    Mute(Target, bool),
    /// Solos (true) or unsolos (false) an input.
    Solo(usize, bool),
    /// Sets the pan of an input, -1 (left) to 1 (right), reached in so many milliseconds.
    Pan(usize, f32, u32),
    /// Sets the gate of an input by its one knob, 0 (off) to 10.
    Gate(usize, f32),
    /// Sets the compressor of an input by its one knob, 0 (off) to 10.
    Comp(usize, f32),
    /// Sets one value of the gate or the compressor of an input beside the knob.
    Dynamics(usize, DynamicsChange),
    /// Switches the equalizer of a bus on or off.
    Eq(usize, bool),
    /// Changes one setting of one band (second index, from 0) of the equalizer of a bus.
    EqBand(usize, usize, BandChange),
    /// Changes one setting of the limiter of a bus.
    Limit(usize, LimitChange),
    /// Makes a bus a monitor bus (the one solo acts on) or takes that away.
    Monitor(usize, bool),
    /// Dims a bus or lets it back.
    Dim(usize, bool),
    /// Sets how far dim turns a bus down, in dB.
    DimLevel(usize, f32),
    /// Makes an input a talkback microphone or a plain input again.
    Talkback(usize, bool),
    /// Opens the talkback microphones and dims the monitor buses, or ends that.
    Talk(bool),
    /// Lets solo on a monitor bus listen before the fader (PFL) or after it (AFL).
    Pfl(bool),
    /// Says what to do with a device that comes back in another format.
    OnNewRate(OnNewRate),
    /// Takes the device of an input or a bus in its new format (true), or lets it stay away.
    TakeRate(Target, bool),
    /// Sets the compressor of a bus by its one knob, 0 (off) to 10.
    BusComp(usize, f32),
    /// Sets the mix of the compressor of a bus in percent.
    BusCompMix(usize, f32),
    /// Sets the sidechain high-pass of the compressor of a bus in Hz.
    BusCompHpf(usize, f32),
    /// Changes one setting of the multiband compressor of a bus.
    Multiband(usize, MultibandChange),
    /// Starts to record a bus, or ends that.
    Record(usize, Rec),
    /// Sets what a bus does with its two sides.
    BusMix(usize, MixMode),
    /// Sets the delay of a bus in milliseconds.
    BusDelay(usize, f32),
    /// Changes one setting of the channel strip of an input.
    Strip(usize, StripChange),
    /// Switches the equalizer of an input on or off.
    InputEq(usize, bool),
    /// Changes one setting of one band (second index, from 0) of the equalizer of an input.
    InputEqBand(usize, usize, BandChange),
    /// Puts the equalizer of an input before its gate and compressor (true) or behind them.
    InputEqPre(usize, bool),
    /// Changes the switch or the ceiling of the limiter of an input.
    InputLimit(usize, LimitChange),
    /// Changes one setting of the ducker of an input.
    Duck(usize, DuckChange),
    /// Changes one setting of the sidechain of an input.
    Sidechain(usize, SidechainChange),
    /// Changes one setting of the de-esser of an input.
    Deess(usize, DeessChange),
    /// Takes an input into the automixer or out of it.
    Automix(usize, bool),
    /// Sets the priority of an input in the automixer in dB.
    AutomixWeight(usize, f32),
    /// Routes an input (first index) to a bus (second index), or takes it off.
    Route(usize, usize, bool),
    /// Sets the level of a crossing (input, bus) in dB, reached in so many milliseconds: what of
    /// the input this bus gets.
    Send(usize, usize, f32, u32),
    /// Takes the send of a crossing (input, bus) before the input's fader (true) or after it.
    SendPre(usize, usize, bool),
    /// Makes an input or a bus recall safe (a scene leaves it alone), or no longer.
    Safe(Target, bool),
    /// Changes the fader, the mute or the recall safe of the VCA of this name.
    Vca(String, VcaChange),
    /// Changes to the scene of this name.
    Scene(String),
    /// Lists the scenes.
    Scenes,
    /// Lets the next movement on the MIDI controller bind this address or `scene/<name>`.
    Learn(String),
    /// Takes the MIDI binding of this address or `scene/<name>` away.
    Unlearn(String),
    /// Lists the current state.
    Show,
    /// Writes the current state as a profile to this path.
    Save(String),
    /// Lists the commands.
    Help,
    /// Ends the run.
    Stop,
}

/// The command summary `help` prints.
pub const HELP: &str = "\
gain <target> <dB>   set the gain of an input or bus (gain A1 -6, gain 2 0)
mute <target>        mute an input or bus; unmute <target> undoes it
solo <input>         hear only the soloed inputs; unsolo <input> undoes it
pan <input> <-1..1>  pan a mono input, balance a stereo one
gate <input> <0..10> keep an input quiet below a level (gate 2 3); gate 2 off undoes it
gate <input> threshold|range <dB>, gate <input> attack|hold|release <ms>
                     one value of the gate beside the knob; the next turn of the knob replaces it
comp <input> <0..10> even out an input's level and make it louder; comp 2 off undoes it
comp <input> threshold|makeup <dB>, comp <input> ratio <n>, comp <input> attack|release <ms>
                     one value of the compressor beside the knob, as with the gate
comp <bus> <0..10>   the bus compressor on the sum (comp A1 3); comp <bus> mix <0..100> blends
                     in the dry sum, comp <bus> hpf <20..500> keeps the bass from pumping
polarity <input> on|off
                     turn the polarity of an input over (phase 2 on)
hpf <input> <Hz>|off the high-pass of an input, 20 to 1000 (hpf 2 80); lpf <input> <Hz>|off
                     its low-pass, 1000 to 20000
delay <input> <ms>   hold an input back, 0 to 250, to line it up with another (delay 3 12.5)
width <input> <%>|mono
                     the width of a stereo input, 0 (mono) to 200 (width 1 mono)
duck <input> by <key>
                     turn an input down while another one sounds (duck music by mic);
                     duck <input> off undoes it; duck <input> depth <dB> says how far, 0 to
                     60, and threshold <dB>, attack <ms>, hold <ms>, release <ms> set the rest
sidechain <input> by <key>
                     gate and compressor of an input listen to another one (sidechain bass by
                     kick); sidechain <input> off lets them listen to the input itself again
sidechain <input> hpf|lpf <Hz>|off
                     filters before its detectors only, the sound stays as it is: a high-pass,
                     20 to 10000, and a low-pass, 100 to 20000 (sidechain 1 hpf 4000)
deess <input> <dB>|off
                     the de-esser of an input: only the band of its sibilants goes down while
                     it is above this level, -60 to 0 (deess 1 -30; 0 is off); deess <input>
                     freq <Hz> moves the corner of that band, 2000 to 12000
mb <bus> low|mid|high <0..10>
                     the multiband compressor of a bus: one knob per band, so a loud bass no
                     longer turns the voices down (mb A1 low 4, mb A1 mid off); mb <bus> split
                     low|high <Hz> moves the corners, 60 to 1000 and 1000 to 10000
rec <bus> on|tracks|off
                     record what the bus plays into a new WAV file (rec A1 on), in the folder pult
                     of your music or in record_dir of the profile; tracks gives every input that
                     is routed to the bus a file of its own, as it is before the fader
mix <bus> stereo|mono|left|right|swap
                     what the bus does with its two sides (mix A1 mono): mono is (L+R)/2 on both,
                     so it can get quieter, left and right put one side on both
dim <bus> on|off     turn a bus down by its dim level, 20 dB at first; dim <bus> <dB> sets
                     the level, 0 to 60
talkback <input> on|off
                     make an input a talkback microphone: it is silent until talk on, which
                     opens it on its buses and dims the monitor buses; talk off ends it
pfl on|off           solo on a monitor bus listens before the fader: a soloed input is
                     heard there whatever its fader, mute and routing say; off is AFL
rate rebuild|ask|refuse
                     what to do with a device that comes back at another sample rate (or an
                     input with other channels): take it, ask first, or leave it away until it
                     is set back; rate accept <target> and rate decline <target> answer
eq <target> on|off   switch the equalizer of a bus or of an input
eq <target> <band> <setting> <value>
                     one setting of one of its 4 bands: gain <dB>, freq <Hz>, q <width>,
                     kind low|bell|high (eq A1 2 gain 6, eq 2 1 kind bell); threshold
                     <dB>|off makes the band dynamic: its gain comes in only while its own
                     range is louder than that, -60 to 0 (eq A1 2 threshold -30)
eq <input> pre|post  the equalizer of an input before its gate and compressor (the compressor
                     then sees the equalized sound), or behind them, as it starts
limit <target> on|off
                     switch the limiter of a bus or of an input (an input's is off at first)
limit <target> <dB>  its ceiling, -20 to 0 (limit A1 -3, limit 2 -6)
limit <bus> look <ms>
                     its lookahead, 0 to 5: gentler, and the sound leaves that much later
route <input> <bus>  send an input to a bus too; unroute <input> <bus> takes it off
monitor <bus> on|off make a bus the monitor: solo acts only there, a talk bus keeps hearing all
automix <input> on|off
                     take a microphone into the automixer; automix <input> weight <dB>,
                     -12 to 12, gives it priority
send <input> <bus> <dB>
                     the level of that crossing, -60 to 12 (send 2 B1 -6): a mix of its own
                     per bus; send <input> <bus> pre|post takes it before or after the fader
vca <name> <dB>      the fader of a VCA group of the profile (vca drums -6): its members play that
                     much louder or quieter, their own faders stay; vca <name> mute|unmute
                     silences them all, a member that is muted itself stays so
safe <target> on|off recall safe: a scene leaves this input or bus alone; safe also works on a
                     VCA: vca <name> safe on|off
scene <name>         change to a scene of the profile; scenes lists them
learn <address>      the next movement on the MIDI controller binds it (learn input/1/gain,
                     learn scene/abend); unlearn <address> takes it off
show                 list gains, mutes and pans
save <file>          write the current state as a profile
quit                 stop (an empty line too)
A target is an input number (1), a unique part of its name or label (cable), a bus name (A1)
or a unique part of a bus label (boxen).
A gain, a VCA or a pan can take its time: gain A1 -6 over 500 gets there in 500 ms.";

/// Why a line is not a command.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ParseError(pub String);

impl fmt::Display for ParseError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

impl std::error::Error for ParseError {}

fn error<T>(message: impl Into<String>) -> Result<T, ParseError> {
    Err(ParseError(message.into()))
}

/// What a command may call an input: its full name, and the label before it, so that a part of
/// either finds it.
#[must_use]
pub fn search_name(name: &str, label: Option<&str>) -> String {
    match label {
        Some(label) => format!("{label} {name}"),
        None => name.to_owned(),
    }
}

/// Parses one line against the route's input names, bus names and bus labels. `bus_labels` goes
/// with `buses`, one entry each, empty for a bus without a label.
///
/// # Errors
///
/// [`ParseError`] naming the problem: an unknown keyword, a missing, unknown or ambiguous target,
/// or a value that is not a number.
pub fn parse<S: AsRef<str>>(
    line: &str,
    inputs: &[S],
    buses: &[S],
    bus_labels: &[S],
) -> Result<Command, ParseError> {
    let names = Names {
        inputs,
        buses,
        bus_labels,
    };
    let words: Vec<&str> = line.split_whitespace().collect();
    let Some((&keyword, rest)) = words.split_first() else {
        return Ok(Command::Stop);
    };
    match keyword.to_lowercase().as_str() {
        "quit" | "q" | "exit" | "stop" => no_arguments(rest, Command::Stop),
        "show" | "list" | "ls" => no_arguments(rest, Command::Show),
        "help" | "?" | "h" => no_arguments(rest, Command::Help),
        "scenes" => no_arguments(rest, Command::Scenes),
        "learn" | "unlearn" | "scene" | "save" => with_text(keyword, line),
        "mute" | "unmute" => {
            let target = target(&rest.join(" "), names)?;
            Ok(Command::Mute(target, keyword.eq_ignore_ascii_case("mute")))
        }
        "solo" | "unsolo" => match target(&rest.join(" "), names)? {
            Target::Input(index) => Ok(Command::Solo(index, keyword.eq_ignore_ascii_case("solo"))),
            Target::Bus(_) => error("solo works on inputs only"),
        },
        "gain" => {
            let (rest, ramp_ms) = split_ramp(rest)?;
            let (name, value) = split_value(rest, "gain <target> <dB> [over <ms>]")?;
            Ok(Command::Gain(target(&name, names)?, value, ramp_ms))
        }
        "pan" => {
            let (rest, ramp_ms) = split_ramp(rest)?;
            let (name, value) = split_value(rest, "pan <input> <-1..1> [over <ms>]")?;
            match target(&name, names)? {
                Target::Input(index) => Ok(Command::Pan(index, value, ramp_ms)),
                Target::Bus(_) => error("pan works on inputs only"),
            }
        }
        "comp" | "compressor"
            if matches!(rest, [.., setting, _] if setting.eq_ignore_ascii_case("mix")
                || setting.eq_ignore_ascii_case("hpf")) =>
        {
            bus_comp(rest, names)
        }
        "gate" | "comp" | "compressor" => {
            let gate = keyword.eq_ignore_ascii_case("gate");
            if let Some(command) = single_value(gate, rest, names) {
                return command;
            }
            let usage = if gate {
                "gate <input> <0..10|off>"
            } else {
                "comp <input> <0..10|off>"
            };
            // `off` is the knob at 0.
            let off = rest
                .last()
                .is_some_and(|word| word.eq_ignore_ascii_case("off"));
            let (name, amount) = if off && rest.len() > 1 {
                (rest[..rest.len() - 1].join(" "), 0.0)
            } else {
                split_value(rest, usage)?
            };
            match target(&name, names)? {
                Target::Input(index) if gate => Ok(Command::Gate(index, amount)),
                Target::Input(index) => Ok(Command::Comp(index, amount)),
                Target::Bus(index) if !gate => Ok(Command::BusComp(index, amount)),
                Target::Bus(_) => error(format!("{keyword} works on inputs only")),
            }
        }
        "eq" => equalizer(rest, names),
        "limit" => limiter(rest, names),
        "route" | "unroute" => {
            let on = keyword.eq_ignore_ascii_case("route");
            let (input, bus) = route(rest, names)?;
            Ok(Command::Route(input, bus, on))
        }
        "send" => send(rest, names),
        "vca" => vca(rest),
        "safe" => safe(rest, names),
        "monitor" => monitor(rest, names),
        "dim" | "talkback" | "talk" | "pfl" => monitoring(&keyword.to_lowercase(), rest, names),
        "rate" => new_rate(rest, names),
        "automix" => automix(rest, names),
        "mix" => bus_mix(rest, names),
        "rec" => record(rest, names),
        "mb" | "multiband" => multiband(rest, names),
        "duck" => duck(rest, names),
        "sidechain" => sidechain(rest, names),
        "deess" | "de-ess" => deess(rest, names),
        "polarity" | "phase" | "hpf" | "lpf" | "delay" | "width" => {
            strip(&keyword.to_lowercase(), rest, names)
        }
        other => error(format!("unknown command \"{other}\"; type help")),
    }
}

/// `comp <bus> mix <0..100>` or `comp <bus> hpf <Hz>`; the bus may have several words.
fn bus_comp<S: AsRef<str>>(rest: &[&str], names: Names<'_, S>) -> Result<Command, ParseError> {
    let [bus @ .., setting, value] = rest else {
        return error("usage: comp <bus> mix <0..100>, or comp <bus> hpf <20..500>");
    };
    let value: f32 = value
        .parse()
        .map_err(|_| ParseError(format!("{setting} takes a number, not \"{value}\"")))?;
    let Target::Bus(index) = target(&bus.join(" "), names)? else {
        return error(format!("comp {setting} works on buses only"));
    };
    Ok(if setting.eq_ignore_ascii_case("mix") {
        Command::BusCompMix(index, value)
    } else {
        Command::BusCompHpf(index, value)
    })
}

/// `learn`, `unlearn`, `scene` and `save`: the rest of the line as typed, so an address, the
/// name of a scene or a path keeps its spaces.
fn with_text(keyword: &str, line: &str) -> Result<Command, ParseError> {
    let text = line.trim_start()[keyword.len()..].trim().to_owned();
    let empty = text.is_empty();
    match keyword.to_lowercase().as_str() {
        "learn" | "unlearn" if empty => {
            error("which address? (learn input/1/gain, learn scene/abend)")
        }
        "scene" if empty => error("scene needs a name (scene abend); scenes lists them"),
        "save" if empty => error("save needs a file name (save abend.toml)"),
        "learn" => Ok(Command::Learn(text)),
        "unlearn" => Ok(Command::Unlearn(text)),
        "scene" => Ok(Command::Scene(text)),
        _ => Ok(Command::Save(text)),
    }
}

/// `polarity|phase <input> on|off`, `hpf|lpf <input> <Hz>|off`, `delay <input> <ms>`,
/// `width <input> <%>|mono`; the input may have several words.
fn strip<S: AsRef<str>>(
    keyword: &str,
    rest: &[&str],
    names: Names<'_, S>,
) -> Result<Command, ParseError> {
    let usage = match keyword {
        "polarity" | "phase" => "polarity <input> on|off",
        "hpf" => "hpf <input> <Hz>|off",
        "lpf" => "lpf <input> <Hz>|off",
        "delay" => "delay <input|bus> <ms>|off",
        _ => "width <input> <%>|mono",
    };
    let Some((&value, input)) = rest.split_last() else {
        return error(format!("usage: {usage}"));
    };
    if input.is_empty() {
        return error(format!("usage: {usage}"));
    }
    let word = value.to_ascii_lowercase();
    let number = || match value.parse::<f32>() {
        Ok(number) if number.is_finite() => Ok(number),
        _ => error(format!("\"{value}\" is not a number; usage: {usage}")),
    };
    let change = match (keyword, word.as_str()) {
        ("polarity" | "phase", "on") => StripChange::Polarity(true),
        ("polarity" | "phase", "off") => StripChange::Polarity(false),
        ("polarity" | "phase", _) => return error(format!("usage: {usage}")),
        ("hpf", "off") => StripChange::Hpf(HPF_RANGE_HZ.0),
        ("hpf", _) => StripChange::Hpf(number()?),
        ("lpf", "off") => StripChange::Lpf(LPF_RANGE_HZ.1),
        ("lpf", _) => StripChange::Lpf(number()?),
        ("delay", "off") => StripChange::Delay(0.0),
        ("delay", _) => StripChange::Delay(number()?),
        (_, "mono") => StripChange::Width(0.0),
        _ => StripChange::Width(number()?),
    };
    match target(&input.join(" "), names)? {
        Target::Input(index) => Ok(Command::Strip(index, change)),
        Target::Bus(index) => match change {
            StripChange::Delay(ms) => Ok(Command::BusDelay(index, ms)),
            _ => error(format!("{keyword} works on inputs only")),
        },
    }
}

/// `deess <input> <dB>|off` or `deess <input> freq <Hz>`; the input may have several words.
/// Whether a number is inside its range, the desk says.
fn deess<S: AsRef<str>>(rest: &[&str], names: Names<'_, S>) -> Result<Command, ParseError> {
    let usage = "usage: deess <input> <dB>|off, or deess <input> freq <Hz>";
    let only_input = |words: &[&str]| match target(&words.join(" "), names)? {
        Target::Input(index) => Ok(index),
        Target::Bus(_) => error("a de-esser belongs to an input, not a bus"),
    };
    let number = |value: &str| -> Result<f32, ParseError> {
        match value.parse::<f32>() {
            Ok(number) if number.is_finite() => Ok(number),
            _ => error(format!("\"{value}\" is not a number; {usage}")),
        }
    };
    if let [input @ .., word, value] = rest
        && !input.is_empty()
        && word.eq_ignore_ascii_case("freq")
    {
        let hz = number(value)?;
        return Ok(Command::Deess(only_input(input)?, DeessChange::Freq(hz)));
    }
    let [input @ .., value] = rest else {
        return error(usage);
    };
    if input.is_empty() {
        return error(usage);
    }
    let db = if value.eq_ignore_ascii_case("off") {
        crate::deess::THRESHOLD_DB.1
    } else {
        number(value)?
    };
    Ok(Command::Deess(
        only_input(input)?,
        DeessChange::Threshold(db),
    ))
}

/// `sidechain <input> by <key>`, `sidechain <input> off` or `sidechain <input> hpf|lpf
/// <Hz>|off`; both inputs may have several words.
fn sidechain<S: AsRef<str>>(rest: &[&str], names: Names<'_, S>) -> Result<Command, ParseError> {
    use crate::sidechain::{HPF_HZ, LPF_HZ};
    let usage = "usage: sidechain <input> by <key input>, sidechain <input> off, or sidechain \
                 <input> hpf|lpf <Hz>|off";
    let only_input = |words: &[&str], what: &str| match target(&words.join(" "), names)? {
        Target::Input(index) => Ok(index),
        Target::Bus(_) => error(format!("{what} an input, not a bus")),
    };
    // The first `by` with words on both sides divides the input from its key.
    if let Some(place) = rest
        .iter()
        .position(|word| word.eq_ignore_ascii_case("by"))
        .filter(|&place| place > 0 && place + 1 < rest.len())
    {
        let input = only_input(&rest[..place], "a sidechain belongs to")?;
        let key = only_input(&rest[place + 1..], "the key is")?;
        return Ok(Command::Sidechain(input, SidechainChange::Key(key + 1)));
    }
    // A filter: its word and its corner behind the input.
    if let [input @ .., filter, value] = rest
        && !input.is_empty()
    {
        let off = value.eq_ignore_ascii_case("off");
        let change = match filter.to_ascii_lowercase().as_str() {
            "hpf" if off => Some(SidechainChange::Hpf(HPF_HZ.0)),
            "lpf" if off => Some(SidechainChange::Lpf(LPF_HZ.1)),
            word @ ("hpf" | "lpf") => match value.parse::<f32>() {
                Ok(hz) if hz.is_finite() && word == "hpf" => Some(SidechainChange::Hpf(hz)),
                Ok(hz) if hz.is_finite() => Some(SidechainChange::Lpf(hz)),
                _ => return error(format!("\"{value}\" is not a number; {usage}")),
            },
            _ => None,
        };
        if let Some(change) = change {
            let input = only_input(input, "a sidechain belongs to")?;
            return Ok(Command::Sidechain(input, change));
        }
    }
    if let [input @ .., last] = rest
        && !input.is_empty()
        && last.eq_ignore_ascii_case("off")
    {
        let input = only_input(input, "a sidechain belongs to")?;
        return Ok(Command::Sidechain(input, SidechainChange::Key(0)));
    }
    error(usage)
}

/// `gate <input> threshold <dB>` and its like: one value of a gate or a compressor beside the
/// knob. `None` when it is no such line, or its words before the number are an input themselves
/// (one called `Kick Attack`), whose knob is meant then.
fn single_value<S: AsRef<str>>(
    gate: bool,
    rest: &[&str],
    names: Names<'_, S>,
) -> Option<Result<Command, ParseError>> {
    let [input @ .., word, value] = rest else {
        return None;
    };
    let param = DynamicsParam::from_word(gate, word)?;
    if input.is_empty() || target(&rest[..rest.len() - 1].join(" "), names).is_ok() {
        return None;
    }
    Some(
        match (value.parse::<f32>(), target(&input.join(" "), names)) {
            (Ok(number), Ok(Target::Input(index))) if number.is_finite() => {
                Ok(Command::Dynamics(index, param.change(number)))
            }
            (_, Err(why)) => Err(why),
            (_, Ok(Target::Bus(_))) => error(format!(
                "{} {} works on inputs only",
                param.owner(),
                param.word()
            )),
            _ => error(format!("\"{value}\" is not a number")),
        },
    )
}

/// `duck <input> by <key>`, `duck <input> off` or `duck <input> <setting> <value>` with the
/// settings depth, threshold, attack, hold and release; both inputs may have several words.
fn duck<S: AsRef<str>>(rest: &[&str], names: Names<'_, S>) -> Result<Command, ParseError> {
    let usage = "usage: duck <input> by <key input>, duck <input> off, or duck <input> \
                 depth|threshold|attack|hold|release <value>";
    let only_input = |words: &[&str], what: &str| match target(&words.join(" "), names)? {
        Target::Input(index) => Ok(index),
        Target::Bus(_) => error(format!("{what} an input, not a bus")),
    };
    // The first `by` with words on both sides divides the input from its key.
    if let Some(place) = rest
        .iter()
        .position(|word| word.eq_ignore_ascii_case("by"))
        .filter(|&place| place > 0 && place + 1 < rest.len())
    {
        let input = only_input(&rest[..place], "duck works on")?;
        let key = only_input(&rest[place + 1..], "the key is")?;
        return Ok(Command::Duck(input, DuckChange::Key(key + 1)));
    }
    if let [input @ .., last] = rest
        && !input.is_empty()
        && last.eq_ignore_ascii_case("off")
    {
        let input = only_input(input, "duck works on")?;
        return Ok(Command::Duck(input, DuckChange::Key(0)));
    }
    let [input @ .., setting, value] = rest else {
        return error(usage);
    };
    if input.is_empty() {
        return error(usage);
    }
    let number = match value.parse::<f32>() {
        Ok(number) if number.is_finite() => number,
        _ => return error(format!("\"{value}\" is not a number; {usage}")),
    };
    let change = match setting.to_ascii_lowercase().as_str() {
        "depth" => DuckChange::Depth(number),
        "threshold" => DuckChange::Threshold(number),
        "attack" => DuckChange::Attack(number),
        "hold" => DuckChange::Hold(number),
        "release" => DuckChange::Release(number),
        other => return error(format!("\"{other}\" is no setting of a ducker; {usage}")),
    };
    Ok(Command::Duck(only_input(input, "duck works on")?, change))
}

/// `mb <bus> low|mid|high <0..10|off>` or `mb <bus> split low|high <Hz>`; the bus may have
/// several words.
fn multiband<S: AsRef<str>>(rest: &[&str], names: Names<'_, S>) -> Result<Command, ParseError> {
    let usage = "usage: mb <bus> low|mid|high <0..10|off>, or mb <bus> split low|high <Hz>";
    let [before @ .., word, value] = rest else {
        return error(usage);
    };
    let word = word.to_ascii_lowercase();
    let number = || match value.parse::<f32>() {
        Ok(number) if number.is_finite() => Ok(number),
        _ => error(format!("\"{value}\" is not a number; {usage}")),
    };
    let (bus, change) = match before {
        [bus @ .., split] if split.eq_ignore_ascii_case("split") && !bus.is_empty() => {
            let change = match word.as_str() {
                "low" => MultibandChange::LowSplit(number()?),
                "high" => MultibandChange::HighSplit(number()?),
                _ => return error(usage),
            };
            (bus, change)
        }
        bus => {
            let Some(band) = BAND_WORDS.iter().position(|&w| w == word) else {
                return error(usage);
            };
            let amount = if value.eq_ignore_ascii_case("off") {
                0.0
            } else {
                number()?
            };
            (bus, MultibandChange::Band(band, amount))
        }
    };
    if bus.is_empty() {
        return error(usage);
    }
    match target(&bus.join(" "), names)? {
        Target::Bus(index) => Ok(Command::Multiband(index, change)),
        Target::Input(_) => error("mb works on buses only"),
    }
}

/// `automix <input> on|off` or `automix <input> weight <dB>`; the input may have several words.
fn automix<S: AsRef<str>>(rest: &[&str], names: Names<'_, S>) -> Result<Command, ParseError> {
    let usage = "usage: automix <input> on|off, or automix <input> weight <dB>";
    let only_input = |words: &[&str]| match target(&words.join(" "), names)? {
        Target::Input(index) => Ok(index),
        Target::Bus(_) => error("automix works on inputs only"),
    };
    if let [input @ .., word, db] = rest
        && word.eq_ignore_ascii_case("weight")
        && !input.is_empty()
    {
        let db: f32 = db
            .parse()
            .map_err(|_| ParseError(format!("weight takes dB, not \"{db}\"")))?;
        return Ok(Command::AutomixWeight(only_input(input)?, db));
    }
    let Some((switch, input)) = rest.split_last() else {
        return error(usage);
    };
    let on = match switch.to_ascii_lowercase().as_str() {
        "on" => true,
        "off" => false,
        _ => return error(usage),
    };
    if input.is_empty() {
        return error(usage);
    }
    Ok(Command::Automix(only_input(input)?, on))
}

/// `dim <bus> on|off|<dB>`, `talkback <input> on|off`, `talk on|off` and `pfl on|off`; a bus or input may have
/// several words.
fn monitoring<S: AsRef<str>>(
    keyword: &str,
    rest: &[&str],
    names: Names<'_, S>,
) -> Result<Command, ParseError> {
    let usage = match keyword {
        "dim" => "usage: dim <bus> on|off, or dim <bus> <dB>",
        "talkback" => "usage: talkback <input> on|off",
        "pfl" => "usage: pfl on|off",
        _ => "usage: talk on|off",
    };
    let Some((value, name)) = rest.split_last() else {
        return error(usage);
    };
    let on = match value.to_ascii_lowercase().as_str() {
        "on" => Some(true),
        "off" => Some(false),
        _ => None,
    };
    if keyword == "talk" || keyword == "pfl" {
        return match on {
            Some(on) if name.is_empty() && keyword == "talk" => Ok(Command::Talk(on)),
            Some(on) if name.is_empty() => Ok(Command::Pfl(on)),
            _ => error(usage),
        };
    }
    if name.is_empty() {
        return error(usage);
    }
    match (keyword, target(&name.join(" "), names)?, on) {
        ("dim", Target::Bus(index), Some(on)) => Ok(Command::Dim(index, on)),
        ("dim", Target::Bus(index), None) => match value.parse::<f32>() {
            Ok(db) if db.is_finite() => Ok(Command::DimLevel(index, db)),
            _ => error(format!("\"{value}\" is no level in dB; {usage}")),
        },
        ("dim", Target::Input(_), _) => error("dim works on buses only"),
        (_, Target::Input(index), Some(on)) => Ok(Command::Talkback(index, on)),
        (_, Target::Input(_), None) => error(usage),
        (_, Target::Bus(_), _) => error("talkback works on inputs only"),
    }
}

/// `rate rebuild|ask|refuse` and `rate accept|decline <target>`; the target may have several words.
fn new_rate<S: AsRef<str>>(rest: &[&str], names: Names<'_, S>) -> Result<Command, ParseError> {
    let usage = "usage: rate rebuild|ask|refuse, or rate accept|decline <target>";
    match rest {
        [word] => {
            OnNewRate::from_word(word).map_or_else(|| error(usage), |on| Ok(Command::OnNewRate(on)))
        }
        [word, name @ ..] => {
            let accept = match word.to_ascii_lowercase().as_str() {
                "accept" => true,
                "decline" => false,
                _ => return error(usage),
            };
            Ok(Command::TakeRate(target(&name.join(" "), names)?, accept))
        }
        [] => error(usage),
    }
}

/// `monitor <bus> on|off`; the bus may have several words.
fn monitor<S: AsRef<str>>(rest: &[&str], names: Names<'_, S>) -> Result<Command, ParseError> {
    let usage = "usage: monitor <bus> on|off";
    let Some((switch, bus)) = rest.split_last() else {
        return error(usage);
    };
    let on = match switch.to_ascii_lowercase().as_str() {
        "on" => true,
        "off" => false,
        _ => return error(usage),
    };
    match target(&bus.join(" "), names)? {
        Target::Bus(index) => Ok(Command::Monitor(index, on)),
        Target::Input(_) => error("monitor works on buses only"),
    }
}

/// `rec <bus> on|tracks|off`; the bus may have several words.
fn record<S: AsRef<str>>(rest: &[&str], names: Names<'_, S>) -> Result<Command, ParseError> {
    let usage = "usage: rec <bus> on|tracks|off";
    let Some((word, bus)) = rest.split_last().filter(|(_, bus)| !bus.is_empty()) else {
        return error(usage);
    };
    let rec = match on_off(word) {
        Some(true) => Rec::Mix,
        Some(false) => Rec::Off,
        None if word.eq_ignore_ascii_case("tracks") => Rec::Tracks,
        None => return error(usage),
    };
    match target(&bus.join(" "), names)? {
        Target::Bus(index) => Ok(Command::Record(index, rec)),
        Target::Input(_) => error("rec works on buses only"),
    }
}

/// `mix <bus> stereo|mono|left|right|swap`; the bus may have several words.
fn bus_mix<S: AsRef<str>>(rest: &[&str], names: Names<'_, S>) -> Result<Command, ParseError> {
    let usage = "usage: mix <bus> stereo|mono|left|right|swap";
    let Some((word, bus)) = rest.split_last().filter(|(_, bus)| !bus.is_empty()) else {
        return error(usage);
    };
    let Some(mode) = MixMode::from_word(word) else {
        return error(format!("\"{word}\" is no mix; {usage}"));
    };
    match target(&bus.join(" "), names)? {
        Target::Bus(index) => Ok(Command::BusMix(index, mode)),
        Target::Input(_) => error("mix works on buses only; an input has width"),
    }
}

/// `safe <target> on|off`; the target may have several words.
fn safe<S: AsRef<str>>(rest: &[&str], names: Names<'_, S>) -> Result<Command, ParseError> {
    let usage = "usage: safe <target> on|off";
    let Some((switch, name)) = rest.split_last() else {
        return error(usage);
    };
    match on_off(switch) {
        Some(on) if !name.is_empty() => Ok(Command::Safe(target(&name.join(" "), names)?, on)),
        _ => error(usage),
    }
}

fn on_off(word: &str) -> Option<bool> {
    match word.to_ascii_lowercase().as_str() {
        "on" => Some(true),
        "off" => Some(false),
        _ => None,
    }
}

/// `vca <name> <dB> [over <ms>]`, `vca <name> mute|unmute` or `vca <name> safe on|off`; the name may have several words.
/// The mixer resolves it, as it does the name of a scene.
fn vca(rest: &[&str]) -> Result<Command, ParseError> {
    let usage = "vca <name> <dB> [over <ms>], vca <name> mute|unmute, or vca <name> safe on|off";
    if let [name @ .., word, switch] = rest
        && !name.is_empty()
        && word.eq_ignore_ascii_case("safe")
        && let Some(on) = on_off(switch)
    {
        return Ok(Command::Vca(name.join(" "), VcaChange::Safe(on)));
    }
    if let [name @ .., word] = rest
        && !name.is_empty()
        && (word.eq_ignore_ascii_case("mute") || word.eq_ignore_ascii_case("unmute"))
    {
        let muted = word.eq_ignore_ascii_case("mute");
        return Ok(Command::Vca(name.join(" "), VcaChange::Mute(muted)));
    }
    let (rest, ramp_ms) = split_ramp(rest)?;
    let (name, db) = split_value(rest, usage)?;
    Ok(Command::Vca(name, VcaChange::Gain(db, ramp_ms)))
}

/// `send <input> <bus> <dB> [over <ms>]` or `send <input> <bus> pre|post`.
fn send<S: AsRef<str>>(rest: &[&str], names: Names<'_, S>) -> Result<Command, ParseError> {
    let usage = "usage: send <input> <bus> <dB> [over <ms>], or send <input> <bus> pre|post";
    if let [words @ .., last] = rest
        && (last.eq_ignore_ascii_case("pre") || last.eq_ignore_ascii_case("post"))
    {
        if words.len() < 2 {
            return error(usage);
        }
        let (input, bus) = route(words, names)?;
        return Ok(Command::SendPre(
            input,
            bus,
            last.eq_ignore_ascii_case("pre"),
        ));
    }
    let (rest, ramp_ms) = split_ramp(rest)?;
    let (name, db) = split_value(rest, usage.trim_start_matches("usage: "))?;
    let words: Vec<&str> = name.split_whitespace().collect();
    if words.len() < 2 {
        return error(usage);
    }
    let (input, bus) = route(&words, names)?;
    Ok(Command::Send(input, bus, db, ramp_ms))
}

/// `eq <bus> on|off` or `eq <bus> <band> <setting> <value>`; the bus may have several words.
fn equalizer<S: AsRef<str>>(rest: &[&str], names: Names<'_, S>) -> Result<Command, ParseError> {
    let usage = "usage: eq <bus or input> on|off, eq <bus or input> <band> \
                 gain|freq|q|kind|threshold <value>, or eq <input> pre|post";
    // `eq A1 2 threshold off` ends like `eq A1 off`, but sets a band.
    let of_a_band =
        matches!(rest, [.., _, _, setting, _] if setting.eq_ignore_ascii_case("threshold"));
    if let [name @ .., word] = rest
        && !name.is_empty()
        && !of_a_band
    {
        let word = word.to_ascii_lowercase();
        let found = || target(&name.join(" "), names);
        match word.as_str() {
            "on" | "off" => {
                return Ok(match found()? {
                    Target::Bus(index) => Command::Eq(index, word == "on"),
                    Target::Input(index) => Command::InputEq(index, word == "on"),
                });
            }
            "pre" | "post" => {
                return match found()? {
                    Target::Input(index) => Ok(Command::InputEqPre(index, word == "pre")),
                    Target::Bus(_) => error("eq pre and post work on inputs only"),
                };
            }
            _ => {}
        }
    }
    let [bus @ .., band, setting, value] = rest else {
        return error(usage);
    };
    if bus.is_empty() {
        return error(usage);
    }
    let number = |what: &str| match value.parse::<f32>() {
        Ok(number) if number.is_finite() => Ok(number),
        _ => error(format!("\"{value}\" is no {what}; {usage}")),
    };
    let change = match setting.to_lowercase().as_str() {
        "gain" => BandChange::Gain(number("gain in dB")?),
        "freq" => BandChange::Freq(number("frequency in Hz")?),
        "q" => BandChange::Q(number("width")?),
        "threshold" if value.eq_ignore_ascii_case("off") => {
            BandChange::Threshold(crate::eq::EQ_THRESHOLD_DB.1)
        }
        "threshold" => BandChange::Threshold(number("threshold in dB")?),
        "kind" => match BandKind::from_word(value) {
            Some(kind) => BandChange::Kind(kind),
            None => {
                return error(format!(
                    "\"{value}\" is no kind; kinds are low, bell and high"
                ));
            }
        },
        other => return error(format!("\"{other}\" is no setting of a band; {usage}")),
    };
    let band = match band.parse::<usize>().ok().and_then(|n| n.checked_sub(1)) {
        Some(index) if index < EQ_BANDS => index,
        _ => {
            return error(format!(
                "there is no band {band}; bands are 1 to {EQ_BANDS}"
            ));
        }
    };
    Ok(match target(&bus.join(" "), names)? {
        Target::Bus(index) => Command::EqBand(index, band, change),
        Target::Input(index) => Command::InputEqBand(index, band, change),
    })
}

/// `limit <bus> on|off`, `limit <bus> <dB>` or `limit <bus> look <ms>`; the bus may have several
/// words.
fn limiter<S: AsRef<str>>(rest: &[&str], names: Names<'_, S>) -> Result<Command, ParseError> {
    let usage = "usage: limit <bus or input> on|off, limit <bus or input> <dB>, or limit <bus> \
                 look <ms>";
    let only_bus = |words: &[&str]| match target(&words.join(" "), names)? {
        Target::Bus(index) => Ok(index),
        Target::Input(_) => error("the limiter of an input has no lookahead"),
    };
    let number = |value: &str, what: &str| match value.parse::<f32>() {
        Ok(number) if number.is_finite() => Ok(number),
        _ => error(format!("\"{value}\" is no {what}; {usage}")),
    };
    if let [bus @ .., look, value] = rest
        && !bus.is_empty()
        && (look.eq_ignore_ascii_case("look") || look.eq_ignore_ascii_case("lookahead"))
    {
        let ms = number(value, "lookahead in ms")?;
        return Ok(Command::Limit(only_bus(bus)?, LimitChange::Lookahead(ms)));
    }
    let [bus @ .., last] = rest else {
        return error(usage);
    };
    if bus.is_empty() {
        return error(usage);
    }
    let change = if last.eq_ignore_ascii_case("on") || last.eq_ignore_ascii_case("off") {
        LimitChange::Switch(last.eq_ignore_ascii_case("on"))
    } else {
        LimitChange::Ceiling(number(last, "ceiling in dB")?)
    };
    Ok(match target(&bus.join(" "), names)? {
        Target::Bus(index) => Command::Limit(index, change),
        Target::Input(index) => Command::InputLimit(index, change),
    })
}

fn no_arguments(rest: &[&str], command: Command) -> Result<Command, ParseError> {
    if rest.is_empty() {
        Ok(command)
    } else {
        error(format!("\"{}\" is too much here", rest.join(" ")))
    }
}

/// Takes `over <ms>` off the end of a gain or pan. Only with a target and a value before it, so
/// an input whose name holds the word stays one: `gain over 3` sets the input called over.
fn split_ramp<'a, 'b>(rest: &'a [&'b str]) -> Result<(&'a [&'b str], u32), ParseError> {
    if let [before @ .., value, keyword, ms] = rest
        && keyword.eq_ignore_ascii_case("over")
        && !before.is_empty()
        && value.parse::<f32>().is_ok()
    {
        return match ms.parse::<u32>() {
            Ok(ms) => Ok((&rest[..rest.len() - 2], ms)),
            Err(_) => error(format!("\"{ms}\" is no time in milliseconds")),
        };
    }
    Ok((rest, 0))
}

/// The target words and the number after them.
fn split_value(rest: &[&str], usage: &str) -> Result<(String, f32), ParseError> {
    let Some((&value, name)) = rest.split_last() else {
        return error(format!("usage: {usage}"));
    };
    if name.is_empty() {
        return error(format!("usage: {usage}"));
    }
    match value.parse::<f32>() {
        Ok(number) if number.is_finite() => Ok((name.join(" "), number)),
        _ => error(format!("\"{value}\" is not a number; usage: {usage}")),
    }
}

/// What a line may call the parts of the route.
struct Names<'a, S> {
    inputs: &'a [S],
    buses: &'a [S],
    bus_labels: &'a [S],
}

// By hand: a derive would ask for `S: Copy`, and only references are copied.
impl<S> Clone for Names<'_, S> {
    fn clone(&self) -> Self {
        *self
    }
}

impl<S> Copy for Names<'_, S> {}

/// The bus called `name`, or the only one whose label holds it; `Ok(None)` for none.
fn bus<S: AsRef<str>>(name: &str, names: Names<'_, S>) -> Result<Option<usize>, ParseError> {
    if let Some(index) = names
        .buses
        .iter()
        .position(|bus| bus.as_ref().eq_ignore_ascii_case(name))
    {
        return Ok(Some(index));
    }
    match select(name, names.bus_labels) {
        Ok(index) => Ok(Some(index)),
        Err(SelectError::NotFound { .. }) => Ok(None),
        Err(SelectError::Ambiguous { candidates, .. }) => error(format!(
            "\"{name}\" matches several buses: {}; use the bus name",
            candidates.join(", ")
        )),
    }
}

/// The input and the bus of `route`. Both can have several words, so every place to divide them is
/// tried: exactly one reading must make sense. Without one, the last word is taken for the bus, to
/// say what is wrong.
fn route<S: AsRef<str>>(rest: &[&str], names: Names<'_, S>) -> Result<(usize, usize), ParseError> {
    let usage = "usage: route <input> <bus>";
    if rest.len() < 2 {
        return error(usage);
    }
    let mut readings = Vec::new();
    for place in 1..rest.len() {
        let (input_words, bus_words) = rest.split_at(place);
        if let (Ok(Target::Input(input)), Ok(Some(bus))) = (
            target(&input_words.join(" "), names),
            bus(&bus_words.join(" "), names),
        ) && !readings.contains(&(input, bus))
        {
            readings.push((input, bus));
        }
    }
    match readings.as_slice() {
        [reading] => return Ok(*reading),
        [] => {}
        _ => {
            return error(format!(
                "\"{}\" can be read several ways; use the input number and the bus name",
                rest.join(" ")
            ));
        }
    }
    let (bus_name, input_words) = (rest[rest.len() - 1], &rest[..rest.len() - 1]);
    let Some(bus) = bus(bus_name, names)? else {
        return error(format!("there is no bus \"{bus_name}\""));
    };
    match target(&input_words.join(" "), names)? {
        Target::Input(input) => Ok((input, bus)),
        Target::Bus(_) => error("only an input can be routed to a bus"),
    }
}

/// An input number, a bus name, or a unique part of an input name or a bus label. A part that fits
/// an input and a bus label too is refused, whichever of them it would have been.
fn target<S: AsRef<str>>(name: &str, names: Names<'_, S>) -> Result<Target, ParseError> {
    let name = name.trim().trim_start_matches('[').trim_end_matches(']');
    if name.is_empty() {
        return error("which input or bus? (a number, a name part or a bus name)");
    }
    if let Ok(number) = name.parse::<usize>() {
        return match number.checked_sub(1) {
            Some(index) if index < names.inputs.len() => Ok(Target::Input(index)),
            _ => error(format!(
                "there is no input {number}; inputs are 1 to {}",
                names.inputs.len()
            )),
        };
    }
    let bus = bus(name, names)?;
    // The name of a bus is exact, nothing else can mean it.
    if let Some(index) = bus
        && names.buses[index].as_ref().eq_ignore_ascii_case(name)
    {
        return Ok(Target::Bus(index));
    }
    match (select(name, names.inputs), bus) {
        (Ok(index), None) => Ok(Target::Input(index)),
        (Err(SelectError::NotFound { .. }), Some(index)) => Ok(Target::Bus(index)),
        (Err(SelectError::NotFound { .. }), None) => {
            error(format!("no input or bus matches \"{name}\""))
        }
        (Ok(index), Some(bus)) => error(format!(
            "\"{name}\" matches input {} and bus {}; use the number or the bus name",
            index + 1,
            names.buses[bus].as_ref()
        )),
        (Err(SelectError::Ambiguous { candidates, .. }), None) => error(format!(
            "\"{name}\" matches several inputs: {}; use the number",
            candidates.join(", ")
        )),
        (Err(SelectError::Ambiguous { candidates, .. }), Some(bus)) => error(format!(
            "\"{name}\" matches several inputs ({}) and bus {}; use the number or the bus name",
            candidates.join(", "),
            names.buses[bus].as_ref()
        )),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const INPUTS: [&str; 3] = ["CABLE Output", "Analogue 1 + 2", "Spotify.exe"];
    const BUSES: [&str; 2] = ["A1", "B2"];
    const NO_LABELS: [&str; 2] = ["", ""];

    fn ok(line: &str) -> Command {
        parse(line, &INPUTS, &BUSES, &NO_LABELS).expect(line)
    }

    fn bad(line: &str) -> String {
        parse(line, &INPUTS, &BUSES, &NO_LABELS).expect_err(line).0
    }

    #[test]
    fn safe_takes_an_input_or_a_bus_and_a_switch() {
        let parse = |line: &str| parse(line, &["CABLE Output", "Mic"], &["A1"], &[""]);
        assert_eq!(
            parse("safe 2 on"),
            Ok(Command::Safe(Target::Input(1), true))
        );
        assert_eq!(
            parse("safe cable output OFF"),
            Ok(Command::Safe(Target::Input(0), false))
        );
        assert_eq!(parse("safe A1 on"), Ok(Command::Safe(Target::Bus(0), true)));
        for bad in ["safe", "safe on", "safe 2", "safe 2 maybe", "safe 9 on"] {
            assert!(parse(bad).is_err(), "{bad}");
        }
    }

    #[test]
    fn a_vca_takes_a_name_of_several_words_and_a_gain_or_a_mute() {
        let parse = |line: &str| parse::<&str>(line, &[], &[], &[]);
        let vca = |name: &str, change| Ok(Command::Vca(name.to_owned(), change));
        assert_eq!(
            parse("vca Drums -6"),
            vca("Drums", VcaChange::Gain(-6.0, 0))
        );
        assert_eq!(
            parse("VCA all voices -6 over 500"),
            vca("all voices", VcaChange::Gain(-6.0, 500))
        );
        assert_eq!(
            parse("vca all voices safe on"),
            vca("all voices", VcaChange::Safe(true))
        );
        assert_eq!(
            parse("vca safe safe off"),
            vca("safe", VcaChange::Safe(false))
        );
        // A number may end a name: the last word is the value.
        assert_eq!(
            parse("vca Drums 2 -6"),
            vca("Drums 2", VcaChange::Gain(-6.0, 0))
        );
        assert_eq!(parse("vca Drums mute"), vca("Drums", VcaChange::Mute(true)));
        assert_eq!(
            parse("vca mute UNMUTE"),
            vca("mute", VcaChange::Mute(false))
        );
        for bad in [
            "vca safe on",
            "vca Drums safe",
            "vca",
            "vca Drums",
            "vca -6",
            "vca mute",
            "vca Drums loud",
            "vca Drums nan",
        ] {
            assert!(parse(bad).is_err(), "{bad}");
        }
    }

    #[test]
    fn comp_on_a_bus_is_its_bus_compressor() {
        assert_eq!(ok("comp A1 3"), Command::BusComp(0, 3.0));
        assert_eq!(ok("comp b2 off"), Command::BusComp(1, 0.0));
        assert_eq!(ok("comp A1 mix 40"), Command::BusCompMix(0, 40.0));
        assert_eq!(ok("COMP b2 HPF 120"), Command::BusCompHpf(1, 120.0));
        assert_eq!(ok("rec A1 on"), Command::Record(0, Rec::Mix));
        assert_eq!(ok("rec b2 OFF"), Command::Record(1, Rec::Off));
        assert_eq!(ok("rec A1 Tracks"), Command::Record(0, Rec::Tracks));
        assert_eq!(ok("mix A1 mono"), Command::BusMix(0, MixMode::Mono));
        assert_eq!(ok("MIX b2 Swap"), Command::BusMix(1, MixMode::Swap));
        assert_eq!(ok("delay A1 12.5"), Command::BusDelay(0, 12.5));
        assert_eq!(ok("delay b2 off"), Command::BusDelay(1, 0.0));
        assert_eq!(
            ok("comp 2 4"),
            Command::Comp(1, 4.0),
            "an input keeps its own"
        );
        assert!(bad("gate A1 3").contains("inputs only"));
        assert!(bad("comp 2 mix 40").contains("buses only"));
        assert!(bad("comp A1 mix lots").contains("takes a number"));
    }

    #[test]
    fn a_band_gets_a_threshold_and_loses_it_again() {
        assert_eq!(
            ok("eq A1 2 threshold -30"),
            Command::EqBand(0, 1, BandChange::Threshold(-30.0))
        );
        // It ends like `eq A1 off`, and still sets the band.
        assert_eq!(
            ok("eq A1 2 threshold OFF"),
            Command::EqBand(0, 1, BandChange::Threshold(0.0))
        );
        assert_eq!(
            ok("eq cable 3 Threshold -12.5"),
            Command::InputEqBand(0, 2, BandChange::Threshold(-12.5))
        );
        assert!(bad("eq A1 2 threshold low").contains("is no threshold in dB"));
        assert_eq!(ok("eq A1 off"), Command::Eq(0, false));
    }

    #[test]
    fn a_de_esser_is_set_by_its_threshold_and_its_corner() {
        assert_eq!(
            ok("deess 1 -30"),
            Command::Deess(0, DeessChange::Threshold(-30.0))
        );
        assert_eq!(
            ok("deess cable OFF"),
            Command::Deess(0, DeessChange::Threshold(0.0))
        );
        assert_eq!(
            ok("deess 3 freq 7000"),
            Command::Deess(2, DeessChange::Freq(7000.0))
        );
        assert!(bad("deess A1 -30").contains("not a bus"));
        assert!(bad("deess 9 -30").contains("no input 9"));
        assert!(bad("deess 1 lots").contains("not a number"));
        assert!(bad("deess 1 freq high").contains("not a number"));
        assert!(bad("deess 1").contains("usage: deess"));
        assert!(bad("deess").contains("usage: deess"));
    }

    #[test]
    fn a_sidechain_is_set_by_its_key_and_its_filters() {
        assert_eq!(
            ok("sidechain 1 by 2"),
            Command::Sidechain(0, SidechainChange::Key(2))
        );
        assert_eq!(
            ok("sidechain cable off"),
            Command::Sidechain(0, SidechainChange::Key(0))
        );
        assert_eq!(
            ok("sidechain 3 hpf 4000"),
            Command::Sidechain(2, SidechainChange::Hpf(4000.0))
        );
        assert_eq!(
            ok("sidechain 3 HPF off"),
            Command::Sidechain(2, SidechainChange::Hpf(20.0))
        );
        assert_eq!(
            ok("sidechain 3 lpf off"),
            Command::Sidechain(2, SidechainChange::Lpf(20_000.0))
        );
        assert_eq!(
            ok("sidechain 3 lpf 800"),
            Command::Sidechain(2, SidechainChange::Lpf(800.0))
        );
        assert!(bad("sidechain A1 by 2").contains("not a bus"));
        assert!(bad("sidechain 1 by A1").contains("the key is an input"));
        assert!(bad("sidechain 1 by 9").contains("no input 9"));
        assert!(bad("sidechain 1 hpf high").contains("not a number"));
        assert!(bad("sidechain 1").contains("usage: sidechain"));
        assert!(bad("sidechain").contains("usage: sidechain"));
    }

    #[test]
    fn a_single_value_is_set_beside_the_knob() {
        for param in DynamicsParam::all() {
            let value = param.range().1;
            let line = format!("{} 2 {} {value}", param.owner(), param.word());
            assert_eq!(ok(&line), Command::Dynamics(1, param.change(value)));
        }
        assert_eq!(
            ok("COMPRESSOR spotify Ratio 4"),
            Command::Dynamics(2, DynamicsParam::CompRatio.change(4.0))
        );
        assert!(bad("gate A1 threshold -30").contains("gate threshold works on inputs only"));
        assert!(bad("comp B2 attack 5").contains("comp attack works on inputs only"));
        assert!(bad("gate 2 threshold low").contains("\"low\" is not a number"));
        assert!(bad("gate 9 threshold -30").contains("no input 9"));
        // A gate has no ratio: that word is part of a name then, which no input has.
        assert!(bad("gate 2 ratio 4").contains("2 ratio"));
        // An input that is called like a value keeps its knob.
        let inputs = ["Kick Attack", "Kick"];
        assert_eq!(
            parse("gate kick attack 3", &inputs, &BUSES, &NO_LABELS[..0]),
            Ok(Command::Gate(0, 3.0))
        );
    }

    #[test]
    fn a_ducker_is_set_by_its_key_and_its_settings() {
        assert_eq!(ok("duck 1 by 2"), Command::Duck(0, DuckChange::Key(2)));
        assert_eq!(
            ok("DUCK spotify BY analogue 1 + 2"),
            Command::Duck(2, DuckChange::Key(2))
        );
        assert_eq!(ok("duck cable off"), Command::Duck(0, DuckChange::Key(0)));
        assert_eq!(
            ok("duck 1 depth 18"),
            Command::Duck(0, DuckChange::Depth(18.0))
        );
        assert_eq!(
            ok("duck 3 Threshold -30"),
            Command::Duck(2, DuckChange::Threshold(-30.0))
        );
        assert_eq!(
            ok("duck 3 attack 20"),
            Command::Duck(2, DuckChange::Attack(20.0))
        );
        assert_eq!(ok("duck 3 hold 0"), Command::Duck(2, DuckChange::Hold(0.0)));
        assert_eq!(
            ok("duck 3 release 1500"),
            Command::Duck(2, DuckChange::Release(1500.0))
        );
        assert!(bad("duck A1 by 2").contains("not a bus"));
        assert!(bad("duck 1 by A1").contains("the key is an input"));
        assert!(bad("duck 1 by 9").contains("no input 9"));
        assert!(bad("duck 1 speed 3").contains("no setting of a ducker"));
        assert!(bad("duck 1 depth deep").contains("not a number"));
        assert!(bad("duck 1").contains("usage: duck"));
        assert!(bad("duck").contains("usage: duck"));
    }

    #[test]
    fn the_channel_strip_of_an_input_is_set_by_its_words() {
        assert_eq!(
            ok("polarity 2 on"),
            Command::Strip(1, StripChange::Polarity(true))
        );
        assert_eq!(
            ok("PHASE cable off"),
            Command::Strip(0, StripChange::Polarity(false))
        );
        assert_eq!(ok("hpf 2 80"), Command::Strip(1, StripChange::Hpf(80.0)));
        assert_eq!(
            ok("hpf 2 off"),
            Command::Strip(1, StripChange::Hpf(HPF_RANGE_HZ.0))
        );
        assert_eq!(
            ok("lpf 2 off"),
            Command::Strip(1, StripChange::Lpf(LPF_RANGE_HZ.1))
        );
        assert_eq!(
            ok("delay 1 12.5"),
            Command::Strip(0, StripChange::Delay(12.5))
        );
        assert_eq!(
            ok("width 1 mono"),
            Command::Strip(0, StripChange::Width(0.0))
        );
        assert_eq!(
            ok("width 1 150"),
            Command::Strip(0, StripChange::Width(150.0))
        );
        assert!(bad("hpf A1 80").contains("inputs only"));
        assert!(bad("polarity 2 maybe").contains("usage: polarity"));
        assert!(bad("delay 2 long").contains("not a number"));
        assert!(bad("width").contains("usage: width"));
    }

    #[test]
    fn dim_and_talkback_are_said_in_their_words() {
        assert_eq!(ok("dim A1 on"), Command::Dim(0, true));
        assert_eq!(ok("DIM b2 OFF"), Command::Dim(1, false));
        assert_eq!(ok("dim A1 12"), Command::DimLevel(0, 12.0));
        assert_eq!(ok("talkback 2 on"), Command::Talkback(1, true));
        assert_eq!(ok("talkback cable off"), Command::Talkback(0, false));
        assert_eq!(ok("talk on"), Command::Talk(true));
        assert_eq!(ok("TALK off"), Command::Talk(false));
        assert!(bad("dim 2 on").contains("buses only"));
        assert!(bad("dim A1 loud").contains("no level in dB"));
        assert!(bad("talkback A1 on").contains("inputs only"));
        assert!(bad("talkback 2 maybe").contains("usage: talkback"));
        assert!(bad("talk").contains("usage: talk"));
        assert!(bad("talk 2 on").contains("usage: talk"));
        assert_eq!(ok("pfl on"), Command::Pfl(true));
        assert_eq!(ok("PFL off"), Command::Pfl(false));
        assert!(bad("pfl maybe").contains("usage: pfl"));
        assert_eq!(ok("rate ask"), Command::OnNewRate(OnNewRate::Ask));
        assert_eq!(
            ok("RATE Accept a1"),
            Command::TakeRate(Target::Bus(0), true)
        );
        assert_eq!(
            ok("rate decline 1"),
            Command::TakeRate(Target::Input(0), false)
        );
        for wrong in ["rate", "rate 48000", "rate take 1"] {
            assert!(bad(wrong).contains("usage: rate"), "{wrong}");
        }
        // Without a target it is no setting either.
        assert!(bad("rate accept").contains("usage: rate"));
    }

    #[test]
    fn the_multiband_compressor_of_a_bus_is_set_by_band_and_split() {
        assert_eq!(
            ok("mb A1 low 4"),
            Command::Multiband(0, MultibandChange::Band(0, 4.0))
        );
        assert_eq!(
            ok("MULTIBAND b2 MID off"),
            Command::Multiband(1, MultibandChange::Band(1, 0.0))
        );
        assert_eq!(
            ok("mb A1 split low 150"),
            Command::Multiband(0, MultibandChange::LowSplit(150.0))
        );
        assert_eq!(
            ok("mb A1 split high 3000"),
            Command::Multiband(0, MultibandChange::HighSplit(3000.0))
        );
        assert!(bad("mb 2 low 4").contains("buses only"));
        assert!(bad("mb A1 top 4").contains("usage: mb"));
        assert!(bad("mb A1 low lots").contains("not a number"));
        assert!(bad("mb low 4").contains("usage: mb"));
    }

    #[test]
    fn automix_switches_an_input_and_weights_it() {
        assert_eq!(ok("automix 2 on"), Command::Automix(1, true));
        assert_eq!(ok("AUTOMIX cable OFF"), Command::Automix(0, false));
        assert_eq!(
            ok("automix Analogue 1 weight 6"),
            Command::AutomixWeight(1, 6.0)
        );
        assert!(bad("automix A1 on").contains("inputs only"));
        assert!(bad("automix 2 weight loud").contains("weight takes dB"));
        assert!(bad("automix 2").contains("usage: automix"));
    }

    #[test]
    fn monitor_switches_a_bus() {
        assert_eq!(ok("monitor B2 on"), Command::Monitor(1, true));
        assert_eq!(ok("MONITOR a1 OFF"), Command::Monitor(0, false));
        assert!(bad("monitor 2 on").contains("buses only"));
        assert!(bad("monitor A1").contains("usage: monitor"));
    }

    #[test]
    fn a_send_has_a_level_or_a_point() {
        assert_eq!(ok("send 2 B2 -6"), Command::Send(1, 1, -6.0, 0));
        assert_eq!(
            ok("send cable a1 -3 over 200"),
            Command::Send(0, 0, -3.0, 200)
        );
        assert_eq!(ok("send Analogue 1 b2 pre"), Command::SendPre(1, 1, true));
        assert_eq!(ok("SEND 3 A1 POST"), Command::SendPre(2, 0, false));
        assert!(bad("send 2").contains("usage: send"));
        assert!(bad("send 2 pre").contains("usage: send"));
    }

    #[test]
    fn parses_every_command() {
        assert_eq!(ok("gain A1 -6"), Command::Gain(Target::Bus(0), -6.0, 0));
        assert_eq!(ok("GAIN b2 +3.5"), Command::Gain(Target::Bus(1), 3.5, 0));
        assert_eq!(ok("gain 2 0"), Command::Gain(Target::Input(1), 0.0, 0));
        assert_eq!(ok("gain [3] -1"), Command::Gain(Target::Input(2), -1.0, 0));
        assert_eq!(
            ok("gain A1 -6 over 500"),
            Command::Gain(Target::Bus(0), -6.0, 500)
        );
        assert_eq!(
            ok("gain Analogue 1 -6 OVER 20"),
            Command::Gain(Target::Input(1), -6.0, 20)
        );
        assert_eq!(ok("pan 2 0.5 over 100"), Command::Pan(1, 0.5, 100));
        assert_eq!(ok("scene abend"), Command::Scene("abend".into()));
        assert_eq!(
            ok("SCENE  spät am  Abend "),
            Command::Scene("spät am  Abend".into())
        );
        assert_eq!(ok("scenes"), Command::Scenes);
        assert_eq!(
            ok("learn input/1/gain"),
            Command::Learn("input/1/gain".into())
        );
        assert_eq!(
            ok("LEARN scene/spät am Abend"),
            Command::Learn("scene/spät am Abend".into())
        );
        assert_eq!(
            ok("unlearn bus/A1/mute"),
            Command::Unlearn("bus/A1/mute".into())
        );
        assert_eq!(ok("mute cable"), Command::Mute(Target::Input(0), true));
        assert_eq!(
            ok("unmute Analogue 1"),
            Command::Mute(Target::Input(1), false)
        );
        assert_eq!(ok("solo cable"), Command::Solo(0, true));
        assert_eq!(ok("UNSOLO Analogue 1"), Command::Solo(1, false));
        assert_eq!(ok("pan spotify -0.5"), Command::Pan(2, -0.5, 0));
        assert_eq!(ok("route 2 B2"), Command::Route(1, 1, true));
        assert_eq!(ok("gate 2 3"), Command::Gate(1, 3.0));
        assert_eq!(ok("GATE cable 7.5"), Command::Gate(0, 7.5));
        assert_eq!(ok("gate Analogue 1 off"), Command::Gate(1, 0.0));
        assert_eq!(ok("comp 3 4"), Command::Comp(2, 4.0));
        assert_eq!(ok("compressor spotify OFF"), Command::Comp(2, 0.0));
        assert_eq!(
            ok("limit A1 off"),
            Command::Limit(0, LimitChange::Switch(false))
        );
        assert_eq!(
            ok("LIMIT b2 ON"),
            Command::Limit(1, LimitChange::Switch(true))
        );
        assert_eq!(
            ok("limit A1 -3.5"),
            Command::Limit(0, LimitChange::Ceiling(-3.5))
        );
        assert_eq!(
            ok("limit A1 look 2"),
            Command::Limit(0, LimitChange::Lookahead(2.0))
        );
        assert_eq!(
            ok("limit B2 lookahead 0"),
            Command::Limit(1, LimitChange::Lookahead(0.0))
        );
        assert_eq!(ok("eq A1 off"), Command::Eq(0, false));
        assert_eq!(ok("EQ b2 ON"), Command::Eq(1, true));
        assert_eq!(
            ok("eq A1 2 gain 6"),
            Command::EqBand(0, 1, BandChange::Gain(6.0))
        );
        assert_eq!(
            ok("eq b2 4 FREQ 12000"),
            Command::EqBand(1, 3, BandChange::Freq(12_000.0))
        );
        assert_eq!(
            ok("eq A1 1 q 1.4"),
            Command::EqBand(0, 0, BandChange::Q(1.4))
        );
        assert_eq!(
            ok("eq A1 1 kind Bell"),
            Command::EqBand(0, 0, BandChange::Kind(BandKind::Peak))
        );
        assert_eq!(ok("ROUTE Analogue 1 a1"), Command::Route(1, 0, true));
        assert_eq!(ok("unroute cable b2"), Command::Route(0, 1, false));
        assert_eq!(ok("show"), Command::Show);
        assert_eq!(
            ok("save  C:\\Profile\\mein  abend.toml "),
            Command::Save("C:\\Profile\\mein  abend.toml".into())
        );
        assert_eq!(ok("?"), Command::Help);
        assert_eq!(ok("q"), Command::Stop);
        assert_eq!(ok("   "), Command::Stop);
    }

    #[test]
    fn an_input_is_found_by_its_label_too() {
        let inputs = [
            search_name("CABLE Output", Some("Musik")),
            search_name("Analogue 1 + 2", Some("Mikro")),
            search_name("Spotify.exe", None),
        ];
        let (buses, labels) = (BUSES.map(str::to_owned), NO_LABELS.map(str::to_owned));
        let parsed = |line| parse(line, &inputs, &buses, &labels).expect(line);
        assert_eq!(parsed("mute mik"), Command::Mute(Target::Input(1), true));
        assert_eq!(parsed("mute cable"), Command::Mute(Target::Input(0), true));
        assert_eq!(
            parsed("mute spotify"),
            Command::Mute(Target::Input(2), true)
        );
    }

    const LABELS: [&str; 2] = ["Grosse Boxen", "Kopfhoerer"];

    #[test]
    fn a_bus_is_found_by_its_label_too() {
        let parsed = |line| parse(line, &INPUTS, &BUSES, &LABELS).expect(line);
        assert_eq!(parsed("mute boxen"), Command::Mute(Target::Bus(0), true));
        assert_eq!(
            parsed("gain Grosse Boxen -6 over 100"),
            Command::Gain(Target::Bus(0), -6.0, 100)
        );
        assert_eq!(parsed("mute KOPF"), Command::Mute(Target::Bus(1), true));
        // The name of a bus and what was found before stay what they were.
        assert_eq!(parsed("mute b2"), Command::Mute(Target::Bus(1), true));
        assert_eq!(parsed("mute cable"), Command::Mute(Target::Input(0), true));
        assert_eq!(parsed("route 1 boxen"), Command::Route(0, 0, true));
        assert_eq!(
            parsed("unroute 2 Grosse Boxen"),
            Command::Route(1, 0, false)
        );
        assert_eq!(parsed("route Analogue 1 kopf"), Command::Route(1, 1, true));
    }

    #[test]
    fn what_fits_more_than_one_is_refused() {
        let inputs = ["CABLE Output", "Boxen Links", "Boxen Rechts"];
        let labels = ["Grosse Boxen", "Kleine Boxen"];
        let wrong = |line, inputs: &[&str], labels: &[&str]| {
            parse(line, inputs, &BUSES, labels).expect_err(line).0
        };
        let both = wrong("mute links", &inputs, &["Links", ""]);
        assert!(both.contains("input 2 and bus A1"), "{both}");
        let buses = wrong("mute boxen", &INPUTS, &labels);
        assert!(
            buses.contains("several buses: Grosse Boxen, Kleine Boxen"),
            "{buses}"
        );
        let many = wrong("mute boxen", &inputs, &["Boxen", ""]);
        assert!(
            many.contains("several inputs (Boxen Links, Boxen Rechts) and bus A1"),
            "{many}"
        );
        let route = wrong("route 1 boxen", &INPUTS, &labels);
        assert!(route.contains("several buses"), "{route}");
        // "a b c": input "a" with the bus "b c", or input "a b" with the bus "c".
        let ways = wrong("route a b c", &["a", "a b"], &["b c", "c"]);
        assert!(ways.contains("several ways"), "{ways}");
        // The same input and bus in two readings is one meaning.
        assert_eq!(
            parse("route a b c", &["a b"], &BUSES, &["b c", ""]),
            Ok(Command::Route(0, 0, true))
        );
    }

    #[test]
    fn the_word_over_can_be_a_name() {
        let inputs = ["over", "game over 2", "Analogue"];
        let parsed = |line| parse(line, &inputs, &BUSES, &NO_LABELS).expect(line);
        assert_eq!(
            parsed("gain over 3"),
            Command::Gain(Target::Input(0), 3.0, 0)
        );
        assert_eq!(
            parsed("gain over 3 over 100"),
            Command::Gain(Target::Input(0), 3.0, 100)
        );
        // No value before `over`: not a ramp, but the end of a name and a number.
        assert_eq!(
            parsed("gain game over 2 -6"),
            Command::Gain(Target::Input(1), -6.0, 0)
        );
    }

    #[test]
    fn names_what_is_wrong() {
        assert!(bad("louder A1").contains("unknown command \"louder\""));
        assert!(bad("gain A1").contains("usage: gain"));
        assert!(bad("gain A1 laut").contains("\"laut\" is not a number"));
        assert!(bad("gain A1 inf").contains("not a number"));
        assert!(bad("gain A1 -6 over").contains("not a number"));
        assert!(bad("gain A1 -6 over bald").contains("\"bald\" is no time"));
        assert!(bad("gain A1 -6 over -5").contains("\"-5\" is no time"));
        assert!(bad("pan 1 0 over 1.5").contains("\"1.5\" is no time"));
        assert!(bad("scene").contains("scene needs a name"));
        assert!(bad("learn").contains("which address"));
        assert!(bad("unlearn").contains("which address"));
        assert!(bad("scenes abend").contains("too much"));
        assert!(bad("gain 4 0").contains("no input 4; inputs are 1 to 3"));
        assert!(bad("mute 0").contains("no input 0"));
        assert!(bad("mute vlc").contains("no input or bus matches \"vlc\""));
        assert!(bad("mute a").contains("several inputs"));
        assert!(bad("mute").contains("which input or bus"));
        assert!(bad("pan A1 0").contains("inputs only"));
        assert!(bad("gate A1 3").contains("gate works on inputs only"));
        assert_eq!(ok("eq 2 off"), Command::InputEq(1, false));
        assert_eq!(
            ok("eq cable 3 gain -4.5"),
            Command::InputEqBand(0, 2, BandChange::Gain(-4.5))
        );
        assert_eq!(ok("eq 2 pre"), Command::InputEqPre(1, true));
        assert_eq!(ok("EQ 2 POST"), Command::InputEqPre(1, false));
        assert!(bad("eq A1 pre").contains("inputs only"));
        assert_eq!(
            ok("limit 2 on"),
            Command::InputLimit(1, LimitChange::Switch(true))
        );
        assert_eq!(
            ok("limit 2 -6"),
            Command::InputLimit(1, LimitChange::Ceiling(-6.0))
        );
        assert!(bad("limit 2 look 1").contains("no lookahead"));
        assert!(bad("eq A1").contains("usage: eq <bus or input> on|off"));
        assert!(bad("eq off").contains("usage: eq <bus or input> on|off"));
        assert!(bad("eq A1 2 gain").contains("usage: eq"));
        assert!(bad("eq A1 5 gain 3").contains("no band 5; bands are 1 to 4"));
        assert!(bad("eq A1 0 gain 3").contains("no band 0"));
        assert!(bad("eq A1 2 gain laut").contains("\"laut\" is no gain in dB"));
        assert!(bad("eq A1 2 slope 3").contains("\"slope\" is no setting of a band"));
        assert!(bad("eq A1 2 kind notch").contains("kinds are low, bell and high"));
        assert!(bad("eq Z9 2 gain 3").contains("no input or bus matches"));
        // comp on a bus is its bus compressor (comp_on_a_bus_is_its_bus_compressor).
        assert!(bad("gate 2").contains("usage: gate <input> <0..10|off>"));
        assert!(bad("comp off").contains("usage: comp <input> <0..10|off>"));
        assert!(bad("comp 2 viel").contains("\"viel\" is not a number"));
        assert!(bad("solo A1").contains("solo works on inputs only"));
        assert!(bad("unsolo").contains("which input or bus"));
        assert!(bad("route").contains("usage: route"));
        assert!(bad("route 1").contains("usage: route"));
        assert!(bad("route 1 C3").contains("no bus \"C3\""));
        assert!(bad("route A1 B2").contains("only an input"));
        assert!(bad("unroute vlc A1").contains("no input or bus matches \"vlc\""));
        assert!(bad("show me").contains("too much"));
        assert!(bad("save").contains("file name"));
    }
}
