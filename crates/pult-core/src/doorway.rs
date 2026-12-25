//! New rings for the inputs of a running mixer, brought into its callback and the old ones out of
//! it.
//!
//! A ring and its resampler are made for the rate and the channels of the input's device. When the
//! device comes back with others, the control thread makes the ring anew and hands its playback end
//! ([`MixerInput`]) to the mixer, whose callback only swaps it with the old one: memory is taken
//! and freed on the control thread alone.

use rtrb::{Consumer, Producer, RingBuffer};

use crate::mixer::MixerInput;

/// Inputs that may wait for a bus that does not call back, per input of the bus.
const WAITING: usize = 2;

/// An input on its way: its index in the bus, and the ring.
type Parcel = (usize, Box<MixerInput>);

/// The callback's end.
#[derive(Debug)]
pub struct InputDoor {
    coming: Consumer<Parcel>,
    going: Producer<Parcel>,
}

impl InputDoor {
    /// Swaps what has come with the inputs it replaces. The new ones start closed and silent, so
    /// one waits while the old one still has sound to play, unless the bus itself is `silent`.
    pub(crate) fn swap(&mut self, inputs: &mut [MixerInput], silent: bool) {
        // Without room for the old one the new one waits: nothing may be freed here.
        while !self.going.is_full() {
            let sounds = |(index, _): &Parcel| inputs.get(*index).is_some_and(MixerInput::sounds);
            if !silent && self.coming.peek().is_ok_and(sounds) {
                return;
            }
            let Ok((index, mut parcel)) = self.coming.pop() else {
                return;
            };
            if let Some(input) = inputs.get_mut(index) {
                std::mem::swap(input, &mut *parcel);
            }
            // There is room, and nobody else fills it.
            let _ = self.going.push((index, parcel));
        }
    }
}

/// The control thread's end of an [`InputDoor`].
#[derive(Debug)]
pub struct InputDesk {
    coming: Producer<Parcel>,
    going: Consumer<Parcel>,
}

impl InputDesk {
    /// Frees what the callback gave back, and says whether it takes one more input.
    pub fn has_room(&mut self) -> bool {
        while self.going.pop().is_ok() {}
        !self.coming.is_full()
    }

    /// Puts `input` in the place of the one at `index`, in the next callback of the bus. Gives it
    /// back when too many wait already ([`Self::has_room`]).
    ///
    /// # Errors
    ///
    /// The input itself, when there is no room.
    pub fn replace(&mut self, index: usize, input: MixerInput) -> Result<(), Box<MixerInput>> {
        self.coming
            .push((index, Box::new(input)))
            .map_err(|rtrb::PushError::Full((_, input))| input)
    }
}

/// A way for new inputs into the mixer of a bus with so many inputs.
#[must_use]
pub fn doorway(inputs: usize) -> (InputDoor, InputDesk) {
    let waiting = inputs.max(1) * WAITING;
    let (coming_in, coming) = RingBuffer::new(waiting);
    let (going, going_out) = RingBuffer::new(waiting * 2);
    (
        InputDoor { coming, going },
        InputDesk {
            coming: coming_in,
            going: going_out,
        },
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::level::db_to_linear;
    use crate::mixer::{Capture, InputConfig, InputHandle, Mixer, connect, reconnect};
    use std::sync::atomic::Ordering;

    const BUS: u32 = 48_000;
    /// Callbacks a second, of the inputs and of the bus.
    const PER_SECOND: u32 = 100;

    fn config(rate: u32, channels: usize) -> InputConfig {
        InputConfig {
            channels,
            input_rate: rate,
            output_rate: BUS,
            capacity: rate as usize,
            target: rate as usize / 25,
            band: rate as usize / 100,
            smoothing: 0.1,
            settle: 0,
        }
    }

    /// A tone at one rate, as a device delivers it.
    struct Source {
        rate: u32,
        frame: u32,
    }

    impl Source {
        fn push(&mut self, capture: &mut Capture) {
            let channels = capture.channels();
            let mut data = Vec::new();
            for _ in 0..self.rate / PER_SECOND {
                #[allow(clippy::cast_precision_loss)]
                let phase = self.frame as f32 * 1000.0 / self.rate as f32;
                let sample = (phase.fract() * std::f32::consts::TAU).sin() * 0.5;
                data.extend(std::iter::repeat_n(sample, channels));
                self.frame += 1;
            }
            capture.push(&data);
        }
    }

    /// `callbacks` callbacks of the bus, each after one of the input; the left side.
    fn run(
        mixer: &mut Mixer,
        mut input: Option<(&mut Source, &mut Capture)>,
        callbacks: usize,
    ) -> Vec<f32> {
        let mut left = Vec::new();
        let mut out = vec![0.0; (BUS / PER_SECOND) as usize * 2];
        for _ in 0..callbacks {
            if let Some((source, capture)) = &mut input {
                source.push(capture);
            }
            assert_no_alloc::assert_no_alloc(|| mixer.process(&mut out));
            left.extend(out.iter().step_by(2));
        }
        left
    }

    /// The tone's frequency, from its rises through zero; the biggest step between two samples.
    fn heard(sound: &[f32]) -> (f32, f32) {
        let rises = sound.windows(2).filter(|w| w[0] <= 0.0 && w[1] > 0.0);
        #[allow(clippy::cast_precision_loss)]
        let hz = rises.count() as f32 * BUS as f32 / sound.len() as f32;
        let step = sound
            .windows(2)
            .map(|w| (w[1] - w[0]).abs())
            .fold(0.0, f32::max);
        (hz, step)
    }

    /// The biggest step of the tone itself.
    const STEP: f32 = 0.5 * std::f32::consts::TAU * 1000.0 / 48_000.0;

    fn route(rate: u32) -> (Mixer, InputDesk, Capture, InputHandle) {
        let (capture, input, handle) = connect(config(rate, 2));
        let (mut mixer, _bus) = Mixer::new(vec![input], 2);
        let desk = mixer.open_door();
        (mixer, desk, capture, handle)
    }

    fn loudest(sound: &[f32]) -> f32 {
        sound.iter().fold(0.0, |max: f32, s| max.max(s.abs()))
    }

    #[test]
    fn an_input_at_a_new_rate_keeps_its_pitch_its_controls_and_makes_no_click() {
        let (mut mixer, mut desk, mut capture, handle) = route(48_000);
        let mut source = Source {
            rate: 48_000,
            frame: 0,
        };
        handle.send.store(db_to_linear(-6.0));
        run(&mut mixer, Some((&mut source, &mut capture)), 100);
        // The rate, the channels, and both again, each after the device was gone for a while.
        for (rate, channels) in [(44_100, 2), (96_000, 1), (48_000, 2)] {
            let gone = run(&mut mixer, None, 50);
            assert!(loudest(&gone[gone.len() / 2..]) < 1e-6, "silent while gone");
            let (new, input) = reconnect(config(rate, channels), &handle);
            assert!(desk.has_room());
            desk.replace(0, input).expect("room");
            capture = new;
            source = Source { rate, frame: 0 };
            let back = run(&mut mixer, Some((&mut source, &mut capture)), 200);
            let (hz, _) = heard(&back[back.len() / 2..]);
            assert!((hz - 1000.0).abs() < 5.0, "{rate} Hz, {channels}: {hz}");
            let (_, step) = heard(&back);
            assert!(step < STEP * 0.6, "{rate} Hz: a step of {step}");
            let level = loudest(&back[back.len() / 2..]);
            assert!((level - 0.25).abs() < 0.01, "the send stays: {level}");
        }
        assert_eq!(handle.stats.resyncs.get(), 0);
    }

    #[test]
    fn a_new_ring_waits_until_the_old_one_has_played_out() {
        let (mut mixer, mut desk, mut capture, handle) = route(48_000);
        let mut source = Source {
            rate: 48_000,
            frame: 0,
        };
        run(&mut mixer, Some((&mut source, &mut capture)), 100);
        // The device is back at once: what the old ring holds, 40 ms, is still heard.
        let (mut new, input) = reconnect(config(44_100, 2), &handle);
        desk.replace(0, input).expect("room");
        let rest = run(&mut mixer, None, 3);
        assert!(loudest(&rest[rest.len() - 200..]) > 0.4, "cut off");
        // Then the new one plays, and is not kept out by what is left of the old one.
        let mut source = Source {
            rate: 44_100,
            frame: 0,
        };
        let on = run(&mut mixer, Some((&mut source, &mut new)), 100);
        let (hz, _) = heard(&on[on.len() / 2..]);
        assert!((hz - 1000.0).abs() < 5.0, "{hz}");
    }

    #[test]
    fn an_input_that_is_not_routed_stays_silent_until_it_is() {
        let (mut mixer, mut desk, _, handle) = route(48_000);
        handle.routed.store(false, Ordering::Release);
        run(&mut mixer, None, 10);
        let (mut capture, input) = reconnect(config(44_100, 2), &handle);
        desk.replace(0, input).expect("room");
        let mut source = Source {
            rate: 44_100,
            frame: 0,
        };
        let off = run(&mut mixer, Some((&mut source, &mut capture)), 50);
        assert!(loudest(&off) < 1e-9);
        assert!(!handle.routed.load(Ordering::Acquire), "nobody routed it");
        handle.routed.store(true, Ordering::Release);
        let on = run(&mut mixer, Some((&mut source, &mut capture)), 100);
        assert!(loudest(&on) > 0.4);
        assert_eq!(handle.stats.dropped_at_capture.get(), 0);
    }

    #[test]
    fn a_bus_without_a_device_has_the_new_input_when_it_is_back() {
        let (mut mixer, mut desk, _, handle) = route(48_000);
        run(&mut mixer, None, 10);
        mixer.suspend();
        let (mut capture, input) = reconnect(config(44_100, 2), &handle);
        desk.replace(0, input).expect("room");
        let mut source = Source {
            rate: 44_100,
            frame: 0,
        };
        // It delivers while nobody takes it: discarded, not counted as lost.
        for _ in 0..300 {
            source.push(&mut capture);
        }
        mixer.resume(2);
        let on = run(&mut mixer, Some((&mut source, &mut capture)), 200);
        let (hz, step) = heard(&on);
        assert!(hz > 900.0 && step < STEP * 1.2, "{hz} Hz, a step of {step}");
        assert_eq!(handle.stats.dropped_at_capture.get(), 0);
    }

    #[test]
    fn a_bus_that_does_not_call_back_takes_no_more_than_there_is_room_for() {
        let (mut mixer, mut desk, _, handle) = route(48_000);
        let new = || reconnect(config(44_100, 2), &handle).1;
        for _ in 0..WAITING {
            assert!(desk.has_room());
            desk.replace(0, new()).expect("room");
        }
        assert!(!desk.has_room());
        assert!(desk.replace(0, new()).is_err());
        // Far more than fit on the way back: the callback never has to free one.
        for _ in 0..WAITING * 5 {
            run(&mut mixer, None, 1);
            assert!(desk.has_room());
            desk.replace(0, new()).expect("room");
        }
        // An index the bus does not have changes nothing.
        run(&mut mixer, None, 1);
        desk.replace(7, new()).expect("room");
        run(&mut mixer, None, 1);
    }
}
