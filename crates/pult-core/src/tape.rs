//! What a bus plays, handed out of its audio callback so that it can be written to a file.
//!
//! The callback only moves samples and a few marks into two rings made beforehand ([`TapeTap`]);
//! another thread takes them out in the order they were played ([`TapeReel`]). What does not fit is
//! not lost silently: the tap counts it, and the reel says at that very place how long the gap is,
//! so a file can hold silence for it and stays in time.

use std::sync::Arc;
use std::sync::atomic::{AtomicU32, Ordering};

use rtrb::{Consumer, Producer, RingBuffer};

/// Marks that may wait in the ring. One is made per start, stop, change of the channels and gap.
const MARKS: usize = 64;

/// The most samples [`TapeReel::next`] hands out at once.
const BLOCK: usize = 16_384;

/// Something that happened at one place of the sound.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Mark {
    Start { session: u32, channels: usize },
    Gap { frames: u64 },
    Stop,
}

/// A mark and the samples that were handed over before it.
#[derive(Debug, Clone, Copy)]
struct Placed {
    at: u64,
    mark: Mark,
}

/// Starts and stops the tape of one bus, from the control thread.
#[derive(Debug, Clone)]
pub struct TapeSwitch {
    /// The number of the recording that runs; 0 for none.
    session: Arc<AtomicU32>,
    last: u32,
}

impl TapeSwitch {
    /// Starts a recording and returns its number, which its [`Piece::Start`] carries.
    pub fn start(&mut self) -> u32 {
        self.last = self.last.checked_add(1).unwrap_or(1);
        self.session.store(self.last, Ordering::Release);
        self.last
    }

    /// Ends the recording. The callback says so with [`Piece::Stop`] when it comes by next.
    pub fn stop(&self) {
        self.session.store(0, Ordering::Release);
    }
}

/// The callback's end.
#[derive(Debug)]
pub struct TapeTap {
    samples: Producer<f32>,
    marks: Producer<Placed>,
    session: Arc<AtomicU32>,
    /// The recording the reel was told of last; 0 for none.
    told: u32,
    channels: usize,
    written: u64,
    /// Frames that did not fit and that the reel was not told of yet.
    missing: u64,
    /// The recording whose start the reel could not be told of yet (0 for none), and the frames
    /// that passed since.
    untold: u32,
    late: u64,
}

impl TapeTap {
    /// Whether a recording runs: what plays now would be taken.
    #[must_use]
    pub fn is_wanted(&self) -> bool {
        self.session.load(Ordering::Acquire) != 0
    }

    /// Hands over `out` (interleaved, `channels` per frame) while a recording runs. Does not
    /// allocate, lock or wait.
    pub fn feed(&mut self, out: &[f32], channels: usize) {
        self.hand_over(Some(out), out.len() / channels.max(1), channels);
    }

    /// As [`Self::feed`] for `frames` frames nobody has: they are a gap in the recording.
    pub fn feed_nothing(&mut self, frames: usize, channels: usize) {
        self.hand_over(None, frames, channels);
    }

    fn hand_over(&mut self, out: Option<&[f32]>, frames: usize, channels: usize) {
        let session = self.session.load(Ordering::Acquire);
        if session != self.told || (session != 0 && channels != self.channels) {
            // A gap at the end belongs to what ends here.
            if !self.tell_missing() || !self.mark(Self::change_to(session, channels)) {
                // No room for a mark: what plays now is missing at the start of what begins here.
                if self.untold != session {
                    self.untold = session;
                    self.late = 0;
                }
                if session != 0 {
                    self.late += frames as u64;
                }
                return;
            }
            if self.untold == session {
                self.missing = self.late;
            }
            self.untold = 0;
            self.late = 0;
            self.told = session;
            self.channels = channels;
        }
        if session == 0 || channels == 0 {
            return;
        }
        let samples = frames * channels;
        // All of a callback or nothing: a gap is then at one place.
        let Some(out) = out.filter(|_| self.samples.slots() >= samples && self.tell_missing())
        else {
            self.missing += frames as u64;
            return;
        };
        if let Ok(chunk) = self.samples.write_chunk_uninit(samples) {
            chunk.fill_from_iter(out[..samples].iter().copied());
            self.written += samples as u64;
        }
    }

    fn change_to(session: u32, channels: usize) -> Mark {
        if session == 0 {
            Mark::Stop
        } else {
            Mark::Start { session, channels }
        }
    }

    /// Tells the reel of the frames that are missing; false when there is no room for that.
    fn tell_missing(&mut self) -> bool {
        let frames = self.missing;
        if frames > 0 && !self.mark(Mark::Gap { frames }) {
            return false;
        }
        self.missing = 0;
        true
    }

    fn mark(&mut self, mark: Mark) -> bool {
        let at = self.written;
        self.marks.push(Placed { at, mark }).is_ok()
    }
}

/// The next thing on the tape.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Piece {
    /// Recording `session` begins here, or goes on with another channel count.
    Start {
        /// What [`TapeSwitch::start`] returned.
        session: u32,
        /// Channels per frame from here on.
        channels: usize,
    },
    /// Sound: it is in the block now.
    Sound,
    /// So many frames are missing here.
    Gap {
        /// How many.
        frames: u64,
    },
    /// The recording ends here.
    Stop,
}

/// The writing end, off the audio threads.
#[derive(Debug)]
pub struct TapeReel {
    samples: Consumer<f32>,
    marks: Consumer<Placed>,
    waiting: Option<Placed>,
    read: u64,
    channels: usize,
}

impl TapeReel {
    /// What comes next, `None` when the callback handed over nothing more yet. Sound goes into
    /// `block`, interleaved and in whole frames, and replaces what was in it.
    pub fn next(&mut self, block: &mut Vec<f32>) -> Option<Piece> {
        // The samples first: every mark before a sample that is seen here is then seen too.
        let ready = self.samples.slots();
        if self.waiting.is_none() {
            self.waiting = self.marks.pop().ok();
        }
        if let Some(Placed { at, mark }) = self.waiting
            && at == self.read
        {
            self.waiting = None;
            return Some(match mark {
                Mark::Start { session, channels } => {
                    self.channels = channels.max(1);
                    Piece::Start { session, channels }
                }
                Mark::Gap { frames } => Piece::Gap { frames },
                Mark::Stop => Piece::Stop,
            });
        }
        let until_mark = self
            .waiting
            .map_or(u64::MAX, |placed| placed.at - self.read);
        let count = ready
            .min(usize::try_from(until_mark).unwrap_or(usize::MAX))
            .min(BLOCK.max(self.channels));
        let count = count - count % self.channels;
        let chunk = self.samples.read_chunk(count).ok()?;
        if count == 0 {
            return None;
        }
        block.clear();
        block.extend(chunk);
        self.read += count as u64;
        Some(Piece::Sound)
    }
}

/// The tape of one bus with room for `samples` samples (what the writer may fall behind before
/// something is missing).
#[must_use]
pub fn tape(samples: usize) -> (TapeTap, TapeReel, TapeSwitch) {
    let (sound_in, sound_out) = RingBuffer::new(samples.max(1));
    let (marks_in, marks_out) = RingBuffer::new(MARKS);
    let session = Arc::new(AtomicU32::new(0));
    (
        TapeTap {
            samples: sound_in,
            marks: marks_in,
            session: Arc::clone(&session),
            told: 0,
            channels: 0,
            written: 0,
            missing: 0,
            untold: 0,
            late: 0,
        },
        TapeReel {
            samples: sound_out,
            marks: marks_out,
            waiting: None,
            read: 0,
            channels: 1,
        },
        TapeSwitch { session, last: 0 },
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Everything on the tape: the pieces, and all of its sound.
    fn all(reel: &mut TapeReel) -> (Vec<Piece>, Vec<f32>) {
        let (mut pieces, mut sound, mut block) = (Vec::new(), Vec::new(), Vec::new());
        while let Some(piece) = reel.next(&mut block) {
            if piece == Piece::Sound {
                sound.extend_from_slice(&block);
            }
            pieces.push(piece);
        }
        (pieces, sound)
    }

    #[test]
    fn only_what_plays_between_start_and_stop_is_on_the_tape() {
        let (mut tap, mut reel, mut switch) = tape(1024);
        tap.feed(&[0.9; 8], 2);
        assert_eq!(all(&mut reel), (vec![], vec![]));
        let session = switch.start();
        tap.feed(&[0.1, 0.2, 0.3, 0.4], 2);
        tap.feed(&[0.5, 0.6], 2);
        switch.stop();
        tap.feed(&[0.9; 8], 2);
        let start = Piece::Start {
            session,
            channels: 2,
        };
        assert_eq!(
            all(&mut reel),
            (
                vec![start, Piece::Sound, Piece::Stop],
                vec![0.1, 0.2, 0.3, 0.4, 0.5, 0.6]
            )
        );
    }

    #[test]
    fn what_does_not_fit_is_a_gap_at_its_place() {
        let (mut tap, mut reel, mut switch) = tape(4);
        let session = switch.start();
        tap.feed(&[0.1, 0.2, 0.3, 0.4], 2);
        tap.feed(&[0.5, 0.6], 2);
        tap.feed(&[0.7, 0.8], 2);
        let start = Piece::Start {
            session,
            channels: 2,
        };
        assert_eq!(all(&mut reel).0, [start, Piece::Sound]);
        tap.feed(&[0.9, 1.0], 2);
        assert_eq!(
            all(&mut reel),
            (vec![Piece::Gap { frames: 2 }, Piece::Sound], vec![0.9, 1.0])
        );
        // A gap at the very end is told before the end.
        tap.feed(&[0.0; 6], 2);
        switch.stop();
        tap.feed(&[0.0; 6], 2);
        assert_eq!(all(&mut reel).0, [Piece::Gap { frames: 3 }, Piece::Stop]);
    }

    #[test]
    fn a_start_that_could_not_be_told_begins_with_a_gap() {
        let (mut tap, mut reel, mut switch) = tape(1024);
        for _ in 0..MARKS / 2 {
            switch.start();
            tap.feed(&[], 2);
            switch.stop();
            tap.feed(&[], 2);
        }
        // Nobody read a mark so far. This one ends before the reel can hear of it.
        switch.start();
        tap.feed(&[0.1; 10], 2);
        let session = switch.start();
        tap.feed(&[0.2; 4], 2);
        tap.feed(&[0.2; 4], 2);
        assert_eq!(all(&mut reel).0.len(), MARKS);
        tap.feed(&[0.3, 0.4], 2);
        let start = Piece::Start {
            session,
            channels: 2,
        };
        let gap = Piece::Gap { frames: 4 };
        assert_eq!(
            all(&mut reel),
            (vec![start, gap, Piece::Sound], vec![0.3, 0.4])
        );
        // What was untold is over: a stop and the next start begin without a gap.
        switch.stop();
        tap.feed(&[0.9; 4], 2);
        switch.start();
        tap.feed(&[0.5, 0.6], 2);
        assert_eq!(all(&mut reel).0.len(), 3, "stop, start, sound");
    }

    #[test]
    fn a_stop_that_could_not_be_told_leaves_no_gap_behind() {
        let (mut tap, mut reel, mut switch) = tape(1024);
        for _ in 0..MARKS {
            switch.start();
            tap.feed(&[], 2);
        }
        switch.stop();
        tap.feed(&[0.9; 10], 2);
        assert_eq!(all(&mut reel).0.len(), MARKS);
        tap.feed(&[0.9; 10], 2);
        let session = switch.start();
        tap.feed(&[0.1, 0.2], 2);
        let start = Piece::Start {
            session,
            channels: 2,
        };
        assert_eq!(all(&mut reel).0, [Piece::Stop, start, Piece::Sound]);
    }

    #[test]
    fn another_channel_count_and_another_recording_start_anew() {
        let (mut tap, mut reel, mut switch) = tape(1024);
        let first = switch.start();
        tap.feed(&[0.1, 0.2], 2);
        tap.feed(&[0.3, 0.4, 0.5], 1);
        // Stopped and started between two callbacks: nobody saw the stop.
        switch.stop();
        let second = switch.start();
        assert_ne!(first, second);
        tap.feed(&[0.6], 1);
        let start = |session, channels| Piece::Start { session, channels };
        assert_eq!(
            all(&mut reel),
            (
                vec![
                    start(first, 2),
                    Piece::Sound,
                    start(first, 1),
                    Piece::Sound,
                    start(second, 1),
                    Piece::Sound
                ],
                vec![0.1, 0.2, 0.3, 0.4, 0.5, 0.6]
            )
        );
    }

    #[test]
    fn a_callback_allocates_nothing() {
        let (mut tap, mut reel, mut switch) = tape(64);
        switch.start();
        assert_no_alloc::assert_no_alloc(|| {
            for channels in [2, 1, 2] {
                // The ring fills up on the way.
                for _ in 0..20 {
                    tap.feed(&[0.5; 8], channels);
                }
            }
            switch.stop();
            tap.feed(&[0.5; 8], 2);
        });
        assert!(all(&mut reel).0.len() > 3);
    }

    #[test]
    fn a_reader_beside_the_callback_hears_every_sample_in_order() {
        let (mut tap, mut reel, mut switch) = tape(4096);
        let writer = std::thread::spawn(move || {
            let mut next = 0_u16;
            for round in 0..200 {
                // On a busy machine the reader may not come by for long. A recording nobody could
                // be told of has no place on the tape, so wait for room for its marks.
                while tap.marks.slots() < 8 {
                    std::thread::yield_now();
                }
                switch.start();
                for _ in 0..3 {
                    let channels = 1 + round % 2;
                    let out: Vec<f32> = (0..12)
                        .map(|_| {
                            next = (next + 1) % 10_000;
                            f32::from(next)
                        })
                        .collect();
                    tap.feed(&out, channels);
                }
                std::thread::yield_now();
            }
            next
        });
        let (mut block, mut heard, mut missing) = (Vec::new(), Vec::new(), 0);
        let mut channels = 1;
        loop {
            let done = writer.is_finished();
            while let Some(piece) = reel.next(&mut block) {
                match piece {
                    Piece::Start { channels: now, .. } => channels = now as u64,
                    Piece::Sound => heard.extend_from_slice(&block),
                    Piece::Gap { frames } => missing += frames * channels,
                    Piece::Stop => {}
                }
            }
            if done {
                break;
            }
        }
        assert!(writer.join().is_ok());
        assert_eq!(heard.len() as u64 + missing, 200 * 3 * 12);
        if missing == 0 {
            assert!(
                heard
                    .windows(2)
                    .all(|pair| ((pair[0] + 1.0) % 10_000.0 - pair[1]).abs() < 0.5)
            );
        }
    }
}
