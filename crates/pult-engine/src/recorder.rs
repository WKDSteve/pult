//! Recording what a bus plays into a WAV file while the route runs.
//!
//! The callback of the bus hands its output to a tape (`pult_core::tape`); a thread of the
//! recording takes it from there and writes 24-bit WAV. A recording starts only when somebody
//! asks for it, never overwrites a file, brings its header up to date all the time (so a file whose
//! program died can still be read), goes on in a second file where a WAV file is full, and ends by
//! itself, saying why, when the disk gets full or cannot be written.

use std::fmt::Write as _;
use std::fs::{File, OpenOptions};
use std::io::{ErrorKind, Seek, SeekFrom, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex, PoisonError};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

use pult_core::Mixer;
use pult_core::tape::{Piece, TapeReel, TapeSwitch, tape};
use pult_core::view::{RecordingView, recorded};
use pult_core::wav::{BYTES_24, HEADER_LEN, header_24, to_24};

#[cfg(windows)]
use crate::ffi as system;
#[cfg(unix)]
use crate::ffi_unix as system;
use crate::{Change, Running};

const GIB: u64 = 1024 * 1024 * 1024;

/// How often the thread looks for new sound.
const EVERY: Duration = Duration::from_millis(50);
/// How often the header is brought up to date: what a program that dies loses at most.
const HEADER_EVERY: Duration = Duration::from_millis(250);
/// How long the end waits for the callback to say where it is: a bus without a device has none.
const STOP_WAIT: Duration = Duration::from_millis(300);
/// How many names are tried before a folder counts as full of recordings of the same second.
const MOST_NAMES: u32 = 1000;

/// Seconds of sound the tape of a bus holds while its thread waits for the disk.
const TAPE_S: usize = 4;

/// Puts a tape at the end of `mixer`, which plays `channels` at `rate`, and returns its recorder.
pub(crate) fn attach(mixer: &mut Mixer, channels: usize, rate: u32) -> Recorder {
    // Room for stereo at least: the bus may move to a device with more channels than its own.
    let samples = rate as usize * channels.max(2) * TAPE_S;
    let (tap, reel, switch) = tape(samples);
    mixer.set_tape(tap);
    Recorder::new(switch, reel, rate)
}

impl Running {
    /// The recording of bus `bus`, while there is one.
    #[must_use]
    pub fn recording(&self, bus: usize) -> Option<RecordingView> {
        let progress = self.recorders.get(bus)?.progress()?;
        Some(RecordingView {
            seconds: progress.seconds,
            missing_s: progress.missing_s,
            file: progress.file(),
        })
    }

    /// Starts to record bus `bus` or ends that, and says into which file.
    pub(crate) fn record_bus(&mut self, bus: usize, on: bool) -> Result<Vec<String>, String> {
        let (Some(recorder), Some(running)) = (self.recorders.get_mut(bus), self.buses.get(bus))
        else {
            return Err(format!("there is no bus {}", bus + 1));
        };
        let name = &running.name;
        if on {
            let path = recorder.start(name, self.spec.record_dir.as_deref())?;
            return Ok(vec![format!("{name}: records into {}", path.display())]);
        }
        let Some(progress) = recorder.stop() else {
            return Err(format!("{name} is not recorded"));
        };
        Ok(vec![format!("{name}: {}", progress.said())])
    }

    /// The recordings that ended by themselves since the last call.
    pub(crate) fn ended_recordings(&mut self) -> Vec<Change> {
        let mut changes = Vec::new();
        for (recorder, bus) in self.recorders.iter_mut().zip(&self.buses) {
            if let Some((progress, why)) = recorder.ended() {
                changes.push(Change::Recording {
                    reason: format!(
                        "{}: the recording ended, {why}; {}",
                        bus.name,
                        progress.said()
                    ),
                });
            }
        }
        changes
    }

    /// Ends every recording and waits until its file is closed.
    pub(crate) fn end_recordings(&mut self) {
        for recorder in &mut self.recorders {
            recorder.stop();
        }
        for recorder in &mut self.recorders {
            recorder.finish();
        }
    }
}

/// What a recording may use.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Limits {
    /// Free space a start needs, in bytes.
    pub(crate) start_free: u64,
    /// Free space below which a recording ends.
    pub(crate) stop_free: u64,
    /// The most sound in one file, in bytes: a WAV file counts them in 32 bits.
    pub(crate) most_data: u64,
    /// How often the free space is looked at.
    pub(crate) space_every: Duration,
    /// The free space for the user where a folder is, in bytes.
    pub(crate) free: fn(&Path) -> Result<u64, String>,
}

impl Default for Limits {
    fn default() -> Self {
        Self {
            start_free: 2 * GIB,
            stop_free: GIB,
            most_data: u64::from(u32::MAX) - 1024,
            space_every: Duration::from_secs(5),
            free: system::free_space,
        }
    }
}

/// What the thread of a recording tells the control thread.
#[derive(Debug, Default)]
struct Told {
    /// Frames written, silence for missing ones included.
    frames: AtomicU64,
    /// Frames that were missing and are silence in the file.
    missing: AtomicU64,
    /// The user or the route ends it.
    stopping: AtomicBool,
    /// The file that is written now.
    path: Mutex<PathBuf>,
}

impl Told {
    fn now_in(&self, file: PathBuf) {
        *self.path.lock().unwrap_or_else(PoisonError::into_inner) = file;
    }

    fn path(&self) -> PathBuf {
        let path = self.path.lock().unwrap_or_else(PoisonError::into_inner);
        path.clone()
    }
}

/// How a recording looks while it runs.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Progress {
    /// Its length so far in seconds.
    pub(crate) seconds: f64,
    /// Seconds that were missing and are silence in it.
    pub(crate) missing_s: f64,
    /// The file that is written now.
    pub(crate) path: PathBuf,
}

impl Progress {
    /// The name of its file. The folder stays out of what is shown: it goes to other devices too.
    fn file(&self) -> String {
        let file = self.path.file_name().unwrap_or_default();
        file.to_string_lossy().into_owned()
    }

    /// Its length and its file, and what is missing in it.
    fn said(&self) -> String {
        let mut said = format!("{} recorded in {}", recorded(self.seconds), self.file());
        if self.missing_s > 0.0 {
            let _ = write!(
                said,
                " ({:.2} s in it are silence: the disk was too slow)",
                self.missing_s
            );
        }
        said
    }
}

/// A thread that writes, and what it returns: the reel for the next recording, and why it ended by
/// itself if it did.
type Writing = JoinHandle<(TapeReel, Option<String>)>;

/// The recorder of one bus.
#[derive(Debug)]
pub(crate) struct Recorder {
    switch: TapeSwitch,
    /// Here while nothing is recorded, else with the thread.
    reel: Option<TapeReel>,
    writing: Option<Writing>,
    told: Arc<Told>,
    rate: u32,
    pub(crate) limits: Limits,
}

impl Recorder {
    /// The recorder at the end of the tape of a bus that plays at `rate`.
    pub(crate) fn new(switch: TapeSwitch, reel: TapeReel, rate: u32) -> Self {
        Self {
            switch,
            reel: Some(reel),
            writing: None,
            told: Arc::default(),
            rate,
            limits: Limits::default(),
        }
    }

    /// Whether it records and nobody asked it to stop.
    pub(crate) fn is_recording(&self) -> bool {
        self.writing.is_some() && !self.told.stopping.load(Ordering::Relaxed)
    }

    /// How far the recording is; `None` while there is none.
    pub(crate) fn progress(&self) -> Option<Progress> {
        self.is_recording().then(|| self.so_far())
    }

    fn so_far(&self) -> Progress {
        #[allow(clippy::cast_precision_loss)]
        let seconds = |frames: &AtomicU64| {
            frames.load(Ordering::Relaxed) as f64 / f64::from(self.rate.max(1))
        };
        Progress {
            seconds: seconds(&self.told.frames),
            missing_s: seconds(&self.told.missing),
            path: self.told.path(),
        }
    }

    /// Starts to record the bus `name` into a new file in `dir`, or, without one, in the folder
    /// `pult` of the user's music.
    pub(crate) fn start(&mut self, name: &str, dir: Option<&str>) -> Result<PathBuf, String> {
        if self.is_recording() {
            return Err(format!(
                "{name} is recorded already, into {}",
                self.told.path().display()
            ));
        }
        // The one before may still write its last block.
        self.finish();
        let dir = folder(dir)?;
        let free = (self.limits.free)(&dir)
            .map_err(|why| format!("the free space of {} is unknown: {why}", dir.display()))?;
        if free < self.limits.start_free {
            return Err(format!(
                "{} has {} free, a recording needs {} to start",
                dir.display(),
                gigabytes(free),
                gigabytes(self.limits.start_free)
            ));
        }
        let stem = format!("{} {}", file_name_of(name), system::local_time().stamp());
        let (file, path) = new_file(&dir, &stem)?;
        let Some(reel) = self.reel.take() else {
            return Err("the recorder of this bus is gone; start the route again".to_owned());
        };
        let told = Arc::new(Told {
            path: Mutex::new(path.clone()),
            ..Told::default()
        });
        let scribe = Scribe {
            reel,
            session: self.switch.start(),
            take: Take::new(file, path.clone(), self.rate),
            on: false,
            dir,
            stem,
            part: 1,
            limits: self.limits,
            told: Arc::clone(&told),
            bytes: Vec::new(),
        };
        self.told = told;
        let spawned = std::thread::Builder::new()
            .name("pult recorder".to_owned())
            .spawn(move || scribe.run());
        match spawned {
            Ok(thread) => {
                self.writing = Some(thread);
                Ok(path)
            }
            Err(err) => {
                self.switch.stop();
                Err(format!("no thread to record with: {err}"))
            }
        }
    }

    /// Asks the recording to end; it does within a moment, without the caller waiting. Returns
    /// what it has so far, `None` when there is none.
    pub(crate) fn stop(&mut self) -> Option<Progress> {
        let progress = self.progress()?;
        self.told.stopping.store(true, Ordering::Relaxed);
        self.switch.stop();
        Some(progress)
    }

    /// Collects a recording whose thread is done. When it ended by itself: how far it got, and why.
    pub(crate) fn ended(&mut self) -> Option<(Progress, String)> {
        if !self.writing.as_ref()?.is_finished() {
            return None;
        }
        self.finish().map(|why| (self.so_far(), why))
    }

    /// Ends the recording, if there is one, and waits until its file is closed.
    pub(crate) fn finish(&mut self) -> Option<String> {
        let writing = self.writing.take()?;
        self.told.stopping.store(true, Ordering::Relaxed);
        self.switch.stop();
        match writing.join() {
            Ok((reel, why)) => {
                self.reel = Some(reel);
                why
            }
            Err(_) => Some("its thread failed".to_owned()),
        }
    }
}

impl Drop for Recorder {
    fn drop(&mut self) {
        self.finish();
    }
}

/// One file that is written.
#[derive(Debug)]
struct Take {
    file: File,
    path: PathBuf,
    rate: u32,
    channels: usize,
    /// Bytes of sound in it.
    data: u64,
}

impl Take {
    fn new(file: File, path: PathBuf, rate: u32) -> Self {
        Self {
            file,
            path,
            rate,
            channels: 0,
            data: 0,
        }
    }

    /// Writes the header for what is in the file now and goes back to its end.
    fn header(&mut self) -> std::io::Result<()> {
        let channels = u16::try_from(self.channels).unwrap_or(u16::MAX);
        let data = u32::try_from(self.data).unwrap_or(u32::MAX);
        self.file.seek(SeekFrom::Start(0))?;
        self.file.write_all(&header_24(self.rate, channels, data))?;
        self.file
            .seek(SeekFrom::Start(HEADER_LEN as u64 + self.data))?;
        Ok(())
    }

    fn write(&mut self, bytes: &[u8]) -> std::io::Result<()> {
        self.file.write_all(bytes)?;
        self.data += bytes.len() as u64;
        Ok(())
    }

    /// Closes the file; one without sound goes away again, it is this recording's own.
    fn close(mut self) -> std::io::Result<()> {
        if self.data == 0 {
            drop(self.file);
            return std::fs::remove_file(&self.path);
        }
        self.header()?;
        if self.data % 2 == 1 {
            // Chunks are padded to an even length.
            self.file.write_all(&[0])?;
        }
        // Not flushed to the disk: that can take longer than the tape holds, and the next file waits.
        Ok(())
    }
}

/// What the thread of a recording works on.
struct Scribe {
    reel: TapeReel,
    session: u32,
    take: Take,
    /// The tape is inside this recording.
    on: bool,
    dir: PathBuf,
    /// What the names of its files begin with.
    stem: String,
    part: u32,
    limits: Limits,
    told: Arc<Told>,
    /// The bytes of one block, kept to be used again.
    bytes: Vec<u8>,
}

impl Scribe {
    fn run(mut self) -> (TapeReel, Option<String>) {
        let why = self.write_all().err();
        let closed = self.take.close();
        // A file that cannot be written has said so already.
        let why = why.or_else(|| closed.err().map(|err| format!("closing the file: {err}")));
        (self.reel, why)
    }

    /// Writes until the recording ends; an error says why it ends by itself.
    fn write_all(&mut self) -> Result<(), String> {
        let mut block = Vec::new();
        let (mut header_at, mut space_at) = (Instant::now(), Instant::now());
        let mut stop_at = None;
        loop {
            while let Some(piece) = self.reel.next(&mut block) {
                match piece {
                    Piece::Start { session, channels } => {
                        self.on = session == self.session;
                        if self.on {
                            self.begin(channels)?;
                        }
                    }
                    Piece::Sound if self.on => self.sound(&block)?,
                    Piece::Gap { frames } if self.on => self.silence(frames)?,
                    Piece::Stop if self.on => return Ok(()),
                    Piece::Sound | Piece::Gap { .. } | Piece::Stop => {}
                }
                if space_at.elapsed() >= self.limits.space_every {
                    self.look_at_space()?;
                    space_at = Instant::now();
                }
            }
            if header_at.elapsed() >= HEADER_EVERY && self.take.channels > 0 {
                self.take.header().map_err(|err| failed(&err))?;
                header_at = Instant::now();
            }
            if space_at.elapsed() >= self.limits.space_every {
                self.look_at_space()?;
                space_at = Instant::now();
            }
            if self.told.stopping.load(Ordering::Relaxed) {
                let since = *stop_at.get_or_insert_with(Instant::now);
                if since.elapsed() >= STOP_WAIT {
                    return Ok(());
                }
                std::thread::sleep(EVERY / 5);
            } else {
                std::thread::sleep(EVERY);
            }
        }
    }

    fn look_at_space(&self) -> Result<(), String> {
        let free = (self.limits.free)(&self.dir)
            .map_err(|why| format!("the free space is unknown: {why}"))?;
        if free < self.limits.stop_free {
            return Err(format!(
                "only {} are free on the disk, it ends below {}",
                gigabytes(free),
                gigabytes(self.limits.stop_free)
            ));
        }
        Ok(())
    }

    /// The sound comes with `channels` from here on: in the file there is, or in the next one
    /// when that has another count.
    fn begin(&mut self, channels: usize) -> Result<(), String> {
        if self.take.channels == channels {
            return Ok(());
        }
        if self.take.channels != 0 {
            self.next_file()?;
        }
        self.take.channels = channels;
        self.take.header().map_err(|err| failed(&err))
    }

    /// Closes the file and goes on in a new one.
    fn next_file(&mut self) -> Result<(), String> {
        self.part += 1;
        let (file, path) = new_file(&self.dir, &format!("{} part {}", self.stem, self.part))?;
        self.told.now_in(path.clone());
        let (channels, rate) = (self.take.channels, self.take.rate);
        let full = std::mem::replace(&mut self.take, Take::new(file, path, rate));
        full.close().map_err(|err| failed(&err))?;
        self.take.channels = channels;
        self.take.header().map_err(|err| failed(&err))
    }

    fn sound(&mut self, samples: &[f32]) -> Result<(), String> {
        let mut bytes = std::mem::take(&mut self.bytes);
        bytes.clear();
        for &sample in samples {
            bytes.extend_from_slice(&to_24(sample));
        }
        let written = self.bytes_out(&bytes);
        self.bytes = bytes;
        written
    }

    fn silence(&mut self, frames: u64) -> Result<(), String> {
        const CHUNK: u64 = 4096;
        let frame = self.frame_len();
        let zeros = vec![0; usize::try_from(CHUNK.min(frames) * frame).unwrap_or(0)];
        let mut left = frames;
        while left > 0 {
            let now = left.min(CHUNK);
            let len = usize::try_from(now * frame).unwrap_or(0);
            self.bytes_out(&zeros[..len])?;
            left -= now;
        }
        self.told.missing.fetch_add(frames, Ordering::Relaxed);
        Ok(())
    }

    fn frame_len(&self) -> u64 {
        (self.take.channels * BYTES_24).max(1) as u64
    }

    /// Writes whole frames, into the next file where this one is full.
    fn bytes_out(&mut self, mut bytes: &[u8]) -> Result<(), String> {
        let frame = self.frame_len();
        while !bytes.is_empty() {
            let room = self.limits.most_data.saturating_sub(self.take.data) / frame * frame;
            if room == 0 {
                self.next_file()?;
                continue;
            }
            let now = usize::try_from(room).unwrap_or(usize::MAX).min(bytes.len());
            self.take.write(&bytes[..now]).map_err(|err| failed(&err))?;
            let frames = now as u64 / frame;
            self.told.frames.fetch_add(frames, Ordering::Relaxed);
            bytes = &bytes[now..];
        }
        Ok(())
    }
}

fn failed(err: &std::io::Error) -> String {
    format!("the file cannot be written: {err}")
}

fn gigabytes(bytes: u64) -> String {
    #[allow(clippy::cast_precision_loss)]
    let gib = bytes as f64 / GIB as f64;
    format!("{gib:.1} GB")
}

/// The folder recordings go to: `wanted`, else `pult` in the user's music. Made when only its last
/// part is missing; nothing is written anywhere else instead.
fn folder(wanted: Option<&str>) -> Result<PathBuf, String> {
    let dir = match wanted {
        Some(dir) => {
            let dir = PathBuf::from(dir);
            if !dir.is_absolute() {
                return Err(format!(
                    "record_dir \"{}\" is no full path of a folder",
                    dir.display()
                ));
            }
            dir
        }
        None => system::music_folder()
            .map_err(|why| format!("your music folder is not known ({why}); set record_dir"))?
            .join("pult"),
    };
    match std::fs::create_dir(&dir) {
        Err(err) if err.kind() != ErrorKind::AlreadyExists => Err(format!(
            "the folder {} cannot be made: {err}",
            dir.display()
        )),
        _ if !dir.is_dir() => Err(format!("{} is no folder", dir.display())),
        _ => Ok(dir),
    }
}

/// A new file `<stem>.wav` in `dir`, or `<stem>-2.wav` and so on when that is taken; never one that
/// is there.
fn new_file(dir: &Path, stem: &str) -> Result<(File, PathBuf), String> {
    for number in 1..=MOST_NAMES {
        let mut name = stem.to_owned();
        if number > 1 {
            let _ = write!(name, "-{number}");
        }
        let path = dir.join(name + ".wav");
        match OpenOptions::new().write(true).create_new(true).open(&path) {
            Ok(file) => return Ok((file, path)),
            Err(err) if err.kind() == ErrorKind::AlreadyExists => {}
            Err(err) => return Err(format!("{} cannot be made: {err}", path.display())),
        }
    }
    Err(format!("{} is full of files named {stem}", dir.display()))
}

/// `name` as the beginning of a file name that every system takes.
fn file_name_of(name: &str) -> String {
    let mut clean: String = name
        .chars()
        .map(|c| match c {
            '<' | '>' | ':' | '"' | '/' | '\\' | '|' | '?' | '*' => '_',
            c if c.is_control() => '_',
            c => c,
        })
        .take(64)
        .collect();
    // Windows drops dots and spaces at the end, and a dot in front hides a file elsewhere.
    clean.truncate(clean.trim_end_matches(['.', ' ']).len());
    let clean = clean.trim_start_matches(['.', ' ']);
    if clean.is_empty() {
        return "bus".to_owned();
    }
    // Windows takes what stands before the first dot for the device of that name.
    let base = clean.split('.').next().unwrap_or(clean).trim_end();
    if is_device_name(base) {
        return format!("_{clean}");
    }
    clean.to_owned()
}

fn is_device_name(base: &str) -> bool {
    let upper = base.to_uppercase();
    if ["CON", "PRN", "AUX", "NUL", "CONIN$", "CONOUT$"].contains(&upper.as_str()) {
        return true;
    }
    ["COM", "LPT"].into_iter().any(|port| {
        upper.strip_prefix(port).is_some_and(|number| {
            let mut chars = number.chars();
            matches!(
                (chars.next(), chars.next()),
                (Some('0'..='9' | '\u{b9}' | '\u{b2}' | '\u{b3}'), None)
            )
        })
    })
}

/// A date and time of day where the user is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct LocalTime {
    pub(crate) year: i32,
    pub(crate) month: u32,
    pub(crate) day: u32,
    pub(crate) hour: u32,
    pub(crate) minute: u32,
    pub(crate) second: u32,
}

impl LocalTime {
    /// `2026-12-25 14-30-05`: sorts by time, and has no colon, which Windows does not take.
    fn stamp(self) -> String {
        format!(
            "{:04}-{:02}-{:02} {:02}-{:02}-{:02}",
            self.year, self.month, self.day, self.hour, self.minute, self.second
        )
    }
}

#[cfg(test)]
mod tests {
    use std::sync::atomic::AtomicU32;

    use pult_core::wav::Wav;

    use super::*;
    use crate::{Offline, profile};

    const RATE: u32 = 48_000;
    const PERIOD: usize = 480;

    /// A folder of its own that goes with the test.
    struct Folder(PathBuf);

    impl Folder {
        fn new() -> Self {
            static NEXT: AtomicU32 = AtomicU32::new(0);
            let number = NEXT.fetch_add(1, Ordering::Relaxed);
            let name = format!("pult-recorder-{}-{number}", std::process::id());
            let dir = std::env::temp_dir().join(name);
            std::fs::create_dir_all(&dir).expect("a folder in the temp folder");
            Self(dir)
        }

        fn text(&self) -> &str {
            self.0.to_str().expect("a temp folder in UTF-8")
        }

        /// The names in it, sorted.
        fn names(&self) -> Vec<String> {
            let entries = std::fs::read_dir(&self.0).expect("reads");
            let mut names: Vec<String> = entries
                .map(|entry| {
                    entry
                        .expect("reads")
                        .file_name()
                        .to_string_lossy()
                        .into_owned()
                })
                .collect();
            names.sort();
            names
        }

        fn wav(&self, name: &str) -> Wav {
            Wav::decode(&std::fs::read(self.0.join(name)).expect("reads")).expect("is a WAV file")
        }
    }

    impl Drop for Folder {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    /// Plenty of space, whatever the disk of the test has.
    #[allow(clippy::unnecessary_wraps)] // It stands in for a call that can fail.
    fn plenty(_: &Path) -> Result<u64, String> {
        Ok(100 * GIB)
    }

    fn limits() -> Limits {
        Limits {
            free: plenty,
            ..Limits::default()
        }
    }

    /// A bus fed by one input, recording into `dir`.
    fn bus(dir: &Folder) -> Offline {
        let text = format!(
            "record_dir = '{}'\n[[bus]]\nname = \"A1\"\ndevice = \"out\"\n\
             [[input]]\ndevice = \"in\"\nbuses = [\"A1\"]\n",
            dir.text()
        );
        let spec = profile::parse(&text).expect("the profile is valid");
        let mut offline = Offline::new(&spec, RATE, 2).expect("the route builds");
        offline.running().recorders[0].limits = limits();
        offline
    }

    /// Plays `periods` callbacks of a ramp that never repeats and returns what the bus put out.
    fn play(offline: &mut Offline, periods: usize, frame: &mut u32) -> Vec<f32> {
        let mut heard = Vec::new();
        for _ in 0..periods {
            let mut feed = Vec::with_capacity(PERIOD * 2);
            for _ in 0..PERIOD {
                *frame = (*frame + 1) % RATE;
                #[allow(clippy::cast_precision_loss)]
                let left = *frame as f32 / RATE as f32 * 0.5;
                feed.extend([left, -left / 3.0]);
            }
            heard.extend_from_slice(&offline.process(&[&feed], PERIOD)[0]);
        }
        heard
    }

    /// A tape with its recorder, without a bus.
    fn bare(samples: usize, limits: Limits) -> (pult_core::tape::TapeTap, Recorder) {
        let (tap, reel, switch) = tape(samples);
        let mut recorder = Recorder::new(switch, reel, RATE);
        recorder.limits = limits;
        (tap, recorder)
    }

    fn until(what: &str, mut done: impl FnMut() -> bool) {
        let since = Instant::now();
        while !done() {
            assert!(since.elapsed() < Duration::from_secs(20), "never {what}");
            std::thread::sleep(Duration::from_millis(10));
        }
    }

    #[test]
    fn the_file_holds_every_sample_the_bus_played_and_nothing_else() {
        let dir = Folder::new();
        let mut offline = bus(&dir);
        let mut frame = 0;
        play(&mut offline, 20, &mut frame);
        assert!(offline.running().recording(0).is_none());
        let said = offline.running().record_bus(0, true).expect("starts");
        assert!(said[0].contains(dir.text()), "{said:?}");
        let heard = play(&mut offline, 100, &mut frame);
        let running = offline.running();
        assert!(running.recording(0).is_some());
        let twice = running.record_bus(0, true).unwrap_err();
        assert!(twice.contains("recorded already"), "{twice}");
        let said = running.record_bus(0, false).expect("ends");
        assert!(said[0].contains("recorded in A1 20"), "{said:?}");
        assert!(running.recording(0).is_none());
        assert!(running.record_bus(0, false).is_err());
        play(&mut offline, 20, &mut frame);
        offline.running().end_recordings();

        let names = dir.names();
        assert_eq!(names.len(), 1, "{names:?}");
        assert!(names[0].starts_with("A1 20"), "{names:?}");
        let wav = dir.wav(&names[0]);
        assert_eq!((wav.sample_rate, wav.channels), (RATE, 2));
        assert_eq!(wav.samples.len(), heard.len());
        assert!(heard.iter().any(|sample| sample.abs() > 0.1), "it plays");
        for (at, (written, played)) in wav.samples.iter().zip(&heard).enumerate() {
            assert!((written - played).abs() <= 1.0 / 8_388_608.0, "sample {at}");
        }
    }

    #[test]
    fn a_second_recording_of_the_bus_has_its_own_file_and_only_its_own_sound() {
        let dir = Folder::new();
        let mut offline = bus(&dir);
        let mut frame = 0;
        let mut heard = Vec::new();
        for periods in [30, 50] {
            offline.running().record_bus(0, true).expect("starts");
            heard.push(play(&mut offline, periods, &mut frame).len());
            offline.running().record_bus(0, false).expect("ends");
            play(&mut offline, 10, &mut frame);
        }
        offline.running().end_recordings();
        let mut lengths: Vec<usize> = dir
            .names()
            .iter()
            .map(|name| dir.wav(name).samples.len())
            .collect();
        lengths.sort_unstable();
        assert_eq!(lengths, heard);
    }

    #[test]
    fn what_an_ended_recording_left_on_the_tape_is_not_in_the_next() {
        let dir = Folder::new();
        let (mut tap, mut recorder) = bare(10_000, limits());
        // As when the disk ended it: the callback went on for a moment, and nobody read that.
        recorder.switch.start();
        tap.feed(&[0.5; 400], 2);
        recorder.switch.stop();
        tap.feed(&[0.5; 400], 2);
        recorder.start("A1", Some(dir.text())).expect("starts");
        tap.feed(&[0.25; 100], 2);
        recorder.stop();
        tap.feed(&[0.75; 100], 2);
        assert_eq!(recorder.finish(), None);
        assert_eq!(dir.wav(&dir.names()[0]).samples, [0.25; 100]);
    }

    #[test]
    fn a_route_that_goes_closes_its_recording() {
        let dir = Folder::new();
        let mut offline = bus(&dir);
        offline.running().record_bus(0, true).expect("starts");
        let heard = play(&mut offline, 40, &mut 0);
        drop(offline);
        assert_eq!(dir.wav(&dir.names()[0]).samples.len(), heard.len());
    }

    #[test]
    fn the_file_reads_while_it_is_written() {
        let dir = Folder::new();
        let (mut tap, mut recorder) = bare(10_000, limits());
        let path = recorder.start("A1", Some(dir.text())).expect("starts");
        tap.feed(&[0.25; 2000], 2);
        // As after a crash: nobody closed it.
        until("a header for what is there", || {
            let bytes = std::fs::read(&path).expect("reads");
            Wav::decode(&bytes).is_ok_and(|wav| wav.samples.len() == 2000)
        });
        assert!(recorder.is_recording());
    }

    #[test]
    fn a_file_that_is_there_is_never_touched() {
        let dir = Folder::new();
        std::fs::write(dir.0.join("take.wav"), b"precious").expect("writes");
        let (_, second) = new_file(&dir.0, "take").expect("another name");
        let (_, third) = new_file(&dir.0, "take").expect("another name");
        assert_eq!(second, dir.0.join("take-2.wav"));
        assert_eq!(third, dir.0.join("take-3.wav"));
        let old = std::fs::read(dir.0.join("take.wav")).expect("reads");
        assert_eq!(old, b"precious");
    }

    #[test]
    fn a_disk_that_is_nearly_full_starts_nothing_and_ends_what_runs() {
        static FREE: AtomicU64 = AtomicU64::new(2 * GIB - 1);
        let dir = Folder::new();
        let limits = Limits {
            free: |_| Ok(FREE.load(Ordering::Relaxed)),
            space_every: Duration::from_millis(1),
            ..Limits::default()
        };
        let (mut tap, mut recorder) = bare(10_000, limits);
        let why = recorder.start("A1", Some(dir.text())).unwrap_err();
        assert!(why.contains("needs 2.0 GB"), "{why}");
        assert_eq!(dir.names(), [""; 0]);

        FREE.store(2 * GIB, Ordering::Relaxed);
        recorder.start("A1", Some(dir.text())).expect("starts");
        tap.feed(&[0.25; 200], 2);
        until("written", || {
            recorder.progress().is_some_and(|now| now.seconds > 0.0)
        });
        FREE.store(GIB, Ordering::Relaxed);
        std::thread::sleep(EVERY * 3);
        assert!(recorder.ended().is_none(), "a GB is enough to go on");
        FREE.store(GIB - 1, Ordering::Relaxed);
        let mut ended = None;
        until("ended", || {
            ended = recorder.ended();
            ended.is_some()
        });
        let (_, why) = ended.expect("ended");
        assert!(why.contains("ends below 1.0 GB"), "{why}");
        assert!(!recorder.is_recording());
        assert!(recorder.ended().is_none(), "said once");
        // What it has stays, and the next one can start.
        assert_eq!(dir.wav(&dir.names()[0]).samples.len(), 200);
        FREE.store(2 * GIB, Ordering::Relaxed);
        recorder
            .start("A1", Some(dir.text()))
            .expect("starts again");
    }

    #[test]
    fn without_a_word_on_the_free_space_nothing_starts() {
        let dir = Folder::new();
        let limits = Limits {
            free: |_| Err("no idea".to_owned()),
            ..Limits::default()
        };
        let (_tap, mut recorder) = bare(100, limits);
        let why = recorder.start("A1", Some(dir.text())).unwrap_err();
        assert!(why.contains("unknown: no idea"), "{why}");
        assert_eq!(dir.names(), [""; 0]);
    }

    #[test]
    fn a_file_that_cannot_be_written_ends_the_recording_with_a_reason() {
        let dir = Folder::new();
        let path = dir.0.join("locked.wav");
        std::fs::write(&path, b"").expect("writes");
        let (mut tap, reel, mut switch) = tape(100);
        let session = switch.start();
        tap.feed(&[0.5; 20], 2);
        let scribe = Scribe {
            reel,
            session,
            // Opened to read only: every write fails.
            take: Take::new(File::open(&path).expect("opens"), path, RATE),
            on: false,
            dir: dir.0.clone(),
            stem: "locked".to_owned(),
            part: 1,
            limits: limits(),
            told: Arc::default(),
            bytes: Vec::new(),
        };
        let (_, why) = scribe.run();
        let why = why.expect("a reason");
        assert!(why.contains("cannot be written"), "{why}");
    }

    #[test]
    fn a_full_file_goes_on_in_the_next_without_a_sample_missing() {
        let dir = Folder::new();
        let limits = Limits {
            // Room for 100 frames of stereo, and a part of one.
            most_data: 100 * 6 + 5,
            ..limits()
        };
        let (mut tap, mut recorder) = bare(10_000, limits);
        recorder.start("A1", Some(dir.text())).expect("starts");
        let sound: Vec<f32> = (0..500_u16).map(|i| f32::from(i) / 512.0).collect();
        tap.feed(&sound, 2);
        // The device came back with one channel: that is another file too.
        tap.feed(&sound[..51], 1);
        recorder.stop();
        assert_eq!(recorder.finish(), None);
        let wavs: Vec<Wav> = dir.names().iter().map(|name| dir.wav(name)).collect();
        let shapes: Vec<_> = wavs
            .iter()
            .map(|wav| (wav.channels, wav.samples.len()))
            .collect();
        // Sorted by name: " part N" comes before ".wav".
        assert_eq!(shapes, [(2, 200), (2, 100), (1, 51), (2, 200)]);
        let stereo = [&wavs[3], &wavs[0], &wavs[1]];
        let all: Vec<f32> = stereo.iter().flat_map(|wav| wav.samples.clone()).collect();
        assert_eq!(all, sound);
        assert_eq!(wavs[2].samples, sound[..51]);
    }

    #[test]
    fn what_the_disk_was_too_slow_for_is_silence_and_is_said() {
        let dir = Folder::new();
        let (mut tap, mut recorder) = bare(200, limits());
        // The tape is full before anyone reads it: 100 frames fit, 50 are missing.
        let session = recorder.switch.start();
        tap.feed(&[0.5; 200], 2);
        tap.feed(&[0.5; 100], 2);
        let (file, path) = new_file(&dir.0, "slow").expect("a file");
        let told = Arc::new(Told::default());
        let scribe = Scribe {
            reel: recorder.reel.take().expect("the reel"),
            session,
            take: Take::new(file, path, RATE),
            on: false,
            dir: dir.0.clone(),
            stem: "slow".to_owned(),
            part: 1,
            limits: limits(),
            told: Arc::clone(&told),
            bytes: Vec::new(),
        };
        let writing = std::thread::spawn(move || scribe.run());
        until("read", || told.frames.load(Ordering::Relaxed) == 100);
        tap.feed(&[0.25; 20], 2);
        recorder.switch.stop();
        tap.feed(&[0.25; 20], 2);
        let (_, why) = writing.join().expect("ends");
        assert_eq!(why, None);
        assert_eq!(told.missing.load(Ordering::Relaxed), 50);
        let samples = dir.wav("slow.wav").samples;
        assert_eq!(samples.len(), 200 + 100 + 20);
        assert!(samples[200..300].iter().all(|&sample| sample == 0.0));
        assert!(
            samples[300..]
                .iter()
                .all(|&sample| (sample - 0.25).abs() < 1e-6)
        );
    }

    #[test]
    fn a_recording_without_sound_leaves_no_file() {
        let dir = Folder::new();
        let (_tap, mut recorder) = bare(100, limits());
        recorder.start("A1", Some(dir.text())).expect("starts");
        assert_eq!(dir.names().len(), 1);
        recorder.stop();
        assert_eq!(recorder.finish(), None);
        assert_eq!(dir.names(), [""; 0]);
    }

    #[test]
    fn a_folder_is_made_but_never_replaced_by_another() {
        let dir = Folder::new();
        let new = dir.0.join("takes");
        assert_eq!(folder(new.to_str()), Ok(new.clone()));
        assert!(new.is_dir());
        assert_eq!(folder(new.to_str()), Ok(new));
        assert!(folder(Some("takes")).unwrap_err().contains("no full path"));
        let deep = dir.0.join("not there").join("takes");
        assert!(
            folder(deep.to_str())
                .unwrap_err()
                .contains("cannot be made")
        );
        let file = dir.0.join("file");
        std::fs::write(&file, b"x").expect("writes");
        assert!(folder(file.to_str()).unwrap_err().contains("no folder"));
    }

    #[test]
    fn a_bus_name_becomes_a_file_name_every_system_takes() {
        for (name, file) in [
            ("A1", "A1"),
            ("Kopfhörer links", "Kopfhörer links"),
            ("a/b\\c:d*e?f\"g<h>i|j", "a_b_c_d_e_f_g_h_i_j"),
            ("tab\there", "tab_here"),
            ("dots...", "dots"),
            ("dot and space. . ", "dot and space"),
            ("..\\..\\up", "_.._up"),
            (".hidden", "hidden"),
            ("...", "bus"),
            ("", "bus"),
            ("CON", "_CON"),
            ("con", "_con"),
            ("Nul.tar", "_Nul.tar"),
            ("AUX .x", "_AUX .x"),
            ("COM1", "_COM1"),
            ("lpt\u{b2}", "_lpt\u{b2}"),
            ("CONSOLE", "CONSOLE"),
            ("COM10", "COM10"),
        ] {
            assert_eq!(file_name_of(name), file, "{name:?}");
        }
        let long = file_name_of(&"ü".repeat(300));
        assert_eq!(long.chars().count(), 64);
    }

    #[test]
    fn the_system_says_the_free_space_and_the_time() {
        let free = system::free_space(&std::env::temp_dir()).expect("the temp folder has a disk");
        assert!(free > 0);
        assert!(system::free_space(Path::new("no such folder at all")).is_err());
        // A machine without a music folder says so; one that has it names a full path.
        match system::music_folder() {
            Ok(music) => assert!(music.is_absolute() && music.is_dir(), "{}", music.display()),
            Err(why) => assert!(!why.is_empty()),
        }
        let now = system::local_time();
        assert!(now.year >= 2026 && (1..=12).contains(&now.month) && (1..=31).contains(&now.day));
        let time = LocalTime {
            year: 2026,
            month: 1,
            day: 2,
            hour: 3,
            minute: 4,
            second: 5,
        };
        assert_eq!(time.stamp(), "2026-01-02 03-04-05");
    }
}
