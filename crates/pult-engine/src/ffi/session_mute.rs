//! Measurement M3 (`pult/programm-aus-dem-mithoeren-nehmen`): does muting a program's audio
//! session (`ISimpleAudioVolume::SetMute`, what the volume mixer does) also silence its process
//! capture? If the capture stays loud, pult can take a program out of what is heard and still
//! have its sound.
//!
//! By hand, on Windows with Voicemeeter, from the root of the repository:
//!
//! ```text
//! cargo test -p pult-engine --lib --locked session_mute::m3 -- --ignored --nocapture
//! ```
//!
//! Found on Windows 11 build 26300 (STEVESPC, 2026-12-24, five equal rounds): the mute silences
//! the capture too, -23 dB before and after, nothing while muted. So it is no way for pult.
//!
//! What it touches: only a program of its own. The test copies itself to [`HELPER`], and that
//! copy plays a tone on [`DEVICES`], which nobody listens to by agreement (README, "Bauen und
//! prüfen"); without one of them the test stops. Windows remembers a mute per program path,
//! hence the name no real program has. The mute is undone three times over: by a guard, also
//! on a panic; by the helper itself once this process is gone, however it ended; and by the
//! next run, which starts by clearing what an earlier one may have left.

use std::fmt;
use std::path::{Path, PathBuf};
use std::process::{Child, ChildStdin, Command, Stdio};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::{Duration, Instant};

use cpal::traits::{DeviceTrait, HostTrait};
use windows::Win32::Media::Audio::{
    IAudioSessionControl2, IAudioSessionManager2, IMMDeviceEnumerator, ISimpleAudioVolume,
    MMDeviceEnumerator,
};
use windows::Win32::System::Com::{CLSCTX_ALL, CoCreateInstance};
use windows::core::{HSTRING, Interface};

use super::Com;
use crate::process::ProcessStream;

/// The only devices this may play on.
const DEVICES: [&str; 2] = ["Voicemeeter In 4", "Voicemeeter In 5"];
/// The file name of the copy that plays the tone.
const HELPER: &str = "pult-m3-tone.exe";
/// Tells the copy which device to play on; without it the helper test does nothing.
const HELPER_DEVICE: &str = "PULT_M3_DEVICE";
const ROUNDS: usize = 5;
/// How long a change may take to reach the capture before it is measured.
const SETTLE: Duration = Duration::from_millis(500);
const WINDOW_SECS: f64 = 1.2;
/// What is left out at the start of a device recording: on STEVESPC it began with sound from
/// before the mute (about -34 dB over the whole window, the process capture at nothing).
const STALE_SECS: f64 = 0.2;
/// Below this a level counts as silence, above [`LOUD_DB`] as the tone (played at -20 dB, so
/// -23 dB RMS).
const SILENT_DB: f64 = -80.0;
const LOUD_DB: f64 = -40.0;
/// `CREATE_NEW_PROCESS_GROUP`: Ctrl+C reaches this process only, so the helper outlives it for
/// the moment it needs to undo the mute.
const NEW_GROUP: u32 = 0x200;

/// Whether `name` is one of [`DEVICES`], alone or followed by its driver in parentheses.
fn allowed(name: &str) -> bool {
    DEVICES.iter().any(|device| {
        name.strip_prefix(device)
            .is_some_and(|rest| rest.is_empty() || rest.starts_with(" ("))
    })
}

/// The levels of one state: what the process capture got, and what the endpoint played.
#[derive(Debug, Clone, Copy, PartialEq)]
struct Levels {
    capture: f64,
    endpoint: f64,
}

impl fmt::Display for Levels {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "capture {:7.1} dB, device {:7.1} dB",
            self.capture, self.endpoint
        )
    }
}

/// One round: before, while muted, after.
type Round = [Levels; 3];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Verdict {
    /// The capture is as loud as before: muting is a way for pult.
    StaysLoud,
    /// The capture is silent too: muting is no way.
    GoesSilent,
    /// Anything else, and rounds that disagree.
    Unclear,
    /// The tone was not there, or the mute did not silence the device: nothing was measured.
    Invalid,
}

fn judge(rounds: &[Round]) -> Verdict {
    let one = |[before, muted, after]: &Round| {
        let loud = |level: f64| level > LOUD_DB;
        let there = [before, after]
            .iter()
            .all(|l| loud(l.capture) && loud(l.endpoint));
        if !there || muted.endpoint > SILENT_DB {
            Verdict::Invalid
        } else if (muted.capture - before.capture).abs() < 1.0 {
            Verdict::StaysLoud
        } else if muted.capture < SILENT_DB {
            Verdict::GoesSilent
        } else {
            Verdict::Unclear
        }
    };
    let Some(first) = rounds.first().map(one) else {
        return Verdict::Invalid;
    };
    if rounds.iter().any(|r| one(r) == Verdict::Invalid) {
        Verdict::Invalid
    } else if rounds.iter().all(|r| one(r) == first) {
        first
    } else {
        Verdict::Unclear
    }
}

/// The sum of squares and the count of samples since it was last taken.
#[derive(Debug, Default)]
struct Meter(Mutex<(f64, u32)>);

impl Meter {
    fn add(&self, samples: &[f32]) {
        let mut sum = self.0.lock().expect("the meter");
        for sample in samples {
            sum.0 += f64::from(*sample).powi(2);
            sum.1 += 1;
        }
    }

    /// The RMS level in dB since the last call; nothing at all counts as silence.
    fn take(&self) -> f64 {
        let (squares, count) = std::mem::take(&mut *self.0.lock().expect("the meter"));
        (squares / f64::from(count.max(1)))
            .sqrt()
            .max(1e-10)
            .log10()
            * 20.0
    }
}

/// The volume of the audio sessions process `pid` has on endpoint `id`; none before it plays.
/// Needs [`Com`] on the calling thread.
fn volumes(id: &str, pid: u32) -> windows::core::Result<Vec<ISimpleAudioVolume>> {
    // SAFETY: COM is initialised on this thread (the caller's `Com`); the id lives across the
    // calls, and every index is below the count the enumerator itself gave.
    unsafe {
        let enumerator: IMMDeviceEnumerator =
            CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL)?;
        let device = enumerator.GetDevice(&HSTRING::from(id))?;
        let manager: IAudioSessionManager2 = device.Activate(CLSCTX_ALL, None)?;
        let sessions = manager.GetSessionEnumerator()?;
        let mut found = Vec::new();
        for index in 0..sessions.GetCount()? {
            let session: IAudioSessionControl2 = sessions.GetSession(index)?.cast()?;
            if session.GetProcessId()? == pid {
                found.push(session.cast()?);
            }
        }
        Ok(found)
    }
}

fn muted(volume: &ISimpleAudioVolume) -> windows::core::Result<bool> {
    // SAFETY: a plain call on a live session volume.
    unsafe { volume.GetMute() }.map(windows::core::BOOL::as_bool)
}

fn set_mute(volume: &ISimpleAudioVolume, mute: bool) -> windows::core::Result<()> {
    // SAFETY: a plain call on a live session volume; a null event context is allowed.
    unsafe { volume.SetMute(mute, std::ptr::null()) }
}

/// Puts the mute of a session back to what it was when dropped, also on a panic.
struct MuteGuard {
    volume: ISimpleAudioVolume,
    before: bool,
}

impl MuteGuard {
    fn new(volume: ISimpleAudioVolume) -> windows::core::Result<Self> {
        let before = muted(&volume)?;
        Ok(Self { volume, before })
    }
}

impl Drop for MuteGuard {
    fn drop(&mut self) {
        if let Err(err) = set_mute(&self.volume, self.before) {
            eprintln!("could not restore the mute of {HELPER}: {}", err.message());
        }
    }
}

/// The running copy; dropping it ends it and removes the file.
struct Helper {
    child: Child,
    /// The copy plays while this is open.
    stdin: Option<ChildStdin>,
    path: PathBuf,
}

impl Helper {
    fn start(device: &str) -> std::io::Result<Self> {
        use std::os::windows::process::CommandExt;

        let own = std::env::current_exe()?;
        let path = own.with_file_name(HELPER);
        // Fails while another run plays: the file is in use then.
        std::fs::copy(&own, &path)?;
        let started = Command::new(&path)
            .args([
                "--exact",
                "ffi::session_mute::m3_helper_plays_a_tone",
                "--ignored",
                "--nocapture",
            ])
            .env(HELPER_DEVICE, device)
            .stdin(Stdio::piped())
            .stdout(Stdio::null())
            .creation_flags(NEW_GROUP)
            .spawn();
        match started {
            Ok(mut child) => Ok(Self {
                stdin: child.stdin.take(),
                child,
                path,
            }),
            Err(err) => {
                let _ = std::fs::remove_file(&path);
                Err(err)
            }
        }
    }
}

impl Drop for Helper {
    fn drop(&mut self) {
        drop(self.stdin.take());
        let until = Instant::now() + Duration::from_secs(5);
        while Instant::now() < until && matches!(self.child.try_wait(), Ok(None)) {
            thread::sleep(Duration::from_millis(20));
        }
        let _ = self.child.kill();
        let _ = self.child.wait();
        remove(&self.path);
    }
}

/// Removes the copy; Windows may hold the file for a moment after the program ended.
fn remove(path: &Path) {
    for _ in 0..20 {
        if std::fs::remove_file(path).is_ok() {
            return;
        }
        thread::sleep(Duration::from_millis(100));
    }
    eprintln!("could not remove {}", path.display());
}

/// The full name and the endpoint id of the first output of [`DEVICES`] that is there. Asks on a
/// thread of its own: cpal sets COM up on the thread that calls it, in a way [`Com`] then refuses.
fn find_device() -> Result<(String, String), String> {
    thread::spawn(look_for_device)
        .join()
        .map_err(|_| "looking for the device failed".to_owned())?
}

fn look_for_device() -> Result<(String, String), String> {
    let outputs = cpal::default_host()
        .output_devices()
        .map_err(|err| format!("listing the outputs: {err}"))?;
    for device in outputs {
        let name = device.to_string();
        if allowed(&name) {
            let id = device.id().map_err(|err| format!("{name}: {err}"))?;
            return Ok((name, id.id().to_owned()));
        }
    }
    Err(format!(
        "none of the outputs {DEVICES:?} is here, and M3 plays on no other device"
    ))
}

/// The tone of the measurement, played by the copy the measurement starts; not a test.
#[test]
#[ignore = "the helper of the measurement M3, started by it"]
fn m3_helper_plays_a_tone() {
    let Ok(name) = std::env::var(HELPER_DEVICE) else {
        return;
    };
    let (found, id) = find_device().expect("a device M3 may play on");
    assert_eq!(found, name, "the device the measurement chose");
    let tone = crate::play_tone(&found, 440.0, -20.0).expect("the tone");
    // Until the measurement closes the pipe, or is gone.
    let _ = std::io::copy(&mut std::io::stdin(), &mut std::io::sink());
    // On a thread without the COM cpal set up here for the tone.
    let unmuted = thread::spawn(move || {
        let _com = Com::init().expect("COM");
        for volume in volumes(&id, std::process::id()).expect("the sessions of the helper") {
            set_mute(&volume, false).expect("unmuting the helper");
        }
    })
    .join();
    drop(tone);
    assert!(unmuted.is_ok(), "the helper is unmuted");
}

/// The measurement; the module says how to run it.
#[test]
#[ignore = "needs Voicemeeter (In 4 or In 5) and the Windows audio service"]
fn m3_muting_a_program_and_its_capture() {
    let (name, id) = find_device().unwrap_or_else(|why| panic!("{why}"));
    let version = Command::new("cmd").args(["/c", "ver"]).output();
    println!(
        "{}",
        version.map_or_else(
            |err| format!("Windows version unknown: {err}"),
            |out| String::from_utf8_lossy(&out.stdout).trim().to_owned()
        )
    );
    println!("device: {name}");

    // Dropped in reverse: the mute goes back while the helper still runs.
    let _com = Com::init().expect("COM");
    let helper = Helper::start(&name).expect("starting the helper");
    let pid = helper.child.id();
    let until = Instant::now() + Duration::from_secs(10);
    let volume = loop {
        let mut found = volumes(&id, pid).expect("listing the audio sessions");
        if found.len() == 1 {
            break found.remove(0);
        }
        assert!(found.is_empty(), "the helper has more than one session");
        assert!(Instant::now() < until, "the helper does not play");
        thread::sleep(Duration::from_millis(50));
    };
    if muted(&volume).expect("reading the mute") {
        println!("{HELPER} was still muted from an earlier run; clearing that");
        set_mute(&volume, false).expect("unmuting the helper");
    }
    let guard = MuteGuard::new(volume.clone()).expect("reading the mute");

    let meter = Arc::new(Meter::default());
    let failed = Arc::new(Mutex::new(None));
    let _capture = ProcessStream::start(
        pid,
        48_000,
        {
            let meter = Arc::clone(&meter);
            move |samples| meter.add(samples)
        },
        {
            let failed = Arc::clone(&failed);
            move |why| *failed.lock().expect("the fault") = Some(why)
        },
    )
    .expect("capturing the helper");

    let measure = |mute: bool| {
        set_mute(&volume, mute).expect("setting the mute");
        assert_eq!(muted(&volume).expect("reading the mute"), mute);
        thread::sleep(SETTLE);
        meter.take();
        let source = format!("{}{name}", crate::LOOPBACK_PREFIX);
        let played = crate::record(&source, WINDOW_SECS, || true).expect("recording the device");
        let capture = meter.take();
        assert_eq!(*failed.lock().expect("the fault"), None, "the capture");
        let endpoint = Meter::default();
        #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
        let stale = (STALE_SECS * f64::from(played.sample_rate)) as usize;
        let from = (stale * usize::from(played.channels)).min(played.samples.len());
        endpoint.add(&played.samples[from..]);
        Levels {
            capture,
            endpoint: endpoint.take(),
        }
    };
    let mut rounds = Vec::new();
    for number in 1..=ROUNDS {
        let round = [measure(false), measure(true), measure(false)];
        println!("round {number} before: {}", round[0]);
        println!("round {number} muted:  {}", round[1]);
        println!("round {number} after:  {}", round[2]);
        rounds.push(round);
    }
    let verdict = judge(&rounds);
    println!("verdict: {verdict:?}");

    let before = guard.before;
    drop(guard);
    let now = muted(&volume).expect("reading the mute");
    println!("mute of {HELPER}: before {before}, now {now}");
    assert_eq!(now, before, "the mute is back to what it was");
    assert_ne!(verdict, Verdict::Invalid, "nothing was measured");
}

#[test]
fn m3_plays_on_the_two_agreed_devices_only() {
    assert!(allowed("Voicemeeter In 4"));
    assert!(allowed("Voicemeeter In 5 (VB-Audio Voicemeeter VAIO)"));
    for other in [
        "Voicemeeter In 1 (VB-Audio Voicemeeter VAIO)",
        "Voicemeeter In 40 (VB-Audio Voicemeeter VAIO)",
        "Voicemeeter Input (VB-Audio Voicemeeter VAIO)",
        "CABLE Input (VB-Audio Virtual Cable)",
        "Speakers (Voicemeeter In 4)",
        "",
    ] {
        assert!(!allowed(other), "{other}");
    }
}

#[test]
fn m3_judges_only_what_was_measured() {
    let level = |capture, endpoint| Levels { capture, endpoint };
    let on = level(-23.0, -23.0);
    let loud = [on, level(-23.1, -200.0), on];
    let silent = [on, level(-200.0, -200.0), on];
    let quieter = [on, level(-45.0, -200.0), on];
    assert_eq!(judge(&[loud, loud, loud]), Verdict::StaysLoud);
    assert_eq!(judge(&[silent, silent, silent]), Verdict::GoesSilent);
    assert_eq!(judge(&[quieter]), Verdict::Unclear);
    assert_eq!(judge(&[loud, silent]), Verdict::Unclear);
    // The mute did nothing, the tone was missing, the tone did not come back, no round.
    assert_eq!(judge(&[loud, [on, on, on]]), Verdict::Invalid);
    let off = level(-200.0, -200.0);
    assert_eq!(judge(&[[off, off, off]]), Verdict::Invalid);
    assert_eq!(judge(&[[on, off, off]]), Verdict::Invalid);
    assert_eq!(judge(&[]), Verdict::Invalid);
}

#[test]
fn m3_meters_the_level_since_the_last_look() {
    let meter = Meter::default();
    meter.add(&[0.1, -0.1, 0.1, -0.1]);
    assert!((meter.take() + 20.0).abs() < 1e-3);
    assert!(meter.take() < SILENT_DB, "nothing came since");
}
