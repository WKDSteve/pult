//! Recording what a bus plays into a WAV file while the route runs, or every input of it into a
//! file of its own.
//!
//! The callback of the bus hands its output to a tape (`pult_core::tape`), or its inputs side by
//! side (`pult_core::tracks`); a thread of the recording takes it from there and writes 24-bit WAV. A recording starts only when somebody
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
use pult_core::tracks::TracksDesk;
use pult_core::view::{Rec, RecordingView, recorded};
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

/// The number of the one recording a tape of inputs has.
const TRACKS_SESSION: u32 = 1;

/// Seconds of sound the tape of a bus holds while its thread waits for the disk.
const TAPE_S: usize = 4;

/// Puts a tape at the end of `mixer`, which plays `channels` at `rate`, and returns its recorder.
pub(crate) fn attach(mixer: &mut Mixer, channels: usize, rate: u32) -> Recorder {
    // Room for stereo at least: the bus may move to a device with more channels than its own.
    let samples = rate as usize * channels.max(2) * TAPE_S;
    let (tap, reel, switch) = tape(samples);
    mixer.set_tape(tap);
    let mut recorder = Recorder::new(switch, reel, rate);
    recorder.tracks = Some(mixer.open_tracks());
    recorder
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

    /// Starts to record bus `bus` or ends that, and says into which files.
    pub(crate) fn record_bus(&mut self, bus: usize, rec: Rec) -> Result<Vec<String>, String> {
        let (Some(recorder), Some(running)) = (self.recorders.get_mut(bus), self.buses.get(bus))
        else {
            return Err(format!("there is no bus {}", bus + 1));
        };
        let name = &running.name;
        let dir = self.spec.record_dir.as_deref();
        match rec {
            Rec::Mix => {
                let path = recorder.start(name, dir)?;
                return Ok(vec![format!("{name}: records into {}", path.display())]);
            }
            Rec::Tracks => {
                let routed = |input: &crate::RunningInput| {
                    let mut routes = input.routes.iter();
                    routes.any(|route| route.bus == bus && route.is_routed())
                };
                let inputs = self.inputs.iter().enumerate();
                let inputs: Vec<(usize, &str)> = inputs
                    .filter(|(_, input)| routed(input))
                    .map(|(index, input)| (index, input.name.as_str()))
                    .collect();
                let paths = recorder.start_tracks(name, &inputs, dir)?;
                let mut said = vec![format!(
                    "{name}: records {} into a file of its own each",
                    match inputs.len() {
                        1 => "1 input".to_owned(),
                        count => format!("{count} inputs"),
                    }
                )];
                said.extend(paths.iter().map(|path| path.display().to_string()));
                return Ok(said);
            }
            Rec::Off => {}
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
    /// The file that is written now, the first of them when there are several.
    path: Mutex<PathBuf>,
    /// How many files are written beside that one.
    more: usize,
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
    /// The file that is written now, the first of them when there are several.
    pub(crate) path: PathBuf,
    /// How many files are written beside that one.
    pub(crate) more: usize,
}

impl Progress {
    /// The name of its file. The folder stays out of what is shown: it goes to other devices too.
    fn file(&self) -> String {
        let file = self.path.file_name().unwrap_or_default();
        let file = file.to_string_lossy();
        match self.more {
            0 => file.into_owned(),
            more => format!("{file} and {more} more"),
        }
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
    /// Where the inputs of the bus are taken apart; a recording without a bus has none.
    tracks: Option<TracksDesk>,
    /// Ends the recording of the inputs that runs.
    tracks_switch: Option<TapeSwitch>,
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
            tracks: None,
            tracks_switch: None,
            writing: None,
            told: Arc::default(),
            rate,
            limits: Limits::default(),
        }
    }

    /// The input `input` of the bus has so many channels now: its next file, too.
    pub(crate) fn set_channels(&mut self, input: usize, channels: usize) {
        if let Some(desk) = &mut self.tracks {
            desk.set_channels(input, channels);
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
            more: self.told.more,
        }
    }

    /// Starts to record the bus `name` into a new file in `dir`, or, without one, in the folder
    /// `pult` of the user's music.
    pub(crate) fn start(&mut self, name: &str, dir: Option<&str>) -> Result<PathBuf, String> {
        let dir = self.ready(name, dir)?;
        let stem = format!("{} {}", file_name_of(name), system::local_time().stamp());
        let take = Take::new(&dir, stem, self.rate, None)?;
        let path = take.path.clone();
        let Some(reel) = self.reel.take() else {
            return Err("the recorder of this bus is gone; start the route again".to_owned());
        };
        let session = self.switch.start();
        self.write(reel, session, vec![take], dir)?;
        Ok(path)
    }

    /// Starts to record `inputs` of the bus `name` (index and name) into a new file each. They
    /// begin and end together and are equally long.
    pub(crate) fn start_tracks(
        &mut self,
        name: &str,
        inputs: &[(usize, &str)],
        dir: Option<&str>,
    ) -> Result<Vec<PathBuf>, String> {
        if inputs.is_empty() {
            return Err(format!("no input is routed to {name}"));
        }
        let dir = self.ready(name, dir)?;
        let Some(desk) = &mut self.tracks else {
            return Err(format!("the inputs of {name} cannot be recorded apart"));
        };
        let indices: Vec<usize> = inputs.iter().map(|(index, _)| *index).collect();
        let (reel, switch, channels) = desk
            .start(&indices, self.rate as usize * TAPE_S)
            .map_err(|why| format!("{name}: {why}"))?;
        let stem = format!("{} {}", file_name_of(name), system::local_time().stamp());
        let mut takes: Vec<Take> = Vec::with_capacity(inputs.len());
        let mut at = 0;
        for ((_, input), channels) in inputs.iter().zip(channels) {
            let stem = format!("{stem} {}", file_name_of(input));
            match Take::new(&dir, stem, self.rate, Some((at, channels))) {
                Ok(take) => takes.push(take),
                Err(why) => {
                    // All of them or none: these are empty, and this recording's own.
                    switch.stop();
                    for take in takes {
                        let _ = take.close();
                    }
                    return Err(why);
                }
            }
            at += channels;
        }
        let paths = takes.iter().map(|take| take.path.clone()).collect();
        self.tracks_switch = Some(switch);
        self.write(reel, TRACKS_SESSION, takes, dir)?;
        Ok(paths)
    }

    /// Checks that a recording can start now and says in which folder.
    fn ready(&mut self, name: &str, dir: Option<&str>) -> Result<PathBuf, String> {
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
        Ok(dir)
    }

    /// Starts the thread that writes recording `session` from `reel` into `takes`.
    fn write(
        &mut self,
        reel: TapeReel,
        session: u32,
        takes: Vec<Take>,
        dir: PathBuf,
    ) -> Result<(), String> {
        let told = Arc::new(Told {
            path: Mutex::new(takes[0].path.clone()),
            more: takes.len() - 1,
            ..Told::default()
        });
        let scribe = Scribe {
            reel,
            session,
            takes,
            width: 0,
            on: false,
            dir,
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
                Ok(())
            }
            Err(err) => {
                self.switch_off();
                Err(format!("no thread to record with: {err}"))
            }
        }
    }

    fn switch_off(&mut self) {
        self.switch.stop();
        if let Some(switch) = self.tracks_switch.take() {
            switch.stop();
        }
    }

    /// Asks the recording to end; it does within a moment, without the caller waiting. Returns
    /// what it has so far, `None` when there is none.
    pub(crate) fn stop(&mut self) -> Option<Progress> {
        let progress = self.progress()?;
        self.told.stopping.store(true, Ordering::Relaxed);
        self.switch_off();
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
        self.switch_off();
        match writing.join() {
            Ok((reel, why)) => {
                // The tape of the inputs is made anew every time; that of the bus stays.
                self.reel.get_or_insert(reel);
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
    /// What the names of its parts begin with.
    stem: String,
    rate: u32,
    /// Its first channel in what is on the tape.
    at: usize,
    channels: usize,
    /// It holds all that is on the tape, however many channels that has.
    whole: bool,
    /// Bytes of sound in it.
    data: u64,
}

impl Take {
    /// A new file for the channels `(first, count)` of the tape, or for all of them.
    fn new(
        dir: &Path,
        stem: String,
        rate: u32,
        channels: Option<(usize, usize)>,
    ) -> Result<Self, String> {
        let (file, path) = new_file(dir, &stem)?;
        let (at, count) = channels.unwrap_or_default();
        Ok(Self {
            file,
            path,
            stem,
            rate,
            at,
            channels: count,
            whole: channels.is_none(),
            data: 0,
        })
    }

    fn frame_len(&self) -> u64 {
        (self.channels * BYTES_24).max(1) as u64
    }

    fn frames(&self) -> u64 {
        self.data / self.frame_len()
    }

    /// Lets go of everything behind `frames`.
    fn cut(&mut self, frames: u64) -> std::io::Result<()> {
        let data = frames * self.frame_len();
        if data < self.data {
            self.file.set_len(HEADER_LEN as u64 + data)?;
            self.data = data;
        }
        Ok(())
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
    /// Its files, never none. They are equally long at any time.
    takes: Vec<Take>,
    /// Channels per frame on the tape; 0 before the first.
    width: usize,
    /// The tape is inside this recording.
    on: bool,
    dir: PathBuf,
    part: u32,
    limits: Limits,
    told: Arc<Told>,
    /// The bytes of one block, kept to be used again.
    bytes: Vec<u8>,
}

impl Scribe {
    fn run(mut self) -> (TapeReel, Option<String>) {
        let mut why = self.write_all().err();
        // A disk that failed may have stopped between two files.
        let shortest = self.takes.iter().map(Take::frames).min().unwrap_or(0);
        for mut take in self.takes {
            let closed = take.cut(shortest).and_then(|()| take.close());
            // A file that cannot be written has said so already.
            why = why.or_else(|| closed.err().map(|err| format!("closing the file: {err}")));
        }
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
                    Piece::Sound if self.on => {
                        let frames = block.len() / self.width.max(1);
                        self.put(Some(&block), frames as u64)?;
                    }
                    Piece::Gap { frames } if self.on => {
                        self.put(None, frames)?;
                        self.told.missing.fetch_add(frames, Ordering::Relaxed);
                    }
                    Piece::Stop if self.on => return Ok(()),
                    Piece::Sound | Piece::Gap { .. } | Piece::Stop => {}
                }
                if space_at.elapsed() >= self.limits.space_every {
                    self.look_at_space()?;
                    space_at = Instant::now();
                }
            }
            if header_at.elapsed() >= HEADER_EVERY && self.width > 0 {
                self.headers()?;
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

    fn headers(&mut self) -> Result<(), String> {
        for take in &mut self.takes {
            take.header().map_err(|err| failed(&err))?;
        }
        Ok(())
    }

    /// The sound comes with `channels` from here on: in the files there are, or in the next ones
    /// when they have another count.
    fn begin(&mut self, channels: usize) -> Result<(), String> {
        if self.width == channels {
            return Ok(());
        }
        if self.width != 0 {
            self.next_files()?;
        }
        self.width = channels;
        for take in self.takes.iter_mut().filter(|take| take.whole) {
            take.channels = channels;
        }
        self.headers()
    }

    /// Closes the files and goes on in new ones, all at the same place.
    fn next_files(&mut self) -> Result<(), String> {
        self.part += 1;
        // All the new ones before an old one goes: they stay equally long when this fails.
        let mut next = Vec::with_capacity(self.takes.len());
        for take in &self.takes {
            let stem = format!("{} part {}", take.stem, self.part);
            match new_file(&self.dir, &stem) {
                Ok((file, path)) => next.push(Take {
                    file,
                    path,
                    stem: take.stem.clone(),
                    data: 0,
                    ..*take
                }),
                Err(why) => {
                    for empty in next {
                        let _ = empty.close();
                    }
                    return Err(why);
                }
            }
        }
        self.told.now_in(next[0].path.clone());
        let mut closed = Ok(());
        for full in std::mem::replace(&mut self.takes, next) {
            closed = closed.and(full.close());
        }
        closed.map_err(|err| failed(&err))?;
        self.headers()
    }

    /// Writes `frames` whole frames, silence without a `block`: every file its channels, and all go
    /// on in the next ones where one is full.
    fn put(&mut self, block: Option<&[f32]>, frames: u64) -> Result<(), String> {
        /// Silence is written in pieces of this many frames.
        const CHUNK: u64 = 4096;
        let mut done = 0;
        while done < frames {
            let most = self.limits.most_data;
            let room = |take: &Take| most.saturating_sub(take.data) / take.frame_len();
            let room = self.takes.iter().map(room).min().unwrap_or(0);
            if room == 0 {
                self.next_files()?;
                continue;
            }
            let mut now = room.min(frames - done);
            if block.is_none() {
                now = now.min(CHUNK);
            }
            for take in &mut self.takes {
                self.bytes.clear();
                if let Some(block) = block {
                    #[allow(clippy::cast_possible_truncation)] // Both are inside the block.
                    let (from, count) = (done as usize, now as usize);
                    let rows = block.chunks_exact(self.width).skip(from).take(count);
                    for sample in rows.flat_map(|row| &row[take.at..take.at + take.channels]) {
                        self.bytes.extend_from_slice(&to_24(*sample));
                    }
                } else {
                    let len = usize::try_from(now * take.frame_len()).unwrap_or(0);
                    self.bytes.resize(len, 0);
                }
                take.write(&self.bytes).map_err(|err| failed(&err))?;
            }
            self.told.frames.fetch_add(now, Ordering::Relaxed);
            done += now;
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
        let said = offline.running().record_bus(0, Rec::Mix).expect("starts");
        assert!(said[0].contains(dir.text()), "{said:?}");
        let heard = play(&mut offline, 100, &mut frame);
        let running = offline.running();
        assert!(running.recording(0).is_some());
        let twice = running.record_bus(0, Rec::Mix).unwrap_err();
        assert!(twice.contains("recorded already"), "{twice}");
        let said = running.record_bus(0, Rec::Off).expect("ends");
        assert!(said[0].contains("recorded in A1 20"), "{said:?}");
        assert!(running.recording(0).is_none());
        assert!(running.record_bus(0, Rec::Off).is_err());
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

    /// Two inputs on a bus, one of them quiet and the other to one side, and a third that is not
    /// routed to it; recording into `dir`.
    fn band(dir: &Folder) -> Offline {
        let text = format!(
            "record_dir = '{}'\n[[bus]]\nname = \"A1\"\ndevice = \"out\"\ngain_db = -20\n\
             [[bus]]\nname = \"B1\"\ndevice = \"other\"\n\
             [[input]]\ndevice = \"Mic: one\"\nbuses = [\"A1\"]\ngain_db = -40\n\
             [[input]]\ndevice = \"unused\"\nbuses = [\"B1\"]\n\
             [[input]]\ndevice = \"Guitar\"\nbuses = [\"A1\"]\npan = -1\n",
            dir.text()
        );
        let spec = profile::parse(&text).expect("the profile is valid");
        let mut offline = Offline::new(&spec, RATE, 2).expect("the route builds");
        offline.running().recorders[0].limits = limits();
        offline
    }

    /// Plays `periods` callbacks: the same ramp on every input, and nothing on those that are gone.
    fn play_band(offline: &mut Offline, periods: usize, frame: &mut u32, gone: &[usize]) {
        for _ in 0..periods {
            let mut feed = Vec::with_capacity(PERIOD * 2);
            for _ in 0..PERIOD {
                *frame += 1;
                #[allow(clippy::cast_precision_loss)]
                let left = 0.1 + (*frame % 4_000) as f32 / 10_000.0;
                feed.extend([left, -left / 3.0]);
            }
            let feeds: Vec<&[f32]> = (0..3)
                .map(|input| {
                    if gone.contains(&input) {
                        &[]
                    } else {
                        &feed[..]
                    }
                })
                .collect();
            offline.process(&feeds, PERIOD);
        }
    }

    #[test]
    fn an_input_that_came_back_with_one_channel_is_recorded_with_one() {
        let dir = Folder::new();
        let mut offline = band(&dir);
        play_band(&mut offline, 20, &mut 0, &[]);
        offline.return_at(2, RATE, 1).expect("rebuilt");
        play_band(&mut offline, 20, &mut 0, &[2]);
        let running = offline.running();
        running.record_bus(0, Rec::Tracks).expect("starts");
        play_band(&mut offline, 20, &mut 0, &[]);
        let running = offline.running();
        running.record_bus(0, Rec::Off).expect("ends");
        play_band(&mut offline, 20, &mut 0, &[]);
        offline.running().end_recordings();
        let names = dir.names();
        let channels = |name: &str| dir.wav(name).channels;
        assert!(names[0].ends_with(" Guitar.wav"), "{names:?}");
        assert_eq!((channels(&names[0]), channels(&names[1])), (1, 2));
    }

    #[test]
    fn every_input_of_a_bus_has_its_own_file_and_they_fit_on_top_of_each_other() {
        let dir = Folder::new();
        let mut offline = band(&dir);
        let mut frame = 0;
        play_band(&mut offline, 200, &mut frame, &[]);
        let said = offline
            .running()
            .record_bus(0, Rec::Tracks)
            .expect("starts");
        assert!(said[0].contains("records 2 inputs"), "{said:?}");
        assert_eq!(said.len(), 3, "{said:?}");
        play_band(&mut offline, 100, &mut frame, &[]);
        let view = offline.running().recording(0).expect("it records");
        assert!(view.file.contains("Mic_ one.wav and 1 more"), "{view:?}");
        // The guitar goes for a second and comes back.
        play_band(&mut offline, 100, &mut frame, &[2]);
        play_band(&mut offline, 300, &mut frame, &[]);
        offline.running().record_bus(0, Rec::Off).expect("ends");
        play_band(&mut offline, 20, &mut frame, &[]);
        offline.running().end_recordings();

        let names = dir.names();
        assert_eq!(names.len(), 2, "{names:?}");
        assert!(names[0].ends_with(" Guitar.wav"), "{names:?}");
        assert!(names[1].ends_with(" Mic_ one.wav"), "{names:?}");
        let (guitar, mic) = (dir.wav(&names[0]), dir.wav(&names[1]));
        for wav in [&guitar, &mic] {
            assert_eq!((wav.sample_rate, wav.channels), (RATE, 2));
            assert_eq!(wav.samples.len(), 500 * PERIOD * 2);
        }
        // Before the outage both hold the same sound at the same place, with fader and pan of
        // neither the input nor the bus in it.
        let before = 100 * PERIOD * 2;
        assert_eq!(guitar.samples[..before], mic.samples[..before]);
        let loudest = |wav: &Wav, from: usize, to: usize| {
            let part = wav.samples[from * PERIOD * 2..to * PERIOD * 2].iter();
            part.fold(0.0_f32, |most, sample| most.max(sample.abs()))
        };
        // The ramp goes up to 0.5; where it falls back the filter of the resampler swings over.
        let most = loudest(&mic, 0, 100);
        assert!((0.48..0.6).contains(&most), "{most}");
        assert!(loudest(&guitar, 150, 200) < 1e-6, "gone");
        assert!(loudest(&mic, 150, 200) > 0.4, "it plays on");
        assert!(loudest(&guitar, 400, 500) > 0.4, "it is back");
        // And both can start anew, as the one or the other.
        offline.running().record_bus(0, Rec::Mix).expect("starts");
        play_band(&mut offline, 10, &mut frame, &[]);
        offline.running().record_bus(0, Rec::Off).expect("ends");
        play_band(&mut offline, 1, &mut frame, &[]);
        offline
            .running()
            .record_bus(0, Rec::Tracks)
            .expect("starts");
        play_band(&mut offline, 10, &mut frame, &[]);
        let twice = offline.running().record_bus(0, Rec::Mix).unwrap_err();
        assert!(twice.contains("recorded already"), "{twice}");
        drop(offline);
        let lengths = dir
            .names()
            .into_iter()
            .map(|name| dir.wav(&name).samples.len());
        let mut lengths: Vec<usize> = lengths.collect();
        lengths.sort_unstable();
        let short = 10 * PERIOD * 2;
        assert_eq!(lengths, [short, short, short, 50 * short, 50 * short]);
    }

    /// A long callback is mixed in several pieces, and each lands at its own place in the track.
    #[test]
    fn a_long_callback_is_whole_in_the_tracks() {
        const LONG: usize = 2_400;
        let dir = Folder::new();
        let mut offline = band(&dir);
        let feed = vec![0.25_f32; LONG * 2];
        let play = |offline: &mut Offline, times: usize| {
            for _ in 0..times {
                offline.process(&[&feed, &feed, &feed], LONG);
            }
        };
        play(&mut offline, 60);
        offline
            .running()
            .record_bus(0, Rec::Tracks)
            .expect("starts");
        play(&mut offline, 5);
        drop(offline);
        for name in dir.names() {
            let samples = dir.wav(&name).samples;
            assert_eq!(samples.len(), 5 * LONG * 2);
            assert!(samples.iter().all(|s| (s - 0.25).abs() < 0.01), "{name}");
        }
    }

    #[test]
    fn a_muted_input_is_silent_on_its_track_and_one_that_is_soloed_away_is_not() {
        let dir = Folder::new();
        let mut offline = band(&dir);
        let mut frame = 0;
        let mute = |offline: &mut Offline, muted| {
            let controls = &offline.running().inputs[0].controls;
            controls.muted.store(muted, Ordering::Relaxed);
        };
        let solo = &offline.running().inputs[2].controls;
        solo.soloed_out.store(true, Ordering::Relaxed);
        play_band(&mut offline, 200, &mut frame, &[]);
        offline
            .running()
            .record_bus(0, Rec::Tracks)
            .expect("starts");
        mute(&mut offline, true);
        play_band(&mut offline, 10, &mut frame, &[]);
        mute(&mut offline, false);
        play_band(&mut offline, 10, &mut frame, &[]);
        drop(offline);
        let names = dir.names();
        let (guitar, mic) = (dir.wav(&names[0]), dir.wav(&names[1]));
        let period = PERIOD * 2;
        assert!(mic.samples[period..10 * period].iter().all(|s| *s == 0.0));
        assert_eq!(mic.samples[11 * period..], guitar.samples[11 * period..]);
        assert!(guitar.samples[..period].iter().any(|s| *s > 0.05));
    }

    #[test]
    fn a_bus_without_inputs_or_without_a_device_starts_no_tracks() {
        let dir = Folder::new();
        let mut offline = band(&dir);
        let route = |offline: &mut Offline, input: usize| {
            let route = &offline.running().inputs[input].routes[0];
            route.routed.store(false, Ordering::Release);
        };
        // Nobody calls back: so many wait, and no more.
        let mut why = None;
        for _ in 0..20 {
            let running = offline.running();
            if let Err(err) = running.record_bus(0, Rec::Tracks) {
                why = Some(err);
                break;
            }
            running.end_recordings();
        }
        assert!(why.is_some_and(|why| why.contains("A1: the bus has no device")));
        route(&mut offline, 0);
        route(&mut offline, 2);
        let why = offline.running().record_bus(0, Rec::Tracks).unwrap_err();
        assert!(why.contains("no input is routed to A1"), "{why}");
        assert_eq!(dir.names(), [""; 0]);
    }

    #[test]
    fn a_track_that_cannot_be_made_leaves_none_of_the_others() {
        let dir = Folder::new();
        let mut offline = band(&dir);
        play_band(&mut offline, 1, &mut 0, &[]);
        let recorder = &mut offline.running().recorders[0];
        // With the bus the second name is longer than a name of a file can be.
        let (bus, input) = ("\u{1f3b8}".repeat(55), "\u{1f3b8}".repeat(64));
        let inputs = [(0, "Mic"), (2, input.as_str())];
        let why = recorder.start_tracks(&bus, &inputs, Some(dir.text()));
        assert!(why.is_err_and(|why| why.contains("cannot be made")));
        assert_eq!(dir.names(), [""; 0]);
        assert!(!recorder.is_recording());
        // And the bus can still be recorded.
        let paths = recorder.start_tracks("A1", &inputs[..1], Some(dir.text()));
        assert_eq!(paths.expect("starts").len(), 1);
    }

    /// Two tracks, a stereo and a mono one, written with room for `most_data` in a file.
    fn two_tracks(dir: &Folder, most_data: u64) -> (pult_core::tape::TapeTap, TapeSwitch, Scribe) {
        let (tap, reel, mut switch) = tape(100_000);
        let take = |name: &str, at, channels| {
            Take::new(&dir.0, name.to_owned(), RATE, Some((at, channels))).expect("a file")
        };
        let scribe = Scribe {
            reel,
            session: switch.start(),
            takes: vec![take("a", 0, 2), take("b", 2, 1)],
            width: 0,
            on: false,
            dir: dir.0.clone(),
            part: 1,
            limits: Limits {
                most_data,
                ..limits()
            },
            told: Arc::default(),
            bytes: Vec::new(),
        };
        (tap, switch, scribe)
    }

    #[test]
    fn full_tracks_go_on_together_and_a_gap_is_in_all_of_them() {
        let dir = Folder::new();
        // 100 frames of the stereo track; the mono one has room for more, but goes on with it.
        let (mut tap, switch, scribe) = two_tracks(&dir, 600);
        let sound: Vec<f32> = (0..240_u16).map(|i| f32::from(i) / 256.0).collect();
        tap.feed(&sound, 3);
        tap.feed_nothing(50, 3);
        tap.feed(&sound[..30], 3);
        switch.stop();
        tap.feed(&[], 3);
        assert_eq!(scribe.run().1, None);
        let names = ["a part 2.wav", "a.wav", "b part 2.wav", "b.wav"];
        assert_eq!(dir.names(), names);
        let read = |names: [&str; 2]| -> Vec<f32> {
            let parts = names.map(|name| dir.wav(name).samples);
            parts.concat()
        };
        assert_eq!(dir.wav("a.wav").samples.len(), 200);
        assert_eq!(dir.wav("b.wav").samples.len(), 100);
        let (stereo, mono) = (read([names[1], names[0]]), read([names[3], names[2]]));
        let mut frames: Vec<f32> = sound.clone();
        frames.extend([0.0; 150]);
        frames.extend(&sound[..30]);
        let left: Vec<f32> = frames.chunks(3).flat_map(|f| [f[0], f[1]]).collect();
        assert_eq!(stereo, left);
        let right: Vec<f32> = frames.chunks(3).map(|f| f[2]).collect();
        assert_eq!(mono, right);
    }

    #[test]
    fn tracks_stay_equally_long_and_whole_when_the_disk_fails() {
        // The next files cannot be made: what is there stays.
        let dir = Folder::new();
        let (mut tap, _switch, mut scribe) = two_tracks(&dir, 600);
        scribe.dir = dir.0.join("gone");
        tap.feed(&[0.5; 600], 3);
        let why = scribe.run().1.expect("a reason");
        assert!(why.contains("cannot be made"), "{why}");
        assert_eq!(dir.wav("a.wav").samples, [0.5; 200]);
        assert_eq!(dir.wav("b.wav").samples, [0.5; 100]);

        // Only the second of the next files cannot be made: the first goes again.
        let dir = Folder::new();
        let (mut tap, _switch, mut scribe) = two_tracks(&dir, 600);
        scribe.takes[1].stem = "no such folder/b".to_owned();
        tap.feed(&[0.5; 600], 3);
        let why = scribe.run().1.expect("a reason");
        assert!(why.contains("cannot be made"), "{why}");
        assert_eq!(dir.names(), ["a.wav", "b.wav"]);

        // One of two files cannot be written any more: the other is cut to its length.
        let dir = Folder::new();
        let (mut tap, _switch, mut scribe) = two_tracks(&dir, 1 << 20);
        tap.feed(&[0.5; 30], 3);
        let mut block = Vec::new();
        while let Some(piece) = scribe.reel.next(&mut block) {
            match piece {
                Piece::Start { channels, .. } => scribe.begin(channels).expect("begins"),
                _ => scribe.put(Some(&block), 10).expect("writes"),
            }
        }
        scribe.on = true;
        scribe.takes[1].file = File::open(dir.0.join("b.wav")).expect("opens to read");
        tap.feed(&[0.5; 30], 3);
        let why = scribe.run().1.expect("a reason");
        assert!(why.contains("cannot be written"), "{why}");
        assert_eq!(dir.wav("a.wav").samples, [0.5; 20]);
    }

    #[test]
    fn a_second_recording_of_the_bus_has_its_own_file_and_only_its_own_sound() {
        let dir = Folder::new();
        let mut offline = bus(&dir);
        let mut frame = 0;
        let mut heard = Vec::new();
        for periods in [30, 50] {
            offline.running().record_bus(0, Rec::Mix).expect("starts");
            heard.push(play(&mut offline, periods, &mut frame).len());
            offline.running().record_bus(0, Rec::Off).expect("ends");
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
        offline.running().record_bus(0, Rec::Mix).expect("starts");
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
            takes: vec![Take {
                // Opened to read only: every write fails.
                file: File::open(&path).expect("opens"),
                path,
                stem: "locked".to_owned(),
                rate: RATE,
                at: 0,
                channels: 0,
                whole: true,
                data: 0,
            }],
            width: 0,
            on: false,
            dir: dir.0.clone(),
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
        let told = Arc::new(Told::default());
        let scribe = Scribe {
            reel: recorder.reel.take().expect("the reel"),
            session,
            takes: vec![Take::new(&dir.0, "slow".to_owned(), RATE, None).expect("a file")],
            width: 0,
            on: false,
            dir: dir.0.clone(),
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
            Err(why) => assert_ne!(why, ""),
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
