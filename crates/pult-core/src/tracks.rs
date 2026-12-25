//! Every input of a bus apart, handed out of its audio callback so that each can be written to a
//! file of its own.
//!
//! Each input has a clock of its own, but a bus resamples what it mixes to the clock of its output.
//! That is where the tracks are taken: behind the stage of the input (filters, gate, compressor and
//! what else belongs to it) and before fader, pan, send and solo, so that the mix can be made anew.
//! A muted input is silent on its track: what nobody may hear is not recorded either.
//!
//! All tracks of a callback lie side by side in one block on one [`crate::tape`]. They begin and end
//! in the same callback and what is missing is missing at the same place in all of them, so the
//! files fit on top of each other however long they get.

use rtrb::{Consumer, Producer, RingBuffer};

use crate::tape::{TapeReel, TapeSwitch, TapeTap, tape};

/// The longest callback in frames that has room; a longer one is missing in the recording.
const ROOM: usize = 16_384;

/// Recordings that may wait for a bus that does not call back. More need a bus that plays.
const WAITING: usize = 4;

/// Where one input lies in the block.
#[derive(Debug, Clone, Copy)]
struct Place {
    /// Index of the input in the bus.
    input: usize,
    /// Its first channel in the block.
    at: usize,
    channels: usize,
    /// What it was last multiplied by: 0 while it is muted.
    gain: f32,
}

/// The tracks of one recording, in the callback.
#[derive(Debug)]
pub struct Tracks {
    tape: TapeTap,
    places: Vec<Place>,
    /// Channels of all of them together.
    width: usize,
    block: Vec<f32>,
    /// The callback that runs is recorded and has room.
    on: bool,
}

impl Tracks {
    /// A callback of `frames` begins.
    fn begin(&mut self, frames: usize) {
        self.on = self.tape.is_wanted() && frames <= ROOM;
        if self.on {
            self.block[..frames * self.width].fill(0.0);
        }
    }

    /// Takes the sound of `input` and its channels for the frames from `done` on. The input may
    /// have come back with other channels than its file has: a file of one gets the mean, the
    /// channels a file has too many get the last one there is.
    fn take(&mut self, input: usize, done: usize, sound: (&[f32], usize), muted: bool) {
        if !self.on {
            return;
        }
        let Some(place) = self.places.iter_mut().find(|place| place.input == input) else {
            return;
        };
        let aim = if muted { 0.0 } else { 1.0 };
        let from = std::mem::replace(&mut place.gain, aim);
        let (sound, channels) = sound;
        let frames = sound.len() / channels;
        let step = (aim - from) / frames.max(1) as f32;
        let block = self.block[done * self.width..].chunks_exact_mut(self.width);
        let mut gain = from;
        for (frame, sound) in block.zip(sound.chunks_exact(channels)) {
            gain += step;
            let track = &mut frame[place.at..place.at + place.channels];
            if place.channels == 1 {
                track[0] = sound.iter().sum::<f32>() / channels as f32 * gain;
                continue;
            }
            for (at, sample) in track.iter_mut().enumerate() {
                *sample = sound[at.min(channels - 1)] * gain;
            }
        }
    }

    /// The callback is over: hands everything over in one piece.
    fn end(&mut self, frames: usize) {
        if self.on {
            self.tape
                .feed(&self.block[..frames * self.width], self.width);
        } else {
            self.tape.feed_nothing(frames, self.width);
        }
    }
}

/// The callback's end of the way tracks come into a running mixer and leave it again.
#[derive(Debug)]
pub struct TracksDoor {
    coming: Consumer<Box<Tracks>>,
    /// What is done goes back: freeing memory is nothing for a callback.
    going: Producer<Box<Tracks>>,
    now: Option<Box<Tracks>>,
}

impl TracksDoor {
    /// A callback of `frames` begins.
    pub(crate) fn begin(&mut self, frames: usize) {
        while !self.going.is_full() {
            let Ok(next) = self.coming.pop() else {
                break;
            };
            if let Some(done) = self.now.replace(next) {
                // There is room, and nobody else fills it.
                let _ = self.going.push(done);
            }
        }
        if let Some(tracks) = &mut self.now {
            tracks.begin(frames);
        }
    }

    /// Takes the sound of `input` for the frames from `done` on, before fader and pan.
    pub(crate) fn take(&mut self, input: usize, done: usize, sound: (&[f32], usize), muted: bool) {
        if let Some(tracks) = &mut self.now {
            tracks.take(input, done, sound, muted);
        }
    }

    /// The callback is over.
    pub(crate) fn end(&mut self, frames: usize) {
        if let Some(tracks) = &mut self.now {
            tracks.end(frames);
        }
    }
}

/// The control thread's end of a [`TracksDoor`].
#[derive(Debug)]
pub struct TracksDesk {
    coming: Producer<Box<Tracks>>,
    going: Consumer<Box<Tracks>>,
    /// Channels of every input of the bus.
    channels: Vec<usize>,
}

impl TracksDesk {
    /// The input `input` came back with `channels` channels: the next recording has as many.
    pub fn set_channels(&mut self, input: usize, channels: usize) {
        if let Some(known) = self.channels.get_mut(input) {
            *known = channels;
        }
    }

    /// Starts to record `inputs` (their indices in the bus) with room for `frames` frames, what the
    /// writer may fall behind. Gives the end to write from, the switch that ends it, and how many
    /// channels each input has, side by side in this order in every frame.
    ///
    /// # Errors
    ///
    /// When there is nothing to record, or when the bus has no device that would take it.
    pub fn start(
        &mut self,
        inputs: &[usize],
        frames: usize,
    ) -> Result<(TapeReel, TapeSwitch, Vec<usize>), String> {
        // What the callback gave back is freed here.
        while self.going.pop().is_ok() {}
        let mut places = Vec::with_capacity(inputs.len());
        let mut width = 0;
        for &input in inputs {
            let channels = self.channels.get(input).copied().unwrap_or(0);
            if channels == 0 {
                return Err(format!("there is no input {}", input + 1));
            }
            places.push(Place {
                input,
                at: width,
                channels,
                gain: 1.0,
            });
            width += channels;
        }
        if width == 0 {
            return Err("no input plays there".to_owned());
        }
        let (tape, reel, mut switch) = tape(frames * width);
        switch.start();
        let channels = places.iter().map(|place| place.channels).collect();
        let tracks = Tracks {
            tape,
            places,
            width,
            block: vec![0.0; ROOM * width],
            on: false,
        };
        self.coming
            .push(Box::new(tracks))
            .map_err(|_| "the bus has no device that plays".to_owned())?;
        Ok((reel, switch, channels))
    }
}

/// A way for tracks into the mixer of a bus whose inputs have `channels` channels.
#[must_use]
pub fn tracks(channels: Vec<usize>) -> (TracksDoor, TracksDesk) {
    let (coming_in, coming) = RingBuffer::new(WAITING);
    let (going, going_out) = RingBuffer::new(WAITING * 2);
    (
        TracksDoor {
            coming,
            going,
            now: None,
        },
        TracksDesk {
            coming: coming_in,
            going: going_out,
            channels,
        },
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tape::Piece;

    /// Everything on the tape: what is no sound, and the sound.
    fn all(reel: &mut TapeReel) -> (Vec<Piece>, Vec<f32>) {
        let (mut pieces, mut sound, mut block) = (Vec::new(), Vec::new(), Vec::new());
        while let Some(piece) = reel.next(&mut block) {
            if piece == Piece::Sound {
                sound.extend_from_slice(&block);
            } else {
                pieces.push(piece);
            }
        }
        (pieces, sound)
    }

    const fn start(channels: usize) -> Piece {
        Piece::Start {
            session: 1,
            channels,
        }
    }

    #[test]
    fn the_inputs_lie_side_by_side_and_one_that_is_silent_keeps_its_place() {
        let (mut door, mut desk) = tracks(vec![2, 1, 1]);
        let (mut reel, switch, channels) = desk.start(&[0, 2], 100).expect("starts");
        assert_eq!(channels, [2, 1]);
        door.begin(2);
        door.take(0, 0, (&[0.1, 0.2, 0.3, 0.4], 2), false);
        door.take(1, 0, (&[0.9, 0.9], 1), false);
        door.take(2, 1, (&[0.5], 1), false);
        door.end(2);
        // The next callback has nothing of the first input: no old sound in its place.
        door.begin(1);
        door.take(2, 0, (&[0.6], 1), false);
        door.end(1);
        switch.stop();
        door.begin(1);
        door.take(0, 0, (&[0.9, 0.9], 2), false);
        door.end(1);
        assert_eq!(
            all(&mut reel),
            (
                vec![start(3), Piece::Stop],
                vec![0.1, 0.2, 0.0, 0.3, 0.4, 0.5, 0.0, 0.0, 0.6]
            )
        );
    }

    #[test]
    fn an_input_that_came_back_with_other_channels_stays_in_its_place() {
        let (mut door, mut desk) = tracks(vec![1, 2, 1]);
        let (mut reel, ..) = desk.start(&[0, 1, 2], 100).expect("starts");
        door.begin(2);
        door.take(0, 0, (&[0.2, 0.4, 0.6, 0.8], 2), false);
        door.take(1, 0, (&[0.5, 0.7], 1), false);
        door.take(2, 0, (&[0.9, 0.9], 1), false);
        door.end(2);
        let sound = all(&mut reel).1;
        let wanted = [0.3, 0.5, 0.5, 0.9, 0.7, 0.7, 0.7, 0.9];
        assert_eq!(sound.len(), wanted.len());
        for (got, wanted) in sound.iter().zip(wanted) {
            assert!((got - wanted).abs() < 1e-6, "{sound:?}");
        }
        // The next recording has the new channels.
        desk.set_channels(0, 2);
        assert_eq!(desk.start(&[0, 1], 100).expect("starts").2, [2, 2]);
    }

    #[test]
    fn a_muted_input_glides_to_silence_and_back() {
        let (mut door, mut desk) = tracks(vec![1]);
        let (mut reel, _switch, _) = desk.start(&[0], 100).expect("starts");
        for muted in [false, true, true, false] {
            door.begin(4);
            door.take(0, 0, (&[1.0; 4], 1), muted);
            door.end(4);
        }
        let sound = all(&mut reel).1;
        assert_eq!(sound[..4], [1.0; 4]);
        assert_eq!(sound[4..8], [0.75, 0.5, 0.25, 0.0]);
        assert_eq!(sound[8..12], [0.0; 4]);
        assert_eq!(sound[12..], [0.25, 0.5, 0.75, 1.0]);
    }

    #[test]
    fn a_callback_without_room_is_a_gap() {
        let (mut door, mut desk) = tracks(vec![1]);
        let (mut reel, _switch, _) = desk.start(&[0], ROOM * 2).expect("starts");
        for frames in [ROOM + 1, 2] {
            door.begin(frames);
            door.take(0, 0, (&[0.5; 2], 1), false);
            door.end(frames);
        }
        let gap = Piece::Gap {
            frames: ROOM as u64 + 1,
        };
        assert_eq!(all(&mut reel), (vec![start(1), gap], vec![0.5; 2]));
    }

    #[test]
    fn the_next_recording_takes_over_and_the_old_one_is_freed_at_the_desk() {
        let (mut door, mut desk) = tracks(vec![1]);
        let mut last = None;
        for _ in 0..WAITING {
            last = Some(desk.start(&[0], 10).expect("waits for a callback"));
        }
        let why = desk.start(&[0], 10).expect_err("nobody plays");
        assert!(why.contains("no device"), "{why}");
        door.begin(1);
        door.take(0, 0, (&[0.5], 1), false);
        door.end(1);
        let (mut reel, ..) = last.expect("the last");
        assert_eq!(all(&mut reel).1, [0.5]);
        // Far more recordings than there is room for on the way back.
        for _ in 0..WAITING * 5 {
            let (mut reel, ..) = desk.start(&[0], 10).expect("starts");
            door.begin(1);
            door.end(1);
            assert_eq!(all(&mut reel).0, [start(1)]);
        }
    }

    #[test]
    fn a_callback_allocates_and_frees_nothing() {
        let (mut door, mut desk) = tracks(vec![2]);
        let runs: Vec<_> = (0..WAITING).map(|_| desk.start(&[0], 8)).collect();
        assert_no_alloc::assert_no_alloc(|| {
            for muted in [false, true, false] {
                door.begin(4);
                door.take(0, 0, (&[0.5; 8], 2), muted);
                door.end(4);
            }
            door.begin(ROOM * 2);
            door.end(ROOM * 2);
        });
        assert!(runs.iter().all(Result::is_ok));
    }

    #[test]
    fn nothing_to_record_is_said() {
        let (_door, mut desk) = tracks(vec![1]);
        assert!(desk.start(&[], 10).unwrap_err().contains("no input"));
        assert!(desk.start(&[1], 10).unwrap_err().contains("no input 2"));
    }
}
