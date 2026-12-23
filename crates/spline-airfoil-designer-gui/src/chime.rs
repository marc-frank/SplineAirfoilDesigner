//! Short sounds at the end of a fit or on an error.

use std::f32::consts::TAU;

/// The samples of a second.
#[cfg_attr(test, allow(dead_code))]
const RATE: u32 = 48_000;

/// A sound of the app.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Chime {
    /// A finished fit: two rising notes, struck as on a marimba, the first
    /// ringing on under the second.
    Completion,
    /// A failure: two falling beeps.
    Error,
}

impl Chime {
    /// Its samples, [`RATE`] a second. They begin and end in silence: a
    /// sound cut off in its wave clicks.
    #[cfg_attr(test, allow(dead_code))]
    fn samples(self) -> Vec<f32> {
        // A note: its frequency (Hz), when it begins and ends (s), how loud.
        let (seconds, notes) = match self {
            Chime::Completion => (0.75, [(587.33, 0.0, 0.75, 0.115), (880.0, 0.11, 0.75, 0.148)]),
            Chime::Error => (0.31, [(392.0, 0.0, 0.11, 0.15), (293.7, 0.11, 0.31, 0.15)]),
        };
        // The partials: how many times the note's frequency, how loud, and
        // the time (s) in which each falls to 1/e. A struck bar's upper ones
        // die away first; a beep is one tone that holds.
        let (partials, rise, fall): (&[(f32, f32, f32)], f32, f32) = match self {
            Chime::Completion => (&[(1.0, 1.0, 0.16), (2.0, 0.1, 0.09), (3.93, 0.16, 0.03)], 0.004, 0.03),
            Chime::Error => (&[(1.0, 1.0, f32::INFINITY)], 0.008, 0.008),
        };
        // The silence after it is what a device that stops early cuts off.
        let count = ((seconds + 0.05) * RATE as f32) as usize;
        let sample = |i: usize| {
            let now = i as f32 / RATE as f32;
            let note = |&(frequency, from, to, level): &(f32, f32, f32, f32)| {
                if now < from || now >= to {
                    return 0.0;
                }
                let t = now - from;
                let edge = (t / rise).min((to - now) / fall).min(1.0);
                level * edge * partials.iter().map(|&(times, loud, decay)| loud * (TAU * frequency * times * t).sin() * (-t / decay).exp()).sum::<f32>()
            };
            notes.iter().map(note).sum()
        };
        (0..count).map(sample).collect()
    }
}

/// A finished fit.
pub fn completion() {
    play(Chime::Completion);
}

/// A failure.
pub fn error() {
    play(Chime::Error);
}

#[cfg(test)]
thread_local! {
    /// The chimes asked for on this thread, a window test's.
    static ASKED: std::cell::RefCell<Vec<Chime>> = const { std::cell::RefCell::new(Vec::new()) };
}

/// Under test nothing sounds, so that the tests leave the speakers of the
/// computer they run on alone: the chime is kept for the test to read
/// ([`asked_for`]).
#[cfg(test)]
fn play(chime: Chime) {
    ASKED.with(|asked| asked.borrow_mut().push(chime));
}

/// The chimes the window of this thread asked for since this was last
/// called, in order.
#[cfg(test)]
pub fn asked_for() -> Vec<Chime> {
    ASKED.with(|asked| std::mem::take(&mut *asked.borrow_mut()))
}

/// Plays the sound on a background thread; any audio failure is ignored.
#[cfg(not(any(test, target_arch = "wasm32")))]
fn play(chime: Chime) {
    let _ = std::thread::Builder::new().name("chime".into()).spawn(move || {
        let Ok(sink) = rodio::DeviceSinkBuilder::open_default_sink() else { return };
        let player = rodio::Player::connect_new(sink.mixer());
        let (mono, rate) = (std::num::NonZero::<u16>::MIN, std::num::NonZero::new(RATE).expect("a rate"));
        player.append(rodio::buffer::SamplesBuffer::new(mono, rate, chime.samples()));
        player.sleep_until_end();
    });
}

/// The browser: the same samples through the page's audio (Web Audio). The
/// browser lets a page sound only after the user clicked or typed in it,
/// which a fit or an error always follows; any failure is ignored.
#[cfg(all(target_arch = "wasm32", not(test)))]
fn play(chime: Chime) {
    use web_sys::AudioContext;

    thread_local! {
        static AUDIO: Option<AudioContext> = AudioContext::new().ok();
    }
    AUDIO.with(|audio| {
        let Some(audio) = audio else { return };
        let _ = audio.resume();
        let sound = || -> Result<(), wasm_bindgen::JsValue> {
            let samples = chime.samples();
            let buffer = audio.create_buffer(1, samples.len() as u32, RATE as f32)?;
            buffer.copy_to_channel(&samples, 0)?;
            let source = audio.create_buffer_source()?;
            source.set_buffer(Some(&buffer));
            source.connect_with_audio_node(&audio.destination())?;
            source.start()
        };
        let _ = sound();
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    /// No sound clicks: each begins and ends in silence, and from one sample
    /// to the next it moves by a small part of its loudness, where a tone cut
    /// off in its wave jumps by nearly all of it. None is loud.
    #[test]
    fn the_sounds_begin_and_end_in_silence() {
        for chime in [Chime::Completion, Chime::Error] {
            let samples = chime.samples();
            assert_eq!((samples[0], samples[samples.len() - 1]), (0.0, 0.0), "{chime:?}");
            let peak = samples.iter().fold(0.0_f32, |m, s| m.max(s.abs()));
            assert!((0.1..=0.23).contains(&peak), "{chime:?} is {peak} loud");
            let step = samples.windows(2).map(|w| (w[1] - w[0]).abs()).fold(0.0, f32::max);
            assert!(step < 0.2 * peak, "{chime:?} jumps by {step}");
        }
        // For listening: SPLINE_AIRFOIL_DESIGNER_SHOTS=<folder> keeps their
        // samples there (f32, mono, 48 kHz).
        if let Some(folder) = std::env::var_os("SPLINE_AIRFOIL_DESIGNER_SHOTS") {
            for chime in [Chime::Completion, Chime::Error] {
                let bytes: Vec<u8> = chime.samples().iter().flat_map(|s| s.to_le_bytes()).collect();
                std::fs::write(std::path::Path::new(&folder).join(format!("{chime:?}.f32")), bytes).unwrap();
            }
        }
    }
}
