//! The audio devices of pult: lists them and runs a route, inputs mixed onto one or more
//! buses (each an output device), on the system's default host (WASAPI shared mode on
//! Windows).
//!
//! Every stream uses its device's own shared-mode format. An input routed to several buses
//! pushes each capture into one ring per bus, since every output runs on its own clock. The
//! device callbacks only move samples through the rings and mixers of `pult-core`;
//! `assert_no_alloc` guards them, so a debug build with the checking allocator aborts on
//! any allocation inside a callback.
//!
//! A device that disappears while a route runs (unplugged, disabled) does not end the
//! route: [`Running::supervise`] takes its stream out, the others play on, and the device
//! is opened again on the same rings once it is back (see `slot`).
//!
//! An input can also be the sound of one program (process loopback, see `process`); the
//! Windows calls for that live in `ffi`; it and `ffi_unix` are the only modules with `unsafe` code.

mod alarm;
mod convert;
mod desk;
#[cfg(windows)]
#[allow(unsafe_code)]
mod ffi;
#[cfg(unix)]
#[allow(unsafe_code)]
mod ffi_unix;
mod live;
mod newrate;
mod offline;
mod presence;
mod process;
pub mod profile;
mod record;
mod recorder;
mod roundtrip;
#[cfg(not(windows))]
pub mod session;
mod slot;

use std::fmt;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

use assert_no_alloc::assert_no_alloc;
use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
use cpal::{Device, SupportedStreamConfig};
use pult_core::EQ_BANDS;
use pult_core::busmix::MixMode;
use pult_core::control::Target;
use pult_core::eq::BandChange;
use pult_core::limiter::LimitSettings;
use pult_core::newrate::{Format, OnNewRate, RateQuestion, difference};
use pult_core::vca::effective_gain_db;
use pult_core::{
    AutomixGroup, Band, BusHandle, Counter, DriftControl, InputConfig, InputControls, InputDesk,
    InputStage, InputStats, Mixer, MixerInput, SelectError, Sine, connect_with, db_to_linear,
    ramp::Glide, select,
};

pub use desk::EngineDesk;
pub use offline::Offline;
pub use presence::{APP_INSTANCE, Presence};
use process::PROCESS_CHANNELS;
pub use process::program_names;
pub use record::{LOOPBACK_PREFIX, Recording, record};
pub use roundtrip::{RoundTrip, RoundTripSpec, SHORTEST_GAP_MS, roundtrip};
use slot::{Feed, Health, InputFeed, Probe, Slot, Source, Verdict, fault_recorder};

/// Whether this process has the rights of an administrator (`pult install` refuses them).
#[cfg(windows)]
#[must_use]
pub fn elevated() -> bool {
    ffi::elevated()
}

/// Weight of one resampler chunk in the drift control's level average: with 10 ms callbacks
/// the average spans about 1.3 s, long enough to flatten the block jitter of virtual cables.
const DRIFT_SMOOTHING: f64 = 1.0 / 128.0;

/// Seconds after each priming in which the drift control measures the start-up offset of
/// an input and then skips it once, instead of leaving it to the resampler's slow steering.
const SETTLE_SECONDS: usize = 2;

/// Which side of a route a device is on, or that a program is captured.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Role {
    /// A capture device (microphone, line in, the output side of a virtual cable).
    Input,
    /// A playback device (interface outputs, speakers, headphones).
    Output,
    /// A program whose sound is captured (process loopback).
    Process,
}

impl fmt::Display for Role {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::Input => "input",
            Self::Output => "output",
            Self::Process => "program",
        })
    }
}

/// Why listing devices or starting a route failed.
#[derive(Debug)]
pub enum Error {
    /// The audio system refused an operation.
    Audio {
        /// What pult was doing.
        context: String,
        /// The audio system's error.
        source: cpal::Error,
    },
    /// The device name did not pick exactly one device.
    Select {
        /// Input or output.
        role: Role,
        /// Why not.
        source: SelectError,
    },
    /// The route itself is inconsistent (no input, no bus, a route to a missing bus, one
    /// device on two buses).
    InvalidRoute(String),
    /// The device's format is no PCM pult can mix (DSD, say).
    UnsupportedFormat {
        /// The device.
        device: String,
        /// Its format.
        format: String,
    },
    /// A device came back at another sample rate than its buffers and resamplers were made
    /// for.
    RateChanged {
        /// The device.
        device: String,
        /// Its rate now, in Hz.
        rate: u32,
        /// Its rate when the route started, in Hz.
        expected: u32,
    },
    /// An input device came back with another channel count than its rings were made for.
    LayoutChanged {
        /// The device.
        device: String,
        /// Its channels now.
        channels: usize,
        /// Its channels when the route started.
        expected: usize,
    },
    /// A device came back in another format, and the route asks before it takes it.
    NewFormat {
        /// The device.
        device: String,
        /// What its buffers were made for.
        was: Format,
        /// What it is now.
        now: Format,
    },
    /// A lost stream did not give its rings back, so the device cannot be opened again.
    Stranded {
        /// The device.
        device: String,
    },
    /// Listing programs or capturing one failed.
    Process {
        /// What pult was doing.
        context: String,
        /// The system's message.
        message: String,
    },
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Audio { context, source } => write!(f, "{context}: {source}"),
            Self::Select {
                role: Role::Process,
                source,
            } => match source {
                SelectError::NotFound { wanted } => {
                    write!(
                        f,
                        "no running program matches \"{wanted}\" (see `pult programs`)"
                    )
                }
                SelectError::Ambiguous { wanted, candidates } => write!(
                    f,
                    "\"{wanted}\" matches several programs: {}",
                    candidates.join(", ")
                ),
            },
            Self::Select { role, source } => write!(f, "{role} device: {source}"),
            Self::InvalidRoute(why) => f.write_str(why),
            Self::UnsupportedFormat { device, format } => write!(
                f,
                "{device} uses the sample format {format}, which pult cannot mix"
            ),
            Self::RateChanged {
                device,
                rate,
                expected,
            } => write!(
                f,
                "{device} came back at {rate} Hz instead of {expected} Hz; set it back (Sound \
                 settings, device properties, Advanced, default format) or restart pult to use it"
            ),
            Self::LayoutChanged {
                device,
                channels,
                expected,
            } => write!(
                f,
                "{device} came back with {channels} channels instead of {expected}; set it \
                 back, or let it play on: rate rebuild"
            ),
            Self::NewFormat { device, was, now } => {
                write!(f, "{device} came back at {}", difference(*now, *was))
            }
            Self::Stranded { device } => write!(
                f,
                "{device}: its stream did not hand back its buffers; restart pult to use it"
            ),
            Self::Process { context, message } => write!(f, "{context}: {message}"),
        }
    }
}

impl std::error::Error for Error {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Self::Audio { source, .. } => Some(source),
            Self::Select { source, .. } => Some(source),
            _ => None,
        }
    }
}

fn audio(context: impl Into<String>) -> impl FnOnce(cpal::Error) -> Error {
    let context = context.into();
    move |source| Error::Audio { context, source }
}

/// One device as the audio system presents it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DeviceInfo {
    /// The name to pass to `--from` or `--to`.
    pub name: String,
    /// Channels of the shared-mode format.
    pub channels: u16,
    /// Sample rate of the shared-mode format, in Hz.
    pub sample_rate: u32,
    /// Sample format of the shared-mode format.
    pub sample_format: String,
    /// Whether this is the system's default device for its role.
    pub is_default: bool,
    /// What its shared-mode engine offers; `None` where Windows does not tell (before
    /// Windows 10, or a device gone while listing) and on other systems.
    pub period: Option<EnginePeriod>,
}

/// The periods the shared-mode audio engine of a device offers (`IAudioClient3`), in frames
/// at `rate`: how often it wakes by default, and the range a client may ask for in steps of
/// `fundamental`. Every pult route runs at the default today.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct EnginePeriod {
    /// The engine's rate in Hz (that of its mix format).
    pub rate: u32,
    /// The period of a client that asks for none.
    pub default: u32,
    /// The step between the periods a client may ask for.
    pub fundamental: u32,
    /// The shortest period.
    pub min: u32,
    /// The longest period.
    pub max: u32,
}

impl EnginePeriod {
    /// `frames` at the engine's rate, in milliseconds; 0 for a rate of 0.
    #[must_use]
    pub fn ms(&self, frames: u32) -> f64 {
        if self.rate == 0 {
            return 0.0;
        }
        f64::from(frames) * 1000.0 / f64::from(self.rate)
    }
}

/// All input and output devices.
#[derive(Debug, Clone, Default)]
pub struct Devices {
    /// Capture devices.
    pub inputs: Vec<DeviceInfo>,
    /// Playback devices.
    pub outputs: Vec<DeviceInfo>,
}

/// Lists the devices of the default host. A device whose format cannot be read (unplugged
/// while listing) is left out.
///
/// # Errors
///
/// [`Error::Audio`] when the host cannot enumerate devices.
pub fn list_devices() -> Result<Devices, Error> {
    let host = cpal::default_host();
    let default_in = host.default_input_device().and_then(|d| d.id().ok());
    let default_out = host.default_output_device().and_then(|d| d.id().ok());
    // The endpoint of each device listed, inputs first, for the engine periods below.
    let mut endpoints: Vec<Option<String>> = Vec::new();
    let mut describe =
        |device: &Device, config: SupportedStreamConfig, default: Option<cpal::DeviceId>| {
            let id = device.id().ok();
            endpoints.push(id.as_ref().map(|id| id.id().to_owned()));
            DeviceInfo {
                name: device.to_string(),
                channels: config.channels(),
                sample_rate: config.sample_rate(),
                sample_format: config.sample_format().to_string(),
                is_default: default.is_some() && id == default,
                period: None,
            }
        };
    let mut inputs: Vec<DeviceInfo> = host
        .input_devices()
        .map_err(audio("listing input devices"))?
        .filter_map(|d| {
            let config = d.default_input_config().ok()?;
            Some(describe(&d, config, default_in.clone()))
        })
        .collect();
    let mut outputs: Vec<DeviceInfo> = host
        .output_devices()
        .map_err(audio("listing output devices"))?
        .filter_map(|d| {
            let config = d.default_output_config().ok()?;
            Some(describe(&d, config, default_out.clone()))
        })
        .collect();
    #[cfg(windows)]
    {
        let periods = ffi::engine_periods(&endpoints);
        for (info, period) in inputs.iter_mut().chain(outputs.iter_mut()).zip(periods) {
            info.period = period;
        }
    }
    #[cfg(not(windows))]
    let _ = (&mut inputs, &mut outputs, endpoints);
    Ok(Devices { inputs, outputs })
}

/// What an input captures.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum InputKind {
    /// A capture device.
    #[default]
    Device,
    /// The sound of a program and its child processes (process loopback).
    Process,
}

/// One input (channel strip) of a route.
#[allow(clippy::struct_excessive_bools)] // The switches of an input, each on its own.
#[derive(Debug, Clone, PartialEq)]
pub struct InputSpec {
    /// Device name or program (executable) name, or a unique part of it.
    pub device: String,
    /// Whether `device` names a device or a program.
    pub kind: InputKind,
    /// What an interface calls it instead of the device's name.
    pub label: Option<String>,
    /// Its buffering in milliseconds, where it differs from [`RouteSpec::latency_ms`].
    pub latency_ms: Option<u32>,
    /// Gain in dB.
    pub gain_db: f32,
    /// -1 (left) to 1 (right).
    pub pan: f32,
    /// The own values of its gate and compressor, where one was set beside the knob.
    pub own: pult_core::own_values::OwnDynamics,
    /// Its gate as one knob, 0 (off) to 10.
    pub gate: f32,
    /// Its compressor as one knob, 0 (off) to 10.
    pub comp: f32,
    /// Starts muted.
    pub muted: bool,
    /// Recall safe: a scene leaves it alone.
    pub recall_safe: bool,
    /// In the automix group of the route: of the inputs that are, the ones spoken into are open
    /// and the sum stays as loud as one ([`pult_core::automix`]).
    pub automix: bool,
    /// Its priority in the automixer in dB, -12 to 12 (0: none).
    pub automix_weight_db: f32,
    /// The sends that differ from the default (0 dB, after the fader), one per bus at most.
    pub sends: Vec<SendSpec>,
    /// Its channel strip: polarity, filters, delay, width; neutral at first.
    pub strip: pult_core::strip::StripSettings,
    /// A talkback microphone: silent until someone talks ([`Running::talk`]).
    pub talkback: bool,
    /// Whether its equalizer is on; on and flat at first.
    pub eq_on: bool,
    /// The bands of its equalizer.
    pub eq: [pult_core::Band; pult_core::EQ_BANDS],
    /// Its equalizer comes before gate and compressor instead of after them.
    pub eq_pre: bool,
    /// Whether its limiter is on; off at first. It has no lookahead.
    pub limit_on: bool,
    /// The ceiling of its limiter in dB.
    pub limit_db: f32,
    /// Its ducker ([`pult_core::duck`]): the input that turns it down, how far and how fast; off
    /// at first.
    pub duck: pult_core::duck::DuckSettings,
    /// Its sidechain ([`pult_core::sidechain`]): what its gate and compressor listen to;
    /// themselves at first.
    pub sidechain: pult_core::sidechain::SidechainSettings,
    /// Its de-esser ([`pult_core::deess`]): the band of its sibilants goes down above a level;
    /// off at first.
    pub deess: pult_core::deess::DeessSettings,
    /// The buses it feeds, as indices into [`RouteSpec::buses`].
    pub buses: Vec<usize>,
}

/// The send of an input to one bus: the level of that crossing.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct SendSpec {
    /// Index into [`RouteSpec::buses`].
    pub bus: usize,
    /// Level in dB.
    pub gain_db: f32,
    /// Taken before the input's fader.
    pub pre: bool,
}

impl SendSpec {
    /// Whether it is the default a crossing has without an entry.
    #[must_use]
    pub fn is_default(&self) -> bool {
        self.gain_db == 0.0 && !self.pre
    }
}

impl InputSpec {
    /// The send to bus `bus`: its entry, or the default (0 dB, after the fader).
    #[must_use]
    pub fn send(&self, bus: usize) -> SendSpec {
        self.sends
            .iter()
            .find(|send| send.bus == bus)
            .copied()
            .unwrap_or(SendSpec {
                bus,
                gain_db: 0.0,
                pre: false,
            })
    }

    /// Sets the send to bus `bus`; an entry that is the default again is dropped.
    pub fn set_send(&mut self, send: SendSpec) {
        self.sends.retain(|s| s.bus != send.bus);
        if !send.is_default() {
            self.sends.push(send);
            self.sends.sort_by_key(|s| s.bus);
        }
    }

    /// An input at `gain_db`, centred, unmuted, without gate or compressor, feeding `buses`.
    #[must_use]
    pub fn new(device: impl Into<String>, gain_db: f32, buses: Vec<usize>) -> Self {
        Self {
            device: device.into(),
            kind: InputKind::Device,
            label: None,
            latency_ms: None,
            gain_db,
            pan: 0.0,
            own: pult_core::own_values::OwnDynamics::default(),
            gate: 0.0,
            comp: 0.0,
            muted: false,
            recall_safe: false,
            automix: false,
            automix_weight_db: 0.0,
            sends: Vec::new(),
            strip: pult_core::strip::StripSettings::default(),
            talkback: false,
            eq_on: true,
            eq: pult_core::Band::all_flat(),
            eq_pre: false,
            limit_on: pult_core::limiter::LimitSettings::INPUT.on,
            limit_db: pult_core::limiter::LimitSettings::INPUT.ceiling_db,
            duck: pult_core::duck::DuckSettings::default(),
            sidechain: pult_core::sidechain::SidechainSettings::default(),
            deess: pult_core::deess::DeessSettings::default(),
            buses,
        }
    }
}

/// One bus of a route: a mix played on one output device.
#[derive(Debug, Clone, PartialEq)]
#[allow(clippy::struct_excessive_bools)] // Switches of a console, each on its own.
pub struct BusSpec {
    /// Short name shown in the status line and the log (`A1`).
    pub name: String,
    /// Output device name, or a unique part of it.
    pub device: String,
    /// The output it plays on while `device` is gone, or a unique part of its name.
    pub backup: Option<String>,
    /// What an interface calls it instead of its short name.
    pub label: Option<String>,
    /// Gain of the mix in dB.
    pub gain_db: f32,
    /// Starts muted.
    pub muted: bool,
    /// Recall safe: a scene leaves it alone.
    pub recall_safe: bool,
    /// Whether its equalizer is switched on; off, the bands keep their settings.
    pub eq_on: bool,
    /// The bands of its equalizer.
    pub eq: [Band; EQ_BANDS],
    /// Its limiter; switched off, it keeps its settings.
    pub limit: LimitSettings,
    /// A monitor bus: solo acts on it, and, while the route has one, only on such buses.
    pub monitor: bool,
    /// A mix-minus (N-1) bus: the input it is for (index into [`RouteSpec::inputs`]) never goes
    /// into its sum, so a caller hears everything but their own voice.
    pub minus: Option<usize>,
    /// Its bus compressor as one knob, 0 (off) to 10.
    pub comp: f32,
    /// The mix of its compressor in percent, 0 (dry) to 100 (all compressed).
    pub comp_mix: f32,
    /// The corner of the sidechain high-pass of its compressor in Hz.
    pub comp_hpf_hz: f32,
    /// What it does with its two sides, behind the multiband compressor and before the fader.
    pub mix: MixMode,
    /// Its multiband compressor, behind the bus compressor; off at first.
    pub multiband: pult_core::multiband::MultibandSettings,
    /// How far its dim switch (and, on a monitor bus, talking) turns it down, in dB.
    pub dim_db: f32,
    /// Its delay in milliseconds, behind the limiter.
    pub delay_ms: f32,
}

impl BusSpec {
    /// A bus at 0 dB, unmuted, its equalizer on and flat, its limiter on.
    #[must_use]
    pub fn new(name: impl Into<String>, device: impl Into<String>) -> Self {
        Self {
            name: name.into(),
            device: device.into(),
            backup: None,
            label: None,
            gain_db: 0.0,
            muted: false,
            recall_safe: false,
            eq_on: true,
            eq: Band::all_flat(),
            limit: LimitSettings::default(),
            monitor: false,
            minus: None,
            comp: 0.0,
            comp_mix: 100.0,
            comp_hpf_hz: pult_core::buscomp::HPF_HZ.0,
            mix: MixMode::Stereo,
            multiband: pult_core::multiband::MultibandSettings::default(),
            dim_db: pult_core::view::DEFAULT_DIM_DB,
            delay_ms: 0.0,
        }
    }
}

/// What a scene changes of one input; what it does not name stays as it is.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct SceneInput {
    /// Index into [`RouteSpec::inputs`].
    pub input: usize,
    /// Gain in dB.
    pub gain_db: Option<f32>,
    /// -1 (left) to 1 (right).
    pub pan: Option<f32>,
    /// Muted.
    pub muted: Option<bool>,
    /// The buses it feeds from now on, as indices into [`RouteSpec::buses`].
    pub buses: Option<Vec<usize>>,
    /// Its gate as one knob. Goes along its own times, not the scene's.
    pub gate: Option<f32>,
    /// Its compressor as one knob. Goes along its own times, not the scene's.
    pub comp: Option<f32>,
    /// The own values it gives gate and compressor beside their knobs; a part it gives some has
    /// its knob where the scene names it, else at 0.
    pub own: pult_core::own_values::OwnDynamics,
    /// Takes it into the automixer or out of it.
    pub automix: Option<bool>,
    /// The sends it sets; the crossings it does not name stay as they are.
    pub sends: Vec<SendSpec>,
}

/// What a scene changes of one bus; what it does not name stays as it is.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct SceneBus {
    /// Index into [`RouteSpec::buses`].
    pub bus: usize,
    /// Gain in dB.
    pub gain_db: Option<f32>,
    /// Muted.
    pub muted: Option<bool>,
    /// The switch of its equalizer.
    pub eq_on: Option<bool>,
    /// What it does with its two sides. It glides at its own pace, not the scene's.
    pub mix: Option<MixMode>,
    /// Settings of the bands of its equalizer, each with its band from 0. They glide at their own
    /// pace, not the scene's.
    pub eq: Vec<(usize, BandChange)>,
}

/// What a scene changes of one VCA.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct SceneVca {
    /// Index into [`RouteSpec::vcas`].
    pub vca: usize,
    /// Its fader in dB.
    pub gain_db: Option<f32>,
    /// Muted.
    pub muted: Option<bool>,
}

/// A named state of the mixer. It changes values only and opens no device, so it never
/// interrupts the sound.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct SceneSpec {
    /// What it is called; unique in a route, ignoring case.
    pub name: String,
    /// Milliseconds the change takes.
    pub blend_ms: u32,
    /// What changes on the inputs.
    pub inputs: Vec<SceneInput>,
    /// What changes on the buses.
    pub buses: Vec<SceneBus>,
    /// What changes on the VCAs.
    pub vcas: Vec<SceneVca>,
}

/// A VCA group: a fader and a mute over its members, which keep their own ([`pult_core::vca`]).
#[derive(Debug, Clone, PartialEq)]
pub struct VcaSpec {
    /// Its name, unique whatever the case.
    pub name: String,
    /// The inputs in it, by index.
    pub inputs: Vec<usize>,
    /// The buses in it, by index.
    pub buses: Vec<usize>,
    /// Its fader in dB, which its members play louder or quieter by.
    pub gain_db: f32,
    /// Muted: its members are silent.
    pub muted: bool,
    /// Recall safe: a scene leaves it alone.
    pub recall_safe: bool,
}

/// What to route: inputs, buses and which input feeds which bus.
#[derive(Debug, Clone, PartialEq)]
pub struct RouteSpec {
    /// The inputs.
    pub inputs: Vec<InputSpec>,
    /// The buses, each at its own device's sample rate.
    pub buses: Vec<BusSpec>,
    /// Buffering per input in milliseconds, for every input without its own
    /// ([`InputSpec::latency_ms`]); more is safer against dropouts, less is faster.
    pub latency_ms: u32,
    /// The scenes it can change to.
    pub scenes: Vec<SceneSpec>,
    /// Solo on a monitor bus listens before the fader (PFL) instead of after it (AFL).
    pub pfl: bool,
    /// What happens with a device that comes back at another rate, or an input with other
    /// channels.
    pub on_new_rate: OnNewRate,
    /// The VCA groups over its inputs and buses.
    pub vcas: Vec<VcaSpec>,
    /// The folder recordings go to, as a full path; `None` for `pult` in the user's music.
    pub record_dir: Option<String>,
}

impl RouteSpec {
    /// The gain input `index` plays at in dB: its own fader with its VCAs.
    #[must_use]
    pub fn input_gain_db(&self, index: usize) -> f32 {
        let vcas = self.vcas.iter().filter(|vca| vca.inputs.contains(&index));
        effective_gain_db(self.inputs[index].gain_db, vcas.map(|vca| vca.gain_db))
    }

    /// The gain bus `index` plays at in dB: its own fader with its VCAs, dim not counted.
    #[must_use]
    pub fn bus_gain_db(&self, index: usize) -> f32 {
        let vcas = self.vcas.iter().filter(|vca| vca.buses.contains(&index));
        effective_gain_db(self.buses[index].gain_db, vcas.map(|vca| vca.gain_db))
    }

    /// The names of the muted VCAs that silence `target`, whatever its own mute says.
    #[must_use]
    pub fn muted_by(&self, target: Target) -> Vec<&str> {
        self.vcas
            .iter()
            .filter(|vca| {
                vca.muted
                    && match target {
                        Target::Input(index) => vca.inputs.contains(&index),
                        Target::Bus(index) => vca.buses.contains(&index),
                    }
            })
            .map(|vca| vca.name.as_str())
            .collect()
    }

    /// Whether `target` is muted, by itself or by a VCA. Talkback is not counted.
    #[must_use]
    pub fn is_muted(&self, target: Target) -> bool {
        let own = match target {
            Target::Input(index) => self.inputs[index].muted,
            Target::Bus(index) => self.buses[index].muted,
        };
        own || !self.muted_by(target).is_empty()
    }

    /// Whether `scene` names only what this route has, with values in their ranges.
    fn scene_fits(&self, scene: &SceneSpec) -> bool {
        scene.inputs.iter().all(|change| {
            change.input < self.inputs.len()
                && change.buses.as_ref().is_none_or(|buses| {
                    !buses.is_empty() && buses.iter().all(|&bus| bus < self.buses.len())
                })
                && [change.gate, change.comp]
                    .into_iter()
                    .flatten()
                    .all(|amount| pult_core::view::check_amount("", amount).is_ok())
                && change.own.checked().is_ok()
        }) && scene
            .buses
            .iter()
            .all(|change| change.bus < self.buses.len() && scene_bands_fit(&change.eq))
            && scene.vcas.iter().all(|change| {
                change.vca < self.vcas.len()
                    && (change.gain_db).is_none_or(|db| profile::GAIN_DB.contains(&db))
            })
    }

    /// Why the VCA at `index` does not fit this route, if it does not.
    pub(crate) fn vca_problem(&self, index: usize) -> Option<String> {
        let vca = &self.vcas[index];
        let folded = pult_core::vca::folded(&vca.name);
        if folded.is_empty() {
            return Some("a vca needs a name".to_owned());
        }
        let name = &vca.name;
        if name.chars().any(char::is_control) {
            return Some(format!("vca {name:?}: its name must be one line of text"));
        }
        let before = &self.vcas[..index];
        if before
            .iter()
            .any(|other| pult_core::vca::folded(&other.name) == folded)
        {
            return Some(format!("vca \"{name}\" is defined twice"));
        }
        if !profile::GAIN_DB.contains(&vca.gain_db) {
            return Some(format!(
                "vca \"{name}\": gain_db must be {} to {}, not {}",
                profile::GAIN_DB.start(),
                profile::GAIN_DB.end(),
                vca.gain_db
            ));
        }
        if vca.inputs.is_empty() && vca.buses.is_empty() {
            return Some(format!(
                "vca \"{name}\" has no members; name some in inputs or buses"
            ));
        }
        for (members, there, what) in [
            (&vca.inputs, self.inputs.len(), "input"),
            (&vca.buses, self.buses.len(), "bus"),
        ] {
            for (place, &member) in members.iter().enumerate() {
                if member >= there {
                    return Some(format!("vca \"{name}\": there is no {what} {}", member + 1));
                }
                if members[..place].contains(&member) {
                    return Some(format!(
                        "vca \"{name}\" names {what} {} twice",
                        if what == "bus" {
                            self.buses[member].name.clone()
                        } else {
                            (member + 1).to_string()
                        }
                    ));
                }
            }
        }
        None
    }

    /// Checks what does not need a device: at least one input and one bus, every input
    /// routed to existing buses, each at most once, and scenes that name only what is there.
    ///
    /// # Errors
    ///
    /// [`Error::InvalidRoute`] naming the first problem.
    pub fn validate(&self) -> Result<(), Error> {
        let invalid = |why: String| Err(Error::InvalidRoute(why));
        if self.inputs.is_empty() {
            return invalid("a route needs at least one input".into());
        }
        if self.buses.is_empty() {
            return invalid("a route needs at least one bus (output)".into());
        }
        for (index, input) in self.inputs.iter().enumerate() {
            if input.buses.is_empty() {
                return invalid(format!("input \"{}\" feeds no bus", input.device));
            }
            let duck = input
                .duck
                .checked()
                .and_then(|duck| pult_core::duck::check_key(index, duck.key, self.inputs.len()));
            if let Err(why) = duck {
                return invalid(format!("input \"{}\": {why}", input.device));
            }
            let sidechain = input.sidechain.checked().and_then(|sidechain| {
                pult_core::sidechain::check_key(index, sidechain.key, self.inputs.len())
            });
            if let Err(why) = sidechain {
                return invalid(format!("input \"{}\": {why}", input.device));
            }
            if let Err(why) = input.own.checked() {
                return invalid(format!("input \"{}\": {why}", input.device));
            }
            if let Err(why) = input.deess.checked() {
                return invalid(format!("input \"{}\": {why}", input.device));
            }
            for (what, amount) in [("gate", input.gate), ("comp", input.comp)] {
                if let Err(why) = pult_core::view::check_amount(what, amount) {
                    return invalid(format!("input \"{}\": {why}", input.device));
                }
            }
            for (i, &bus) in input.buses.iter().enumerate() {
                if bus >= self.buses.len() {
                    return invalid(format!(
                        "input \"{}\" feeds bus {}, but there are only {}",
                        input.device,
                        bus + 1,
                        self.buses.len()
                    ));
                }
                if input.buses[..i].contains(&bus) {
                    return invalid(format!(
                        "input \"{}\" feeds bus {} twice",
                        input.device, self.buses[bus].name
                    ));
                }
            }
        }
        for bus in &self.buses {
            if let Some(backup) = &bus.backup {
                if backup.trim().is_empty() {
                    return invalid(format!("bus {}: backup must not be empty", bus.name));
                }
                if let Some(other) = self
                    .buses
                    .iter()
                    .find(|other| other.device.eq_ignore_ascii_case(backup))
                {
                    return invalid(format!(
                        "bus {}: its backup \"{backup}\" is the device of bus {}",
                        bus.name, other.name
                    ));
                }
            }
            for change in bus.limit.levels() {
                if let Err(why) = change.checked() {
                    return invalid(format!("bus {}: {why}", bus.name));
                }
            }
            for (index, band) in bus.eq.iter().enumerate() {
                if let Err(why) = band.checked() {
                    return invalid(format!("bus {}, band {}: {why}", bus.name, index + 1));
                }
            }
        }
        for scene in &self.scenes {
            if !self.scene_fits(scene) {
                return invalid(format!("scene \"{}\" does not fit the route", scene.name));
            }
        }
        if let Some(why) = (0..self.vcas.len()).find_map(|index| self.vca_problem(index)) {
            return invalid(why);
        }
        Ok(())
    }
}

/// Whether a scene's settings of bands name bands there are, with values in their ranges, and each
/// band in one piece, which is how a profile writes them.
fn scene_bands_fit(settings: &[(usize, BandChange)]) -> bool {
    let mut seen = [false; EQ_BANDS];
    settings
        .iter()
        .all(|(band, setting)| *band < EQ_BANDS && setting.checked().is_ok())
        && settings
            .chunk_by(|a, b| a.0 == b.0)
            .all(|piece| !std::mem::replace(&mut seen[piece[0].0], true))
}

/// One ring of a running input: its way onto one bus. Every input has one for every bus;
/// only the routed ones play.
#[derive(Debug)]
pub struct RunningRoute {
    /// Index into [`Running::buses`].
    pub bus: usize,
    /// Peak and counters of this ring.
    pub stats: Arc<InputStats>,
    /// Whether the input feeds this bus now (the matrix button).
    pub routed: Arc<AtomicBool>,
    /// The level of this crossing, linear ([`pult_core::InputHandle::send`]).
    pub send: Arc<Glide>,
    /// Whether the send is taken before the fader.
    pub send_pre: Arc<AtomicBool>,
}

impl RunningRoute {
    /// Whether the input feeds this bus now.
    #[must_use]
    pub fn is_routed(&self) -> bool {
        self.routed.load(Ordering::Acquire)
    }
}

/// One input of a running route.
#[derive(Debug)]
pub struct RunningInput {
    /// The device's full name (as last opened).
    pub name: String,
    /// Gain, mute and pan, for all its routes.
    pub controls: Arc<InputControls>,
    /// One per bus it feeds, in the order of the spec.
    pub routes: Vec<RunningRoute>,
    /// The rate its rings and resamplers were made for, in Hz: the device's, or for a
    /// program the rate of the first bus it feeds.
    pub sample_rate: u32,
    /// The channels per frame they were made for.
    pub channels: usize,
    /// Whether the device is playing; false while it is gone.
    pub present: bool,
    /// Times the device was lost so far.
    pub outages: u64,
}

/// One bus of a running route.
#[derive(Debug)]
pub struct RunningBus {
    /// The bus's short name.
    pub name: String,
    /// The output device's full name (as last opened).
    pub device: String,
    /// Gain, mute and statistics.
    pub handle: BusHandle,
    /// The output device's rate, in Hz; the bus's inputs are resampled to it.
    pub sample_rate: u32,
    /// Whether the device is playing; false while it is gone.
    pub present: bool,
    /// Times the device was lost so far.
    pub outages: u64,
    /// Its loudness, measured on the loudness thread; `None` when no meter could be made.
    pub loudness: Option<Arc<pult_core::LoudnessStats>>,
}

/// The thread that measures the loudness of every bus; stops when the route ends.
pub(crate) struct LoudnessThread {
    stop: Arc<AtomicBool>,
    thread: Option<std::thread::JoinHandle<()>>,
}

impl LoudnessThread {
    /// How often it measures what the buses handed over.
    const EVERY: std::time::Duration = std::time::Duration::from_millis(100);

    /// Starts measuring `meters`; none, when there are none.
    pub(crate) fn start(mut meters: Vec<pult_core::LoudnessMeter>) -> Option<Self> {
        if meters.is_empty() {
            return None;
        }
        let stop = Arc::new(AtomicBool::new(false));
        let stopped = Arc::clone(&stop);
        let thread = std::thread::Builder::new()
            .name("pult loudness".to_owned())
            .spawn(move || {
                while !stopped.load(Ordering::Relaxed) {
                    for meter in &mut meters {
                        meter.drain();
                    }
                    std::thread::sleep(Self::EVERY);
                }
            })
            .ok()?;
        Some(Self {
            stop,
            thread: Some(thread),
        })
    }
}

impl Drop for LoudnessThread {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
        }
    }
}

impl fmt::Debug for LoudnessThread {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("LoudnessThread")
    }
}

/// What [`Running::supervise`] did to a device.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Change {
    /// The device stopped; the route plays on without it and looks for it every second.
    Lost {
        /// The input (`[1] CABLE Output`) or bus (`A1 Focusrite`).
        label: String,
        /// The audio system's error, or that its callbacks stopped.
        reason: String,
    },
    /// The device is there again but cannot be opened yet; reported once per reason.
    Refused {
        /// The input or bus.
        label: String,
        /// Why not.
        reason: String,
    },
    /// The device plays again.
    Back {
        /// The input or bus, with the device's name now.
        label: String,
    },
    /// The device plays on in another format than before.
    NewRate {
        /// The input or bus.
        label: String,
        /// What the device is now.
        now: Format,
        /// What the route was made for.
        was: Format,
        /// It is a bus: that stays as it is, and the audio system converts.
        bus: bool,
    },
    /// The device is back in another format, and someone has to say whether to take it
    /// ([`Running::take_rate`]); told once per format.
    Asks(RateQuestion),
    /// The bus plays on its backup device until its own is back.
    Backup {
        /// The bus, with the name of its own device.
        label: String,
        /// The backup's name.
        device: String,
    },
    /// The backup of a bus cannot be used: it is the device of a bus. The bus plays without one;
    /// reported once, at the start.
    NoBackup {
        /// Which bus, which device and why.
        reason: String,
    },
    /// The recording of a bus ended by itself; what it has stays.
    Recording {
        /// The bus, how far the recording got, where it is and why it ended.
        reason: String,
    },
    /// The device's callback thread has no realtime priority: Windows refused it, and pult
    /// cannot ask for it elsewhere yet. It plays, but heavy load (a build on every core) can make
    /// it drop out.
    Slow {
        /// The input or bus.
        label: String,
    },
}

impl fmt::Display for Change {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Lost { label, reason } => write!(
                f,
                "{label} is gone ({reason}); the rest plays on, it is taken back when it returns"
            ),
            Self::Refused { label, reason } => {
                write!(f, "{label} is there but does not open yet: {reason}")
            }
            Self::Back { label } => write!(f, "{label} is back"),
            Self::NewRate {
                label,
                now,
                was,
                bus: true,
            } => write!(
                f,
                "{label} runs at {} Hz now; the bus stays at {} Hz and the audio system converts",
                now.rate, was.rate
            ),
            Self::NewRate {
                label, now, was, ..
            } => write!(
                f,
                "{label} runs at {} now; its buffers were made anew",
                difference(*now, *was)
            ),
            Self::Asks(asked) => {
                let name = asked.name();
                write!(
                    f,
                    "{} is back at {}; it stays away until you say: rate accept {name}, or rate \
                     decline {name}",
                    asked.label,
                    asked.difference()
                )
            }
            Self::Backup { label, device } => {
                write!(f, "{label}: {device} plays instead until it is back")
            }
            Self::Recording { reason } => f.write_str(reason),
            Self::NoBackup { reason } => write!(f, "{reason}; it plays without a backup"),
            Self::Slow { label } => write!(
                f,
                "{label} plays without realtime priority ({NO_REALTIME}); under heavy load it \
                 may drop out"
            ),
        }
    }
}

/// Why a callback thread has no realtime priority.
const NO_REALTIME: &str = if cfg!(windows) {
    "Windows refused MMCSS \"Pro Audio\""
} else {
    "pult cannot ask for it on this system yet"
};

/// A started route; dropping it stops all streams.
pub struct Running {
    /// The audio system; none for a route rendered without devices (see [`Offline`]).
    host: Option<cpal::Host>,
    /// The inputs' slots, then the buses'.
    slots: Vec<Slot>,
    /// What the start found out; the first [`Self::supervise`] tells it.
    untold: Vec<Change>,
    /// The inputs, in the order of the spec.
    pub inputs: Vec<RunningInput>,
    /// The buses, in the order of the spec.
    pub buses: Vec<RunningBus>,
    xruns: Arc<Counter>,
    /// The spec as it stands now: changed by `apply` along with the controls.
    spec: RouteSpec,
    /// The loudness meters of the buses; `None` for a route rendered without devices, whose
    /// meters the caller drains.
    _loudness: Option<LoudnessThread>,
    /// The recorder of every bus; it records only when asked to.
    recorders: Vec<recorder::Recorder>,
    /// The way of new rings into the mixer of every bus ([`newrate`]).
    doors: Vec<InputDesk>,
    /// The dim switch of every bus; not part of the spec, a route starts undimmed.
    dim: Vec<bool>,
    /// Someone talks: the talkback microphones are open and the monitor buses dimmed.
    talk: bool,
    /// Rings when an audio device comes or goes, so a lost one is looked for at once.
    alarm: alarm::Alarm,
}

/// How long a route waits at its end for a bus to fade out: a bus whose device stalls must not
/// hold up the end.
const LEAVE_WAIT: Duration = Duration::from_millis(150);
/// How long the faded sound gets to leave a device that does not say how long it takes.
const LEAVE_UNKNOWN_MS: f32 = 50.0;
/// What a route waits on top of what the device says: the fade lies somewhere inside a callback's
/// buffer, and a device holds more than it reports. Measured with `tools/click-run.py` on a
/// virtual WASAPI device: without it the stream fell 10 to 20 ms before the fade was played.
const LEAVE_MARGIN_MS: f32 = 40.0;
/// The longest a route waits for the faded sound to leave the devices.
const LEAVE_MOST_MS: f32 = 300.0;

impl Drop for Running {
    /// Fades every bus out before the streams fall, so the end of a route does not click:
    /// `pult stop`, the empty line of `pult run`, a change of profile and the end of the window
    /// all end here.
    fn drop(&mut self) {
        // A route without devices has nobody who would call back.
        if self.host.is_some() {
            self.leave();
        }
        // The fade is on the recordings; their files are closed before the route is gone.
        self.end_recordings();
    }
}

impl fmt::Debug for Running {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Running")
            .field("inputs", &self.inputs)
            .field("buses", &self.buses)
            .finish_non_exhaustive()
    }
}

impl Running {
    /// Tells every bus to fade to silence ([`pult_core::BusControls::leaving`]). The fade
    /// happens in the next callbacks of each bus; nothing sounds on the route after it.
    pub fn fade_out(&self) {
        for bus in &self.buses {
            bus.handle.controls.leaving.store(true, Ordering::Release);
        }
    }

    /// Whether every bus that plays has finished the fade of [`Self::fade_out`].
    #[must_use]
    pub fn faded_out(&self) -> bool {
        self.buses
            .iter()
            .filter(|bus| bus.present)
            .all(|bus| bus.handle.stats.left.load(Ordering::Acquire))
    }

    /// Fades every bus out and waits until the silence has reached the devices.
    fn leave(&self) {
        leave_buses(&self.buses);
    }

    /// The own device of the bus `bus` while the bus plays on its backup; `None` on its own.
    #[must_use]
    pub fn backup_for(&self, bus: usize) -> Option<&str> {
        let slot = self.slots.get(self.inputs.len() + bus)?;
        slot.on_backup.then_some(slot.own_name.as_str())
    }

    /// Glitches the devices reported (buffer under- or overruns inside the audio system).
    #[must_use]
    pub fn xruns(&self) -> u64 {
        self.xruns.get()
    }

    /// Checks every device: a stream that failed or stopped calling back is taken out, and
    /// a lost device is looked for again (each one at most every second). Returns what
    /// changed; call it a few times a second from the control thread.
    pub fn supervise(&mut self) -> Vec<Change> {
        let now = Instant::now();
        let mut changes = std::mem::take(&mut self.untold);
        // A device came or went: every lost one looks now instead of at its next second.
        if self.alarm.rang() {
            for slot in &mut self.slots {
                slot.look_now(now);
            }
        }
        for index in 0..self.slots.len() {
            if self.slots[index].newly_slow() {
                changes.push(Change::Slow {
                    label: self.label(index),
                });
            }
            if let Some(reason) = self.slots[index].trouble(now) {
                let own = !self.slots[index].on_backup;
                self.slots[index].close(now);
                self.mark(index, false);
                changes.push(Change::Lost {
                    label: self.label(index),
                    reason: readable(&reason),
                });
                // The backup takes over at once. A lost backup waits for the next look, which
                // starts with the bus's own device.
                match own.then(|| self.take_backup(index)).flatten() {
                    Some(Ok(change)) => changes.push(change),
                    Some(Err(err)) => changes.extend(self.refuse(index, self.label(index), &err)),
                    None => {}
                }
            } else if self.slots[index].retry_due(now) {
                match self.reopen(index) {
                    Ok(()) => {
                        self.mark(index, true);
                        changes.push(Change::Back {
                            label: self.label(index),
                        });
                    }
                    Err(own) => match self.take_backup(index) {
                        Some(Ok(change)) => changes.push(change),
                        // The own device's reason first; its absence is none.
                        Some(Err(backup)) if is_absent(&own) => {
                            changes.extend(self.refuse(index, self.label(index), &backup));
                        }
                        _ => changes.extend(self.refuse(index, self.label(index), &own)),
                    },
                }
            } else if self.slots[index].on_backup {
                self.look_for_own(index, now, &mut changes);
            }
        }
        changes.extend(self.ended_recordings());
        changes
    }

    /// The report that the device of `index` is there but does not open, once per reason; none
    /// for a device that is not plugged in.
    fn refuse(&mut self, index: usize, label: String, err: &Error) -> Option<Change> {
        let asks = self.ask(index, err);
        if is_absent(err) || matches!(err, Error::NewFormat { .. }) {
            return asks;
        }
        let reason = readable(&err.to_string());
        self.slots[index]
            .newly_refused(&reason)
            .then_some(Change::Refused { label, reason })
    }

    /// Opens the backup device of a closed bus; `None` when it has none. The device may run at
    /// another rate than the bus: the audio system converts then ([`at_rate`]).
    fn take_backup(&mut self, index: usize) -> Option<Result<Change, Error>> {
        let wanted = self.slots[index].backup.clone()?;
        Some(self.open_backup(index, &wanted))
    }

    fn open_backup(&mut self, index: usize, wanted: &str) -> Result<Change, Error> {
        let (bus, host) = self.device_bus(index)?;
        let (device, name, config) = find_device(host, Role::Output, wanted)?;
        let slots = self.slots[self.inputs.len()..].iter();
        let users = slots.zip(&self.buses).map(|(slot, running)| BackupUser {
            bus: &running.name,
            own: &slot.own_name,
            playing: running.present.then_some(slot.name.as_str()),
        });
        backup_is_free(&name, bus, users)?;
        let config = at_rate(&device, &name, config, self.buses[bus].sample_rate)?;
        let source = Source::Device {
            device: &device,
            config: &config,
        };
        self.slots[index].on_backup = true;
        if let Err(err) = self.slots[index].open(&source, &self.xruns) {
            self.slots[index].on_backup = false;
            return Err(err);
        }
        self.mark(index, true);
        Ok(self.on_backup(index))
    }

    /// Says that the bus of the slot `index` plays on its backup now.
    fn on_backup(&self, index: usize) -> Change {
        Change::Backup {
            label: self.own_label(index),
            device: self.slots[index].name.clone(),
        }
    }

    /// While the backup of a bus plays: looks for the bus's own device, lets it play silence for
    /// [`slot::PROOF`] and changes back to it when it did so without a fault.
    fn look_for_own(&mut self, index: usize, now: Instant, changes: &mut Vec<Change>) {
        if let Some(probe) = &mut self.slots[index].probe {
            match probe.trial.verdict(now) {
                Verdict::Wait => {}
                Verdict::Good => self.back_to_own(index, changes),
                // Gone again; the backup plays on, nothing was heard of it.
                Verdict::Bad(_) => self.slots[index].probe = None,
            }
        } else if self.slots[index].own_due(now) {
            match self.probe_own(index) {
                Ok(probe) => {
                    self.slots[index].probe = Some(probe);
                    self.slots[index].asked = None;
                }
                Err(err) => changes.extend(self.refuse(index, self.own_label(index), &err)),
            }
        }
    }

    fn probe_own(&self, index: usize) -> Result<Probe, Error> {
        let (_, host) = self.device_bus(index)?;
        let (device, name, config) = find_device(host, Role::Output, &self.slots[index].wanted)?;
        let config = self.own_config(index, &name, config, |config, rate| {
            at_rate(&device, &name, config, rate)
        })?;
        Probe::open(&device, &config)
    }

    /// Fades the backup out and opens the bus's own device; the bus fades in there.
    fn back_to_own(&mut self, index: usize, changes: &mut Vec<Change>) {
        let bus = index - self.inputs.len();
        leave_buses(std::slice::from_ref(&self.buses[bus]));
        self.slots[index].close(Instant::now());
        let leaving = &self.buses[bus].handle.controls.leaving;
        leaving.store(false, Ordering::Release);
        match self.reopen(index) {
            Ok(()) => {
                self.mark(index, true);
                changes.push(Change::Back {
                    label: self.label(index),
                });
            }
            Err(err) => {
                let own = self.own_label(index);
                match self.take_backup(index) {
                    Some(Ok(change)) => changes.push(change),
                    _ => self.mark(index, false),
                }
                changes.extend(self.refuse(index, own, &err));
            }
        }
    }

    /// The bus behind the slot `index` and the audio system its device is on.
    fn device_bus(&self, index: usize) -> Result<(usize, &cpal::Host), Error> {
        match (index.checked_sub(self.inputs.len()), &self.host) {
            (Some(bus), Some(host)) => Ok((bus, host)),
            _ => Err(Error::InvalidRoute(
                "a route without devices opens none".to_owned(),
            )),
        }
    }

    /// Looks for the device of a closed slot and opens it. One in another format than its buffers
    /// were made for is taken as [`RouteSpec::on_new_rate`] says.
    fn reopen(&mut self, index: usize) -> Result<(), Error> {
        let slot = &self.slots[index];
        if slot.role == Role::Process {
            // A pattern keeps the program the input had, if it is back; else its rule picks.
            let found = process::find(&slot.wanted, Some(&self.inputs[index].name))?;
            let source = Source::Process {
                pid: found.pid,
                name: &found.name,
                sample_rate: self.inputs[index].sample_rate,
            };
            return self.slots[index].open(&source, &self.xruns);
        }
        let Some(host) = &self.host else {
            return Err(Error::InvalidRoute(
                "a route without devices opens none".to_owned(),
            ));
        };
        let (device, name, config) = find_device(host, slot.role, &slot.wanted)?;
        let now = newrate::format_of(&config);
        let bus = index >= self.inputs.len();
        let config = if bus {
            self.own_config(index, &name, config, |config, rate| {
                at_rate(&device, &name, config, rate)
            })?
        } else {
            self.fit_input(index, &name, now)?;
            config
        };
        let source = Source::Device {
            device: &device,
            config: &config,
        };
        self.slots[index].open(&source, &self.xruns)?;
        if bus {
            self.tell_converted(index, now);
        }
        Ok(())
    }

    /// Updates the input or bus behind a slot after it closed or opened.
    fn mark(&mut self, index: usize, present: bool) {
        let name = self.slots[index].name.clone();
        let (state, outages) = match index.checked_sub(self.inputs.len()) {
            None => {
                let input = &mut self.inputs[index];
                input.name = name;
                (&mut input.present, &mut input.outages)
            }
            Some(bus) => {
                let bus = &mut self.buses[bus];
                bus.device = name;
                (&mut bus.present, &mut bus.outages)
            }
        };
        if *state && !present {
            *outages += 1;
        }
        *state = present;
    }

    /// `[1] CABLE Output` or `A1 Focusrite`.
    fn label(&self, index: usize) -> String {
        match index.checked_sub(self.inputs.len()) {
            None => format!("[{}] {}", index + 1, self.inputs[index].name),
            Some(bus) => format!("{} {}", self.buses[bus].name, self.buses[bus].device),
        }
    }

    /// Like [`Self::label`], but always with the bus's own device, also while its backup plays.
    fn own_label(&self, index: usize) -> String {
        match index.checked_sub(self.inputs.len()) {
            None => self.label(index),
            Some(bus) => format!("{} {}", self.buses[bus].name, self.slots[index].own_name),
        }
    }
}

/// Fades `buses` out and waits until the silence has reached their devices: first for the fade
/// (the callbacks of the buses do it), then for what the devices still hold of the sound before
/// it.
fn leave_buses(buses: &[RunningBus]) {
    let playing = || buses.iter().filter(|bus| bus.present);
    if playing().next().is_none() {
        return;
    }
    for bus in buses {
        bus.handle.controls.leaving.store(true, Ordering::Release);
    }
    let asked = Instant::now();
    while !playing().all(|bus| bus.handle.stats.left.load(Ordering::Acquire))
        && asked.elapsed() < LEAVE_WAIT
    {
        std::thread::sleep(Duration::from_millis(2));
    }
    let held_ms = playing()
        .map(|bus| {
            let known = bus.handle.stats.device_latency.get();
            known.unwrap_or(LEAVE_UNKNOWN_MS)
        })
        .fold(0.0_f32, f32::max);
    // A device that reports nonsense (NaN, a negative time) waits the margin alone.
    let wait_ms = (held_ms.max(0.0) + LEAVE_MARGIN_MS).min(LEAVE_MOST_MS);
    std::thread::sleep(Duration::from_secs_f32(wait_ms / 1000.0));
}

/// Whether `err` only says that the device is not plugged in: nothing worth a line every second.
fn is_absent(err: &Error) -> bool {
    matches!(
        err,
        Error::Select {
            source: SelectError::NotFound { .. },
            ..
        }
    )
}

/// A bus as [`backup_is_free`] sees it.
struct BackupUser<'a> {
    bus: &'a str,
    /// The full name of its own device.
    own: &'a str,
    /// The device it plays on now.
    playing: Option<&'a str>,
}

/// Refuses `name` as the backup of the bus `index` when it is the device of a bus, this one
/// included, or another bus plays there. The profile's names are parts of the full ones, so two
/// that look different may mean one device; only here the full names are known.
fn backup_is_free<'a>(
    name: &str,
    index: usize,
    users: impl Iterator<Item = BackupUser<'a>>,
) -> Result<(), Error> {
    let users: Vec<_> = users.collect();
    let taken = users
        .iter()
        .enumerate()
        .find(|(other, user)| user.own == name || (*other != index && user.playing == Some(name)));
    let Some((other, user)) = taken else {
        return Ok(());
    };
    let whose = if other == index {
        "is its own device".to_owned()
    } else {
        format!("belongs to bus {}", user.bus)
    };
    let bus = users[index].bus;
    Err(Error::InvalidRoute(format!(
        "bus {bus}: its backup {name} {whose}"
    )))
}

/// The buses of `spec` whose backup is taken ([`backup_is_free`]), each with the reason. `own` has
/// the full names of their own devices, `find` that of a backup, none for one that is not plugged
/// in or does not open: it is looked at when it is needed.
fn taken_backups(
    spec: &RouteSpec,
    own: &[&str],
    find: impl Fn(&str) -> Option<String>,
) -> Vec<(usize, String)> {
    let taken = |(index, bus): (usize, &BusSpec)| {
        let name = find(bus.backup.as_deref()?)?;
        let users = spec.buses.iter().zip(own).map(|(bus, own)| BackupUser {
            bus: &bus.name,
            own,
            playing: None,
        });
        let why = backup_is_free(&name, index, users).err()?;
        Some((index, why.to_string()))
    };
    spec.buses.iter().enumerate().filter_map(taken).collect()
}

/// Takes the backups in `taken` from the slots of the buses. The route starts all the same: a
/// profile must not play or stay silent depending on whether its backup is plugged in.
fn drop_backups(slots: &mut [Slot], taken: Vec<(usize, String)>) -> Vec<Change> {
    let without = |(index, reason): (usize, String)| {
        slots[index].backup = None;
        Change::NoBackup { reason }
    };
    taken.into_iter().map(without).collect()
}

/// `config` of the output `device` at `rate`. In shared mode Windows converts an output stream
/// of any common rate to the device's; elsewhere the device has to offer the rate itself.
fn at_rate(
    device: &Device,
    name: &str,
    config: SupportedStreamConfig,
    rate: u32,
) -> Result<SupportedStreamConfig, Error> {
    if config.sample_rate() == rate {
        return Ok(config);
    }
    let offered = device
        .supported_output_configs()
        .map_err(audio(format!("reading the formats of {name}")))?;
    pick_rate(offered, &config, rate).ok_or_else(|| Error::RateChanged {
        device: name.to_owned(),
        rate: config.sample_rate(),
        expected: rate,
    })
}

/// The first of `offered` with the channels and the format of `config` that runs at `rate`.
fn pick_rate(
    offered: impl Iterator<Item = cpal::SupportedStreamConfigRange>,
    config: &SupportedStreamConfig,
    rate: u32,
) -> Option<SupportedStreamConfig> {
    offered
        .filter(|range| {
            range.channels() == config.channels() && range.sample_format() == config.sample_format()
        })
        .find_map(|range| range.try_with_sample_rate(rate))
}

/// Windows cannot put the audio client's own error codes into words (`FormatMessageW()`
/// returned error 317); the ones a lost or busy device brings, in words with their name.
const AUDIO_CLIENT_ERRORS: &[(i32, &str)] = &[
    (
        -2_004_287_484,
        "the device was removed or disabled (AUDCLNT_E_DEVICE_INVALIDATED)",
    ),
    (
        -2_004_287_478,
        "another program uses the device exclusively (AUDCLNT_E_DEVICE_IN_USE)",
    ),
    (
        -2_004_287_472,
        "the Windows audio service is not running (AUDCLNT_E_SERVICE_NOT_RUNNING)",
    ),
    (
        -2_004_287_450,
        "Windows reset the audio device (AUDCLNT_E_RESOURCES_INVALIDATED)",
    ),
];

/// `reason` with a known audio client error code put into words; anything else unchanged.
fn readable(reason: &str) -> String {
    for (code, words) in AUDIO_CLIENT_ERRORS {
        if reason.contains(&format!("os error {code})")) {
            return (*words).to_owned();
        }
    }
    reason.to_owned()
}

fn pick(devices: &[Device], wanted: &str, role: Role) -> Result<usize, Error> {
    let names: Vec<String> = devices.iter().map(ToString::to_string).collect();
    select(wanted, &names).map_err(|source| Error::Select { role, source })
}

fn require_mixable(device: &str, config: &SupportedStreamConfig) -> Result<(), Error> {
    if convert::supported(config.sample_format()) {
        Ok(())
    } else {
        Err(Error::UnsupportedFormat {
            device: device.to_owned(),
            format: config.sample_format().to_string(),
        })
    }
}

/// The device of `role` that `wanted` names, its full name and its shared-mode format.
fn find_device(
    host: &cpal::Host,
    role: Role,
    wanted: &str,
) -> Result<(Device, String, SupportedStreamConfig), Error> {
    let mut devices: Vec<Device> = if role == Role::Output {
        host.output_devices()
            .map_err(audio("listing output devices"))?
            .collect()
    } else {
        host.input_devices()
            .map_err(audio("listing input devices"))?
            .collect()
    };
    let device = devices.swap_remove(pick(&devices, wanted, role)?);
    let name = device.to_string();
    let config = if role == Role::Output {
        device.default_output_config()
    } else {
        device.default_input_config()
    }
    .map_err(audio(format!("reading the format of {name}")))?;
    require_mixable(&name, &config)?;
    Ok((device, name, config))
}

/// A playing test tone; dropping it stops the tone.
pub struct Tone {
    _stream: cpal::Stream,
    /// The output device's full name.
    pub sink: String,
    /// The tone's sample rate in Hz.
    pub sample_rate: u32,
    health: Arc<Health>,
}

impl fmt::Debug for Tone {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Tone")
            .field("sink", &self.sink)
            .field("sample_rate", &self.sample_rate)
            .finish_non_exhaustive()
    }
}

impl Tone {
    /// The first fatal stream error so far, if any.
    #[must_use]
    pub fn fault(&self) -> Option<String> {
        self.health
            .fatal()
            .map(|err| format!("{}: {err}", self.sink))
    }
}

/// Plays a sine of `frequency` Hz at `gain_db` on the output `sink` names.
///
/// # Errors
///
/// [`Error`] when the device is missing or ambiguous, has an unsupported format, or the
/// stream cannot be opened or started.
pub fn play_tone(sink: &str, frequency: f32, gain_db: f32) -> Result<Tone, Error> {
    let host = cpal::default_host();
    let health = Arc::new(Health::default());
    let (device, name, config) = find_device(&host, Role::Output, sink)?;
    let sample_rate = config.sample_rate();
    let channels = usize::from(config.channels());
    let mut oscillator = Sine::new(frequency, sample_rate, db_to_linear(gain_db));
    let stream = convert::build_output(
        &device,
        &config,
        move |data| assert_no_alloc(|| oscillator.fill(data, channels)),
        |_| {},
        fault_recorder(&health, &Arc::new(Counter::default())),
    )?;
    stream.play().map_err(audio(format!("starting {name}")))?;
    Ok(Tone {
        _stream: stream,
        sink: name,
        sample_rate,
        health,
    })
}

/// Buffer sizes in frames for a rate and latency: (target, band, ring capacity).
fn buffering(sample_rate: u32, latency_ms: u32) -> (usize, usize, usize) {
    let target = (u64::from(sample_rate) * u64::from(latency_ms.max(1)) / 1000) as usize;
    let band = (target / 4).max(1);
    // The drift control resyncs above its hard limit; the ring holds that and a second.
    let capacity = DriftControl::new(target, band).hard_limit() + sample_rate as usize;
    (target, band, capacity)
}

/// The output device a bus starts on, found before its mixer exists.
struct FoundBus<T> {
    device: T,
    name: String,
    /// The device is the backup of the bus; its own is not plugged in.
    on_backup: bool,
}

/// Chooses the output device of every bus, each device at most once: its own, or its backup when
/// the own one is not plugged in. `find` looks a device up by the name of the profile and says its
/// full one. A bus on its backup runs at the backup's rate, since nobody knows that of a device
/// that is not there; its own device is converted to it when it comes ([`Running::own_config`]).
fn find_buses<T>(
    spec: &RouteSpec,
    find: impl Fn(&str) -> Result<(T, String), Error>,
) -> Result<Vec<FoundBus<T>>, Error> {
    // The own devices first: a backup must not take the one of a later bus.
    let mut own: Vec<Result<(T, String), Error>> = Vec::with_capacity(spec.buses.len());
    for (index, bus) in spec.buses.iter().enumerate() {
        let found = match find(&bus.device) {
            Err(err) if !is_absent(&err) || bus.backup.is_none() => return Err(err),
            found => found,
        };
        if let Ok((_, name)) = &found {
            let same = |other: &Result<(T, String), Error>| {
                other.as_ref().is_ok_and(|(_, other)| other == name)
            };
            if let Some(other) = own.iter().position(same) {
                return Err(Error::InvalidRoute(format!(
                    "buses {} and {} both play on {name}",
                    spec.buses[other].name, spec.buses[index].name
                )));
            }
        }
        own.push(found);
    }
    let mut names: Vec<Option<String>> = own
        .iter()
        .map(|found| found.as_ref().ok().map(|(_, name)| name.clone()))
        .collect();
    let mut buses = Vec::with_capacity(own.len());
    for (index, own) in own.into_iter().enumerate() {
        let on_backup = own.is_err();
        let (device, name) = match own {
            Ok(found) => found,
            Err(missing) => start_on_backup(spec, index, &names, missing, &find)?,
        };
        names[index] = Some(name.clone());
        buses.push(FoundBus {
            device,
            name,
            on_backup,
        });
    }
    Ok(buses)
}

/// The names of the buses' own devices: the full one of a device that is there, else what the
/// profile says.
fn own_names<'a, T>(spec: &'a RouteSpec, found: &'a [FoundBus<T>]) -> Vec<&'a str> {
    let name = |(bus, found): (&'a BusSpec, &'a FoundBus<T>)| {
        if found.on_backup {
            bus.device.as_str()
        } else {
            found.name.as_str()
        }
    };
    spec.buses.iter().zip(found).map(name).collect()
}

/// The backup of the bus `index`, whose own device is `missing`; `names` are the devices the buses
/// play on so far.
fn start_on_backup<T>(
    spec: &RouteSpec,
    index: usize,
    names: &[Option<String>],
    missing: Error,
    find: impl Fn(&str) -> Result<(T, String), Error>,
) -> Result<(T, String), Error> {
    let Some(backup) = &spec.buses[index].backup else {
        return Err(missing);
    };
    let found = find(backup).and_then(|(device, name)| {
        let users = spec
            .buses
            .iter()
            .zip(names)
            .map(|(bus, playing)| BackupUser {
                bus: &bus.name,
                own: &bus.device,
                playing: playing.as_deref(),
            });
        backup_is_free(&name, index, users)?;
        Ok((device, name))
    });
    found.map_err(|backup| {
        if is_absent(&backup) {
            missing
        } else {
            Error::InvalidRoute(format!("{missing}; {backup}"))
        }
    })
}

/// The rings of an input in `format` that hold `latency_ms`; which rate they give is the bus's.
fn ring_config(format: Format, latency_ms: u32) -> InputConfig {
    let (target, band, capacity) = buffering(format.rate, latency_ms);
    InputConfig {
        channels: format.channels,
        input_rate: format.rate,
        output_rate: format.rate,
        capacity,
        target,
        band,
        smoothing: DRIFT_SMOOTHING,
        settle: SETTLE_SECONDS * format.rate as usize,
    }
}

/// Where an input's rings go and how they buffer.
struct Rings<'a> {
    /// The mixer inputs of every bus, filled as inputs are made.
    bus_inputs: &'a mut [Vec<MixerInput>],
    /// The sample rate of every bus's device, in Hz.
    bus_rates: &'a [u32],
    /// Buffering per ring in milliseconds, unless the input has its own.
    latency_ms: u32,
    /// The automix group of the route, one member per input, in their order; `automix` takes a
    /// member into the sharing.
    automix: Arc<AutomixGroup>,
    /// Members of it handed out so far: the index of the input that is made next.
    automix_next: usize,
    /// The key board of the route, one cell per input, in their order ([`pult_core::duck`]).
    keys: Arc<pult_core::duck::KeyBoard>,
    /// The route itself: what an input plays at depends on its VCAs too.
    spec: &'a RouteSpec,
}

/// The automix group of `spec`: one member for every input, so any can be taken into it while
/// the route runs; those without `automix` are off.
fn automix_group(spec: &RouteSpec) -> Arc<AutomixGroup> {
    Arc::new(AutomixGroup::new(spec.inputs.len()))
}

/// The key board of `spec`: one cell for every input, so any can duck by any other while the
/// route runs.
fn key_board(spec: &RouteSpec) -> Arc<pult_core::duck::KeyBoard> {
    Arc::new(pult_core::duck::KeyBoard::new(spec.inputs.len()))
}

/// What a slot opens at the start of a route.
enum Opening {
    Device(Device, SupportedStreamConfig),
    Process {
        pid: u32,
        name: String,
        sample_rate: u32,
    },
}

/// An input whose device or program is found and whose rings exist, before its stream
/// opens.
struct FoundInput {
    opening: Opening,
    feed: InputFeed,
    running: RunningInput,
}

/// Finds the device or program of one input and makes its rings: one per bus it feeds.
fn find_input(
    host: &cpal::Host,
    input: &InputSpec,
    rings: &mut Rings<'_>,
) -> Result<FoundInput, Error> {
    let (opening, name, channels, sample_rate) = match input.kind {
        InputKind::Device => {
            let (device, name, config) = find_device(host, Role::Input, &input.device)?;
            let (channels, rate) = (config.channels(), config.sample_rate());
            (Opening::Device(device, config), name, channels, rate)
        }
        InputKind::Process => {
            let found = process::find(&input.device, None)?;
            // Windows converts a program's sound to any rate; the first bus's spares the
            // resampler that bus's conversion.
            let rate = rings.bus_rates[input.buses[0]];
            let opening = Opening::Process {
                pid: found.pid,
                name: found.name.clone(),
                sample_rate: rate,
            };
            (opening, found.name, PROCESS_CHANNELS, rate)
        }
    };
    let (feed, running) = make_rings(input, name, channels, sample_rate, rings);
    Ok(FoundInput {
        opening,
        feed,
        running,
    })
}

/// Makes the stage and the rings of one input whose device delivers `channels` at
/// `sample_rate`: one ring per bus, with the controls the spec sets.
fn make_rings(
    input: &InputSpec,
    name: String,
    channels: u16,
    sample_rate: u32,
    rings: &mut Rings<'_>,
) -> (InputFeed, RunningInput) {
    let controls = Arc::new(InputControls::default());
    // The spec's place of this input: they are made in its order.
    let place = rings.automix_next;
    controls
        .gain
        .store(db_to_linear(rings.spec.input_gain_db(place)));
    controls.pan.store(input.pan);
    controls.gate.set_from(input.gate, input.own.gate);
    controls.compressor.set_from(input.comp, input.own.comp);
    controls.strip.set_all(input.strip);
    controls.eq.set_all(input.eq_on, &input.eq);
    controls.eq_pre.store(input.eq_pre, Ordering::Relaxed);
    controls.limiter.set_all(pult_core::limiter::LimitSettings {
        on: input.limit_on,
        ceiling_db: input.limit_db,
        ..pult_core::limiter::LimitSettings::INPUT
    });
    // A talkback microphone is silent until someone talks.
    controls.muted.store(
        rings.spec.is_muted(Target::Input(place)) || input.talkback,
        Ordering::Relaxed,
    );
    {
        let index = rings.automix_next;
        rings.automix_next += 1;
        let member = rings.automix.member(index);
        member.set_on(input.automix);
        member.set_weight_db(input.automix_weight_db);
        // A fresh controls: the places are free.
        let _ = controls.automix.set((Arc::clone(&rings.automix), index));
        let _ = controls.keys.set((Arc::clone(&rings.keys), index));
    }
    controls.duck.set_all(input.duck);
    controls.sidechain.set_all(input.sidechain);
    controls.deess.set_all(input.deess);
    let format = Format {
        rate: sample_rate,
        channels: usize::from(channels),
    };
    let ring = ring_config(format, input.latency_ms.unwrap_or(rings.latency_ms));
    // A ring for every bus, so the matrix can change while the route runs; the ones the
    // spec does not route stay closed and cost no processing.
    let bus_count = rings.bus_rates.len();
    let mut captures = Vec::with_capacity(bus_count);
    let mut routes = Vec::with_capacity(bus_count);
    for bus in 0..bus_count {
        let ring = InputConfig {
            output_rate: rings.bus_rates[bus],
            ..ring
        };
        let (capture, mixer_input, handle) = connect_with(ring, Arc::clone(&controls));
        let mixer_input = if input.buses.contains(&bus) {
            mixer_input
        } else {
            mixer_input.unrouted()
        };
        captures.push(capture);
        rings.bus_inputs[bus].push(mixer_input);
        let send = input.send(bus);
        handle.send.store(db_to_linear(send.gain_db));
        handle.send_pre.store(send.pre, Ordering::Relaxed);
        routes.push(RunningRoute {
            bus,
            stats: handle.stats,
            routed: handle.routed,
            send: handle.send,
            send_pre: handle.send_pre,
        });
    }
    // Gate, compressor and the PRE meter run once for the input, at its own rate.
    let stage = InputStage::new(Arc::clone(&controls), usize::from(channels), sample_rate);
    let running = RunningInput {
        name,
        controls,
        routes,
        sample_rate,
        channels: format.channels,
        present: false,
        outages: 0,
    };
    (InputFeed { stage, captures }, running)
}

/// Sets the controls of bus `index` as the spec says.
fn set_up_bus(handle: &BusHandle, spec: &RouteSpec, index: usize) {
    let bus = &spec.buses[index];
    handle
        .controls
        .gain
        .store(db_to_linear(spec.bus_gain_db(index)));
    handle
        .controls
        .muted
        .store(spec.is_muted(Target::Bus(index)), Ordering::Relaxed);
    handle.controls.eq.set_all(bus.eq_on, &bus.eq);
    handle.controls.limiter.set_all(bus.limit);
    let comp = &handle.controls.comp;
    comp.comp.set_simple(bus.comp);
    comp.set_mix(bus.comp_mix / 100.0);
    comp.set_hpf(bus.comp_hpf_hz);
    handle.controls.multiband.set_all(bus.multiband);
    handle.controls.mix.set(bus.mix);
    handle.controls.delay.set(bus.delay_ms);
}

/// Opens every device of `spec` and starts mixing.
///
/// # Errors
///
/// [`Error`] when the route is invalid, a device is missing or ambiguous, has an
/// unsupported format or rate, or a stream cannot be opened or started.
pub fn start(spec: &RouteSpec) -> Result<Running, Error> {
    spec.validate()?;
    // Best effort: a Windows too old for the setting runs as before.
    #[cfg(windows)]
    let _ = ffi::keep_full_speed();
    let host = cpal::default_host();
    let now = Instant::now();

    let found_buses = find_buses(spec, |wanted| {
        let (device, name, config) = find_device(&host, Role::Output, wanted)?;
        Ok(((device, config), name))
    })?;
    let own = own_names(spec, &found_buses);
    let taken = taken_backups(spec, &own, |backup| {
        let found = find_device(&host, Role::Output, backup);
        found.ok().map(|(_, name, _)| name)
    });
    let bus_rates: Vec<u32> = (found_buses.iter())
        .map(|bus| bus.device.1.sample_rate())
        .collect();

    let mut bus_inputs: Vec<Vec<MixerInput>> = spec.buses.iter().map(|_| Vec::new()).collect();
    let mut rings = Rings {
        bus_inputs: &mut bus_inputs,
        bus_rates: &bus_rates,
        latency_ms: spec.latency_ms,
        automix: automix_group(spec),
        automix_next: 0,
        keys: key_board(spec),
        spec,
    };
    let found = |input| find_input(&host, input, &mut rings);
    let found_inputs = (spec.inputs.iter().map(found)).collect::<Result<Vec<_>, _>>()?;

    let mut slots = Vec::with_capacity(spec.inputs.len() + spec.buses.len());
    let mut opening = Vec::with_capacity(slots.capacity());
    let mut inputs = Vec::with_capacity(spec.inputs.len());
    for (input, found) in spec.inputs.iter().zip(found_inputs) {
        let feed = Feed::Input(Box::new(found.feed));
        let role = match input.kind {
            InputKind::Device => Role::Input,
            InputKind::Process => Role::Process,
        };
        slots.push(Slot::new(role, &input.device, feed, now));
        opening.push(found.opening);
        inputs.push(found.running);
    }
    let mut buses = Vec::with_capacity(spec.buses.len());
    let mut meters = Vec::with_capacity(spec.buses.len());
    let mut recorders = Vec::with_capacity(spec.buses.len());
    let mut doors = Vec::with_capacity(spec.buses.len());
    for ((bus, found), mixer_inputs) in spec.buses.iter().zip(found_buses).zip(bus_inputs) {
        let (device, config) = found.device;
        let channels = usize::from(config.channels());
        let (mut mixer, handle) = Mixer::new(mixer_inputs, channels);
        // The input streams open first; nothing may pile up until this bus's stream calls back.
        mixer.suspend();
        let sample_rate = config.sample_rate();
        let loudness = match pult_core::loudness(channels, sample_rate, 2.0) {
            Ok((tap, meter, stats)) => {
                mixer.set_loudness(tap);
                meters.push(meter);
                Some(stats)
            }
            Err(_) => None,
        };
        set_up_bus(&handle, spec, buses.len());
        recorders.push(recorder::attach(&mut mixer, channels, sample_rate));
        doors.push(mixer.open_door());
        let mut slot = Slot::new(Role::Output, &bus.device, Feed::Bus(Box::new(mixer)), now);
        slot.backup.clone_from(&bus.backup);
        slot.on_backup = found.on_backup;
        slots.push(slot);
        opening.push(Opening::Device(device, config));
        buses.push(RunningBus {
            name: bus.name.clone(),
            device: found.name,
            handle,
            sample_rate,
            present: false,
            outages: 0,
            loudness,
        });
    }

    let untold = drop_backups(&mut slots[spec.inputs.len()..], taken);
    let mut running = Running {
        host: Some(host),
        slots,
        untold,
        inputs,
        buses,
        xruns: Arc::new(Counter::default()),
        spec: spec.clone(),
        _loudness: LoudnessThread::start(meters),
        recorders,
        doors,
        dim: vec![false; spec.buses.len()],
        talk: false,
        alarm: alarm::Alarm::watching(),
    };
    running.apply_monitors();
    open_all(&mut running, &opening)?;
    Ok(running)
}

/// Opens every slot of `running` on what was found for it.
fn open_all(running: &mut Running, opening: &[Opening]) -> Result<(), Error> {
    // Inputs first: a ring opens with the first callback of its output, and primes faster
    // when its input already delivers.
    for (index, opening) in opening.iter().enumerate() {
        let source = match opening {
            Opening::Device(device, config) => Source::Device { device, config },
            Opening::Process {
                pid,
                name,
                sample_rate,
            } => Source::Process {
                pid: *pid,
                name,
                sample_rate: *sample_rate,
            },
        };
        running.slots[index].open(&source, &running.xruns)?;
        running.mark(index, true);
        if running.slots[index].on_backup {
            let told = running.on_backup(index);
            running.untold.push(told);
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn buffering_follows_rate_and_latency() {
        assert_eq!(buffering(48_000, 40), (1920, 480, 3840 + 1920 + 48_000));
        let (target, band, capacity) = buffering(44_100, 0);
        assert_eq!((target, band), (44, 11));
        assert!(capacity > DriftControl::new(target, band).hard_limit());
    }

    #[test]
    fn audio_client_errors_read_as_words() {
        // What cpal reports when the Scarlett is pulled during a run.
        let pulled = "Failed to get current padding: OS Error -2004287484 (FormatMessageW() \
                      returned error 317) (os error -2004287484)";
        assert_eq!(
            readable(pulled),
            "the device was removed or disabled (AUDCLNT_E_DEVICE_INVALIDATED)"
        );
        assert_eq!(readable("device not available"), "device not available");
        // The codes are the HRESULTs 0x8889_0004, 000A, 0010 and 0026 read as i32.
        for (code, hresult) in [
            (-2_004_287_484, 0x8889_0004_u32),
            (-2_004_287_478, 0x8889_000A),
            (-2_004_287_472, 0x8889_0010),
            (-2_004_287_450, 0x8889_0026),
        ] {
            assert_eq!(code, hresult.cast_signed());
            assert!(AUDIO_CLIENT_ERRORS.iter().any(|(c, _)| *c == code));
        }
    }

    #[test]
    fn changes_read_as_sentences() {
        let lost = Change::Lost {
            label: "A1 Focusrite".into(),
            reason: "device not available".into(),
        };
        assert_eq!(
            lost.to_string(),
            "A1 Focusrite is gone (device not available); the rest plays on, it is taken back \
             when it returns"
        );
        let back = Change::Back {
            label: "[1] CABLE Output".into(),
        };
        assert_eq!(back.to_string(), "[1] CABLE Output is back");
        let backup = Change::Backup {
            label: "A1 Focusrite".into(),
            device: "Headset".into(),
        };
        assert_eq!(
            backup.to_string(),
            "A1 Focusrite: Headset plays instead until it is back"
        );
        let slow = Change::Slow {
            label: "A1 Focusrite".into(),
        };
        assert!(
            slow.to_string()
                .starts_with("A1 Focusrite plays without realtime priority"),
            "{slow}"
        );
        assert_eq!(
            slow.to_string().contains("Windows"),
            cfg!(windows),
            "{slow}"
        );
        let layout = Error::LayoutChanged {
            device: "Mic".into(),
            channels: 1,
            expected: 2,
        };
        assert!(layout.to_string().contains("1 channels instead of 2"));
    }

    #[test]
    fn a_backup_at_another_rate_is_opened_at_the_rate_of_the_bus() {
        use cpal::{SampleFormat, SupportedBufferSize, SupportedStreamConfigRange};
        let range = |channels, rate, format| {
            SupportedStreamConfigRange::new(
                channels,
                rate,
                rate,
                SupportedBufferSize::Unknown,
                format,
            )
        };
        let offered = [
            range(1, 48_000, SampleFormat::F32),
            range(2, 48_000, SampleFormat::I16),
            range(2, 44_100, SampleFormat::F32),
            range(2, 48_000, SampleFormat::F32),
        ];
        let own =
            SupportedStreamConfig::new(2, 44_100, SupportedBufferSize::Unknown, SampleFormat::F32);
        let picked = pick_rate(offered.into_iter(), &own, 48_000).expect("it is offered");
        assert_eq!(
            (
                picked.channels(),
                picked.sample_rate(),
                picked.sample_format()
            ),
            (2, 48_000, SampleFormat::F32)
        );
        assert!(pick_rate(offered.into_iter(), &own, 96_000).is_none());
    }

    #[test]
    fn a_backup_is_no_device_of_another_bus() {
        let mut spec = route(vec![InputSpec::new("in", 0.0, vec![0])], 2);
        spec.buses[0].backup = Some("headset".into());
        assert!(spec.validate().is_ok());
        for (backup, why) in [
            (" ", "bus A1: backup must not be empty"),
            ("OUT 2", "is the device of bus A2"),
            ("out 1", "is the device of bus A1"),
        ] {
            spec.buses[0].backup = Some(backup.into());
            assert!(invalid(&spec).contains(why), "{backup}");
        }
    }

    #[test]
    fn a_backup_that_turns_out_to_be_a_buses_device_is_refused_with_the_reason() {
        // Bus A1 plays on its own device; A2 plays on its backup, its own device is gone.
        let users = || {
            [
                ("A1", "Speakers (Focusrite USB Audio)", None),
                ("A2", "Headset (Two)", Some("Monitor (Three)")),
            ]
            .map(|(bus, own, playing)| BackupUser { bus, own, playing })
            .into_iter()
        };
        let refused = |name, index| {
            let err = backup_is_free(name, index, users()).expect_err(name);
            err.to_string()
        };
        // device = "Focusrite", backup = "USB Audio": two names in the profile, one device.
        assert!(
            refused("Speakers (Focusrite USB Audio)", 0)
                .contains("bus A1: its backup Speakers (Focusrite USB Audio) is its own device")
        );
        assert!(
            refused("Headset (Two)", 0)
                .contains("bus A1: its backup Headset (Two) belongs to bus A2")
        );
        assert!(refused("Monitor (Three)", 0).contains("belongs to bus A2"));
        // A2 stays where it plays, and a device nobody uses is free.
        assert!(backup_is_free("Monitor (Three)", 1, users()).is_ok());
        assert!(backup_is_free("Another (Four)", 0, users()).is_ok());
    }

    #[test]
    fn a_taken_backup_is_told_once_and_the_route_runs_without_it() {
        let mut spec = route(vec![InputSpec::new("in", 0.0, vec![0])], 2);
        spec.buses[0].device = "Focusrite".into();
        spec.buses[0].backup = Some("USB Audio".into());
        spec.buses[1].backup = Some("Headset".into());
        assert!(
            spec.validate().is_ok(),
            "the profile alone does not show it"
        );
        let own = ["Speakers (Focusrite USB Audio)", "Out 2"];
        let plugged = |backup: &str| match backup {
            "USB Audio" => Some(own[0].to_owned()),
            _ => None,
        };
        // Neither is plugged in: nothing to say.
        assert_eq!(taken_backups(&spec, &own, |_| None), []);
        let taken = taken_backups(&spec, &own, plugged);

        let now = Instant::now();
        let mut slots: Vec<Slot> = spec
            .buses
            .iter()
            .map(|bus| {
                let (mixer, _handle) = Mixer::new(Vec::new(), 2);
                let mut slot =
                    Slot::new(Role::Output, &bus.device, Feed::Bus(Box::new(mixer)), now);
                slot.backup.clone_from(&bus.backup);
                slot
            })
            .collect();
        let untold = drop_backups(&mut slots, taken);
        assert_eq!(slots[0].backup, None);
        assert_eq!(slots[1].backup.as_deref(), Some("Headset"));

        let offline = Offline::new(&spec, 48_000, 2).expect("the route builds");
        let mut running = offline.into_running();
        running.untold = untold;
        let told: Vec<String> = running.supervise().iter().map(Change::to_string).collect();
        assert_eq!(
            told,
            [
                "bus A1: its backup Speakers (Focusrite USB Audio) is its own device; it plays \
              without a backup"
            ]
        );
        assert_eq!(running.supervise(), []);
        // A save keeps what the profile said.
        assert_eq!(running.spec.buses[0].backup.as_deref(), Some("USB Audio"));
    }

    /// Looks for the outputs of a bus among `plugged`, as [`start`] does among real ones.
    fn look<'a>(plugged: &'a [&str]) -> impl Fn(&str) -> Result<((), String), Error> + 'a {
        move |wanted| {
            let role = Role::Output;
            let at = select(wanted, plugged).map_err(|source| Error::Select { role, source })?;
            Ok(((), plugged[at].to_owned()))
        }
    }

    #[test]
    fn a_bus_starts_on_its_backup_when_its_own_device_is_missing() {
        let mut spec = route(vec![InputSpec::new("in", 0.0, vec![0])], 2);
        spec.buses[0].device = "Focusrite".into();
        spec.buses[0].backup = Some("Realtek".into());
        spec.buses[1].device = "Headset".into();
        let start = |spec: &RouteSpec, plugged: &[&str]| {
            find_buses(spec, look(plugged)).map(|buses| {
                let of = |bus: FoundBus<()>| (bus.name, bus.on_backup);
                buses.into_iter().map(of).collect::<Vec<_>>()
            })
        };
        let bus = |name: &str, on_backup| (name.to_owned(), on_backup);
        let all = ["Speakers (Focusrite)", "Boxes (Realtek)", "Headset (Two)"];
        assert_eq!(
            start(&spec, &all).expect("all there"),
            [bus(all[0], false), bus(all[2], false)]
        );
        assert_eq!(
            start(&spec, &all[1..]).expect("the backup"),
            [bus(all[1], true), bus(all[2], false)]
        );
        // Without a backup, or without it plugged in, it is the error of the own device.
        let why = |spec: &RouteSpec, plugged: &[&str]| {
            start(spec, plugged).expect_err("no device").to_string()
        };
        let missing = why(&spec, &all[2..]);
        assert!(
            missing.contains("Focusrite") && !missing.contains("Realtek"),
            "{missing}"
        );
        assert!(why(&spec, &all[..2]).contains("Headset"));
        spec.buses[0].backup = None;
        assert!(why(&spec, &all[1..]).contains("Focusrite"));
    }

    #[test]
    fn the_find_error_of_a_device_that_is_there_stays_the_error_of_the_start() {
        let mut spec = route(vec![InputSpec::new("in", 0.0, vec![0])], 1);
        spec.buses[0].device = "Focusrite".into();
        spec.buses[0].backup = Some("Realtek".into());
        // Two match: the profile has to say which, a backup would only hide it.
        let plugged = [
            "Speakers (Focusrite)",
            "Line (Focusrite)",
            "Boxes (Realtek)",
        ];
        let found = find_buses(&spec, look(&plugged));
        let why = found.err().expect("ambiguous").to_string();
        assert!(why.contains("Line (Focusrite)"), "{why}");
    }

    #[test]
    fn a_backup_at_the_start_takes_no_device_of_another_bus() {
        let mut spec = route(vec![InputSpec::new("in", 0.0, vec![0])], 2);
        spec.buses[0].device = "Focusrite".into();
        spec.buses[0].backup = Some("USB".into());
        spec.buses[1].device = "Headset".into();
        // The later bus has it as its own.
        let why = |spec: &RouteSpec, plugged: &[&str]| {
            let found = find_buses(spec, look(plugged));
            found.err().expect("taken").to_string()
        };
        let taken = why(&spec, &["Headset (USB)"]);
        assert!(taken.contains("Focusrite"), "{taken}");
        assert!(
            taken.contains("its backup Headset (USB) belongs to bus A2"),
            "{taken}"
        );
        // The other one starts on the same backup.
        spec.buses[1].backup = Some("Boxes".into());
        let taken = why(&spec, &["Boxes (USB)"]);
        assert!(
            taken.contains("bus A2: its backup Boxes (USB) belongs to bus A1"),
            "{taken}"
        );
    }

    /// Supervises `running` until `there` holds and returns what changed up to then. A machine under
    /// load opens a device late, so the bound is far beyond what it takes: it only ends a test
    /// whose route never gets there.
    fn supervise_until(running: &mut Running, there: impl Fn(&Running) -> bool) -> Vec<Change> {
        let end = Instant::now() + Duration::from_secs(60);
        let mut told = Vec::new();
        loop {
            told.extend(running.supervise());
            if there(running) {
                return told;
            }
            assert!(Instant::now() < end, "never got there: {told:?}");
            std::thread::sleep(Duration::from_millis(50));
        }
    }

    #[test]
    fn a_bus_on_its_backup_is_shown_as_one_and_only_that_bus() {
        use pult_core::view::Desk as _;
        let spec = route(vec![InputSpec::new("in", 0.0, vec![0, 1])], 2);
        let mut running = Offline::new(&spec, 48_000, 2)
            .expect("the route builds")
            .into_running();
        let slot = |role, name: &str| {
            let (mixer, _handle) = Mixer::new(Vec::new(), 2);
            Slot::new(role, name, Feed::Bus(Box::new(mixer)), Instant::now())
        };
        // As a route has them: the inputs first, then the buses. Nothing is opened (no host).
        running.slots = vec![
            slot(Role::Input, "in"),
            slot(Role::Output, "Focusrite"),
            slot(Role::Output, "out 2"),
        ];
        running.slots[1].on_backup = true;
        assert_eq!(running.backup_for(0), Some("Focusrite"));
        assert_eq!(running.backup_for(1), None);
        assert_eq!(running.backup_for(2), None, "no such bus");
        let shown = running
            .apply(&pult_core::control::Command::Show)
            .expect("show")
            .join("\n");
        assert!(
            shown.contains("A1 out 1 (backup for Focusrite)  gain"),
            "{shown}"
        );
        assert!(shown.contains("A2 out 2  gain"), "{shown}");
        let view = crate::desk::EngineDesk::new(running, None).view();
        assert_eq!(view.buses[0].backup_for.as_deref(), Some("Focusrite"));
        assert_eq!(view.buses[1].backup_for, None);
    }

    #[test]
    fn supervise_until_waits_for_the_state_and_keeps_what_was_told() {
        let spec = route(vec![InputSpec::new("in", 0.0, vec![0])], 1);
        let offline = Offline::new(&spec, 48_000, 2).expect("the route builds");
        let mut running = offline.into_running();
        let looks = std::cell::Cell::new(0);
        running.untold = vec![Change::Back { label: "A1".into() }];
        let told = supervise_until(&mut running, |_| {
            looks.set(looks.get() + 1);
            looks.get() == 3
        });
        assert_eq!(looks.get(), 3);
        assert_eq!(told, [Change::Back { label: "A1".into() }]);
    }

    /// With real streams: a bus whose own device is not there starts on its backup, says so, and
    /// goes to its own one when that comes. Plays silence on the two outputs a measuring run may
    /// use.
    #[test]
    #[ignore = "needs Voicemeeter In 4 and In 5"]
    fn a_route_starts_on_the_backup() {
        let program = std::env::current_exe().expect("this program");
        let program = program.file_name().expect("a name").to_string_lossy();
        let mut input = InputSpec::new(program, 0.0, vec![0]);
        input.kind = InputKind::Process;
        let mut spec = route(vec![input], 1);
        spec.buses[0].device = "no such device".into();
        spec.buses[0].backup = Some("Voicemeeter In 5".into());
        let mut running = start(&spec).expect("the route starts");
        let told = running.supervise();
        assert!(matches!(told[..], [Change::Backup { .. }]), "{told:?}");
        assert!(told[0].to_string().starts_with("A1 no such device: "));
        std::thread::sleep(Duration::from_secs(2));
        assert_eq!(running.supervise(), [], "it plays on without a word");
        assert!(running.buses[0].present && running.slots[1].on_backup);
        assert_eq!(running.backup_for(0), Some("no such device"));
        // A device that is found from now on: for the route, its own one is plugged in.
        running.slots[1].wanted = "Voicemeeter In 4".into();
        let asked = Instant::now();
        let told = supervise_until(&mut running, |running| {
            running.buses[0].present && !running.slots[1].on_backup
        });
        assert!(asked.elapsed() >= slot::PROOF, "it proved itself first");
        assert!(matches!(told[..], [Change::Back { .. }]), "{told:?}");
        assert!(running.buses[0].device.contains("In 4"));
        assert!(running.buses[0].present && !running.slots[1].on_backup);
        assert_eq!(running.backup_for(0), None);
        assert_eq!(running.buses[0].outages, 0, "nothing was lost");
    }

    /// The whole way with real streams: the own device fails, the backup takes over, the own one
    /// proves itself and gets the bus back. Plays silence on the two outputs a measuring run may
    /// use.
    #[test]
    #[ignore = "needs Voicemeeter In 4 and In 5"]
    fn a_bus_goes_to_its_backup_and_back() {
        let program = std::env::current_exe().expect("this program");
        let program = program.file_name().expect("a name").to_string_lossy();
        let mut input = InputSpec::new(program, 0.0, vec![0]);
        input.kind = InputKind::Process;
        let mut spec = route(vec![input], 1);
        spec.buses[0].device = "Voicemeeter In 4".into();
        spec.buses[0].backup = Some("Voicemeeter In 5".into());
        let mut running = start(&spec).expect("the route starts");
        std::thread::sleep(Duration::from_secs(1));
        running.supervise();
        assert!(running.buses[0].present && !running.slots[1].on_backup);
        running.slots[1].lose();
        let lost = supervise_until(&mut running, |running| {
            running.buses[0].present && running.slots[1].on_backup
        });
        assert!(
            matches!(lost[..], [Change::Lost { .. }, Change::Backup { .. }]),
            "{lost:?}"
        );
        assert!(running.buses[0].present);
        assert!(running.buses[0].device.contains("In 5"));
        let back = supervise_until(&mut running, |running| {
            running.buses[0].present && !running.slots[1].on_backup
        });
        assert!(matches!(back[..], [Change::Back { .. }]), "{back:?}");
        assert!(running.buses[0].device.contains("In 4"));
        assert_eq!(running.buses[0].outages, 1);
    }

    #[test]
    fn rate_changed_names_both_rates_and_the_fix() {
        let message = Error::RateChanged {
            device: "Focusrite".into(),
            rate: 44_100,
            expected: 48_000,
        }
        .to_string();
        assert!(message.contains("Focusrite came back at 44100 Hz instead of 48000 Hz"));
        assert!(message.contains("default format"));
    }

    fn route(inputs: Vec<InputSpec>, buses: usize) -> RouteSpec {
        RouteSpec {
            inputs,
            buses: (1..=buses)
                .map(|i| BusSpec::new(format!("A{i}"), format!("out {i}")))
                .collect(),
            latency_ms: 40,
            scenes: Vec::new(),
            pfl: false,
            on_new_rate: OnNewRate::default(),
            vcas: Vec::new(),
            record_dir: None,
        }
    }

    #[test]
    fn a_scene_has_to_fit_the_route() {
        let mut spec = route(vec![InputSpec::new("in", 0.0, vec![0])], 1);
        spec.validate().expect("no scenes");
        let scene = |inputs, buses| SceneSpec {
            vcas: Vec::new(),
            name: "abend".into(),
            blend_ms: 0,
            inputs,
            buses,
        };
        let input = |input, buses| SceneInput {
            input,
            buses,
            ..SceneInput::default()
        };
        spec.scenes = vec![scene(vec![input(0, Some(vec![0]))], Vec::new())];
        spec.validate().expect("fits");
        for bad in [
            scene(vec![input(1, None)], Vec::new()),
            scene(vec![input(0, Some(vec![1]))], Vec::new()),
            scene(vec![input(0, Some(Vec::new()))], Vec::new()),
            scene(
                Vec::new(),
                vec![SceneBus {
                    bus: 1,
                    ..SceneBus::default()
                }],
            ),
        ] {
            spec.scenes = vec![bad];
            assert!(invalid(&spec).contains("scene \"abend\""));
        }
    }

    fn invalid(spec: &RouteSpec) -> String {
        match spec.validate() {
            Err(Error::InvalidRoute(why)) => why,
            other => panic!("expected an invalid route, got {other:?}"),
        }
    }

    #[test]
    fn validate_accepts_a_matrix_and_names_each_problem() {
        let ok = route(
            vec![
                InputSpec::new("cable", 0.0, vec![0, 1]),
                InputSpec::new("mic", -6.0, vec![1]),
            ],
            2,
        );
        assert!(ok.validate().is_ok());

        assert!(invalid(&route(Vec::new(), 1)).contains("at least one input"));
        assert!(invalid(&route(vec![InputSpec::new("a", 0.0, vec![0])], 0)).contains("bus"));
        assert!(invalid(&route(vec![InputSpec::new("a", 0.0, vec![])], 1)).contains("no bus"));
        assert!(invalid(&route(vec![InputSpec::new("a", 0.0, vec![2])], 2)).contains("only 2"));
        assert!(
            invalid(&route(vec![InputSpec::new("a", 0.0, vec![1, 1])], 2)).contains("A2 twice")
        );
        // What a scene sets is checked like what a profile sets, wherever the route comes from.
        let with_scene = |input: SceneInput, bus: SceneBus| {
            let mut spec = route(vec![InputSpec::new("a", 0.0, vec![0])], 1);
            spec.scenes = vec![SceneSpec {
                vcas: Vec::new(),
                name: "s".into(),
                inputs: vec![input],
                buses: vec![bus],
                ..SceneSpec::default()
            }];
            spec
        };
        let band = |settings: Vec<(usize, BandChange)>| {
            with_scene(
                SceneInput::default(),
                SceneBus {
                    eq: settings,
                    ..SceneBus::default()
                },
            )
        };
        let (one, two) = (BandChange::Gain(1.0), BandChange::Q(2.0));
        assert!(band(vec![(1, one), (1, two), (2, one)]).validate().is_ok());
        for bad in [
            vec![(EQ_BANDS, one)],
            vec![(0, BandChange::Gain(99.0))],
            vec![(0, BandChange::Q(f32::NAN))],
            vec![(0, one), (1, one), (0, two)],
        ] {
            assert!(invalid(&band(bad)).contains("does not fit"));
        }
        for amount in [11.0, -1.0, f32::NAN] {
            let scene = with_scene(
                SceneInput {
                    gate: Some(amount),
                    ..SceneInput::default()
                },
                SceneBus::default(),
            );
            assert!(invalid(&scene).contains("does not fit"), "{amount}");
        }
        let mut own = pult_core::own_values::OwnDynamics::default();
        own.apply(
            pult_core::own_values::DynamicsParam::CompRatio.change(99.0),
            0.0,
            0.0,
        );
        let scene = with_scene(
            SceneInput {
                own,
                ..SceneInput::default()
            },
            SceneBus::default(),
        );
        assert!(invalid(&scene).contains("does not fit"));
        let mut sharp = route(vec![InputSpec::new("a", 0.0, vec![0])], 1);
        sharp.buses[0].eq[2].q = 50.0;
        assert!(invalid(&sharp).contains("bus A1, band 3: the q of a band must be 0.1 to 10"));
        let loud = InputSpec {
            comp: 11.0,
            ..InputSpec::new("a", 0.0, vec![0])
        };
        assert!(invalid(&route(vec![loud], 1)).contains("comp must be 0 (off) to 10"));
    }
}
