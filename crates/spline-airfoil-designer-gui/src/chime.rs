//! Short sounds at the end of a fit or on an error.

/// A sound of the app.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Chime {
    /// A finished fit: two rising notes.
    Completion,
    /// A failure: two falling notes.
    Error,
}

impl Chime {
    /// Its notes, each a frequency (Hz) and a length (s).
    #[cfg_attr(test, allow(dead_code))]
    fn notes(self) -> &'static [(f32, f32)] {
        match self {
            Chime::Completion => &[(880.0, 0.09), (1318.5, 0.16)],
            Chime::Error => &[(392.0, 0.11), (293.7, 0.2)],
        }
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

/// Plays the notes on a background thread; any audio failure is ignored.
#[cfg(not(any(test, target_arch = "wasm32")))]
fn play(chime: Chime) {
    use std::time::Duration;

    use rodio::source::{SineWave, Source};

    let notes = chime.notes();
    let _ = std::thread::Builder::new().name("chime".into()).spawn(move || {
        let Ok(sink) = rodio::DeviceSinkBuilder::open_default_sink() else { return };
        let player = rodio::Player::connect_new(sink.mixer());
        for &(frequency, seconds) in notes {
            let note =
                SineWave::new(frequency).take_duration(Duration::from_secs_f32(seconds)).fade_in(Duration::from_millis(8)).amplify(0.15);
            player.append(note);
        }
        player.sleep_until_end();
    });
}

/// The browser: the same notes through the page's audio (Web Audio). The
/// browser lets a page sound only after the user clicked or typed in it,
/// which a fit or an error always follows; any failure is ignored.
#[cfg(all(target_arch = "wasm32", not(test)))]
fn play(chime: Chime) {
    use web_sys::{AudioContext, OscillatorType};

    thread_local! {
        static AUDIO: Option<AudioContext> = AudioContext::new().ok();
    }
    AUDIO.with(|audio| {
        let Some(audio) = audio else { return };
        let _ = audio.resume();
        let mut at = audio.current_time();
        for &(frequency, seconds) in chime.notes() {
            let (frequency, seconds) = (frequency as f64, seconds as f64);
            let note = || -> Result<(), wasm_bindgen::JsValue> {
                let oscillator = audio.create_oscillator()?;
                oscillator.set_type(OscillatorType::Sine);
                oscillator.frequency().set_value(frequency as f32);
                let gain = audio.create_gain()?;
                // 8 ms fade in to 0.15, as the desktop's notes.
                gain.gain().set_value_at_time(0.0, at)?;
                gain.gain().linear_ramp_to_value_at_time(0.15, at + 0.008)?;
                gain.gain().set_value_at_time(0.15, at + seconds - 0.004)?;
                gain.gain().linear_ramp_to_value_at_time(0.0, at + seconds)?;
                oscillator.connect_with_audio_node(&gain)?;
                gain.connect_with_audio_node(&audio.destination())?;
                oscillator.start_with_when(at)?;
                oscillator.stop_with_when(at + seconds)?;
                Ok(())
            };
            let _ = note();
            at += seconds;
        }
    });
}
