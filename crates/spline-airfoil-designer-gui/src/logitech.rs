//! Optional high-resolution vertical scrolling on Windows. Some Logitech
//! software sends whole notches to the foreground window even while the
//! Bolt receiver is reporting fine steps. Observe those reports without
//! changing diversion, resolution or any other setting on the mouse.

use std::sync::{Arc, Mutex, Weak};
use std::time::{Duration, Instant};

use eframe::egui::{self, Event, MouseWheelUnit, RawInput, ViewportId};
use hidapi::{HidApi, HidDevice};

use crate::store::Store;

const KEY: &str = "motion/logitech_wheel";

#[derive(Default)]
pub struct Wheel {
    enabled: bool,
    inside: Option<ViewportId>,
    session: Option<Session>,
}

// eframe's app hook skips immediate viewports. An egui plugin handles
// native dialogs too. Only the app owns the reader, even though its worker
// needs a context to request repaints.
struct Hook(Weak<Mutex<Wheel>>);

impl egui::Plugin for Hook {
    fn debug_name(&self) -> &'static str {
        "Logitech wheel"
    }

    fn input_hook(&mut self, ctx: &egui::Context, input: &mut RawInput) {
        if let Some(wheel) = self.0.upgrade() {
            wheel.lock().unwrap().input(ctx, input);
        }
    }
}

impl Wheel {
    pub fn install(ctx: &egui::Context, store: &Store) -> Arc<Mutex<Self>> {
        let wheel = Arc::new(Mutex::new(Self::new(store)));
        ctx.add_plugin(Hook(Arc::downgrade(&wheel)));
        wheel
    }

    pub fn stop(&mut self) {
        self.session = None;
    }

    pub fn new(store: &Store) -> Self {
        Self { enabled: store.bool(KEY, false), ..Self::default() }
    }

    pub fn enabled(&self) -> bool {
        self.enabled
    }

    pub fn set_enabled(&mut self, enabled: bool, store: &mut Store) {
        if self.enabled != enabled {
            self.enabled = enabled;
            store.set_bool(KEY, enabled);
            self.session = None;
        }
    }

    fn input(&mut self, ctx: &egui::Context, input: &mut RawInput) {
        let id = input.viewport_id;
        for event in &input.events {
            match event {
                Event::PointerMoved(_) => self.inside = Some(id),
                Event::PointerGone if self.inside == Some(id) => self.inside = None,
                _ => {}
            }
        }
        if !self.enabled
            || !input.focused
            || self.inside != Some(id)
            || input.viewport().minimized == Some(true)
            || input.viewport().focused == Some(false)
        {
            if self
                .session
                .as_ref()
                .is_some_and(|s| s.id == id || self.inside != Some(s.id) || !input.viewports.contains_key(&s.id))
            {
                self.session = None;
            }
            return;
        }
        if self.session.as_ref().is_none_or(|s| s.id != id) {
            self.session = Some(Session::start(ctx.clone(), id));
        }
        if let Some(session) = &mut self.session {
            session.merge(ctx, input, Instant::now());
        }
    }
}

// Hold Windows line events briefly only after finding a compatible mouse.
// Either source can arrive first, on different repaints of the same turn.
const WAIT: Duration = Duration::from_millis(20);
const ECHO: Duration = Duration::from_millis(50);

#[derive(Default)]
struct Reports {
    ready: bool,
    notches: f64,
    last: Option<Instant>,
}

#[derive(Default)]
struct Session {
    id: ViewportId,
    reports: Arc<Mutex<Reports>>,
    pending: Vec<Event>,
    since: Option<Instant>,
}

impl Session {
    fn start(ctx: egui::Context, id: ViewportId) -> Self {
        let session = Self { id, ..Self::default() };
        if cfg!(test) {
            return session;
        }
        let reports = Arc::downgrade(&session.reports);
        // The worker has no owning reference between reads. Leaving the
        // window, losing focus or disabling the preference ends the session.
        let _ = std::thread::Builder::new().name("Logitech wheel".into()).spawn(move || listen(reports, ctx, id));
        session
    }

    fn merge(&mut self, ctx: &egui::Context, input: &mut RawInput, now: Instant) {
        let (ready, notches, last) = {
            let mut reports = self.reports.lock().unwrap();
            (reports.ready, std::mem::take(&mut reports.notches), reports.last)
        };
        let direct = notches != 0.0 || last.is_some_and(|t| now.saturating_duration_since(t) < ECHO);
        if direct {
            self.pending.clear();
            self.since = None;
        }
        if ready || direct {
            input.events.retain_mut(|event| {
                let Event::MouseWheel { unit: MouseWheelUnit::Line, delta, source, .. } = event else { return true };
                if delta.y == 0.0 || matches!(source, egui::MouseWheelSource::Trackpad | egui::MouseWheelSource::Momentum) {
                    return true;
                }
                // Preserve horizontal scrolling, including a separate thumb wheel.
                let y = std::mem::take(&mut delta.y);
                let keep = delta.x != 0.0;
                if !direct {
                    self.since.get_or_insert(now);
                    let mut vertical = event.clone();
                    if let Event::MouseWheel { delta, .. } = &mut vertical {
                        *delta = egui::vec2(0.0, y);
                    }
                    self.pending.push(vertical);
                }
                keep
            });
        }
        if let Some(start) = self.since {
            let elapsed = now.duration_since(start);
            if !ready || elapsed >= WAIT {
                input.events.append(&mut self.pending);
                self.since = None;
            } else {
                ctx.request_repaint_after_for(WAIT - elapsed, self.id);
            }
        }
        if notches != 0.0 {
            let modifiers = input
                .events
                .iter()
                .rev()
                .find_map(|event| match event {
                    Event::ModifiersChanged(m) => Some(*m),
                    _ => None,
                })
                .unwrap_or_else(|| ctx.input_for(self.id, |i| i.modifiers));
            input.events.push(Event::MouseWheel {
                unit: MouseWheelUnit::Line,
                delta: egui::vec2(0.0, notches as f32),
                modifiers,
                phase: egui::TouchPhase::Move,
                source: egui::MouseWheelSource::Wheel,
            });
        }
    }
}

// HID++ 2.0 feature 0x2121, HiRes Wheel, tables 2, 4 and 9.
// https://lekensteyn.nl/files/logitech/x2121_hires_wheel.pdf
struct Mouse {
    slot: u8,
    feature: u8,
    multiplier: u8,
}

impl Mouse {
    fn probe(device: &HidDevice, slot: u8) -> Option<Self> {
        // Root.getFeature, getWheelCapability and getWheelMode only.
        let feature = query(device, [slot, 0, 0x0d, 0x21, 0x21])?;
        if feature == 0 {
            return None;
        }
        let multiplier = query(device, [slot, feature, 0x0d, 0, 0])?;
        let mode = query(device, [slot, feature, 0x1d, 0, 0])?;
        (multiplier > 1 && mode & 3 == 3).then_some(Self { slot, feature, multiplier })
    }

    fn notches(&self, bytes: &[u8]) -> Option<f64> {
        let &[0x11, slot, feature, 0, flags, hi, lo, ..] = bytes else { return None };
        if slot != self.slot || feature != self.feature || flags & 0x10 == 0 {
            return None;
        }
        let counts = i16::from_be_bytes([hi, lo]);
        (counts != 0).then(|| f64::from(counts) / f64::from(self.multiplier))
    }
}

fn query(device: &HidDevice, request: [u8; 5]) -> Option<u8> {
    let mut packet = [0; 20];
    packet[0] = 0x11;
    packet[1..6].copy_from_slice(&request);
    device.write(&packet).ok()?;
    let start = Instant::now();
    while start.elapsed() < Duration::from_millis(180) {
        let n = device.read_timeout(&mut packet, 30).ok()?;
        if n >= 5 && packet[0] == 0x11 && packet[1..4] == request[..3] {
            return Some(packet[4]);
        }
    }
    None
}

fn connect(reports: &Weak<Mutex<Reports>>) -> Option<(HidDevice, Mouse)> {
    let api = HidApi::new().ok()?;
    for info in api
        .device_list()
        .filter(|info| (info.vendor_id(), info.product_id(), info.usage_page(), info.usage()) == (0x046d, 0xc548, 0xff00, 2))
    {
        let Ok(device) = info.open_device(&api) else { continue };
        for slot in 1..=6 {
            reports.upgrade()?;
            if let Some(mouse) = Mouse::probe(&device, slot) {
                return Some((device, mouse));
            }
        }
    }
    None
}

fn listen(reports: Weak<Mutex<Reports>>, ctx: egui::Context, id: ViewportId) {
    while reports.strong_count() > 0 {
        if let Some((device, mouse)) = connect(&reports) {
            if let Some(shared) = reports.upgrade() {
                shared.lock().unwrap().ready = true;
            }
            let mut bytes = [0; 20];
            while reports.strong_count() > 0 {
                let Ok(n) = device.read_timeout(&mut bytes, 50) else { break };
                if let Some(delta) = mouse.notches(&bytes[..n]) {
                    let Some(shared) = reports.upgrade() else { return };
                    {
                        let mut buffer = shared.lock().unwrap();
                        buffer.notches += delta;
                        buffer.last = Some(Instant::now());
                    }
                    ctx.request_repaint_of(id);
                }
            }
            if let Some(shared) = reports.upgrade() {
                shared.lock().unwrap().ready = false;
            }
        }
        if reports.strong_count() == 0 {
            return;
        }
        // A sleeping mouse may not answer until it moves again.
        std::thread::sleep(Duration::from_secs(3));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn line(y: f32) -> Event {
        Event::MouseWheel {
            unit: MouseWheelUnit::Line,
            delta: egui::vec2(0.0, y),
            modifiers: Default::default(),
            phase: egui::TouchPhase::Move,
            source: egui::MouseWheelSource::Unknown,
        }
    }

    #[test]
    fn signed_counts_are_fractions_of_the_reported_multiplier() {
        let mouse = Mouse { slot: 1, feature: 18, multiplier: 15 };
        assert_eq!(mouse.notches(&[17, 1, 18, 0, 0x11, 0, 2]), Some(2.0 / 15.0));
        assert_eq!(mouse.notches(&[17, 1, 18, 0, 0x12, 255, 220]), Some(-36.0 / 15.0));
        for bytes in [
            &[17, 1, 18, 0, 0x11, 0][..],
            &[17, 2, 18, 0, 0x11, 0, 2],
            &[17, 1, 10, 0, 0x11, 0, 2],
            &[17, 1, 18, 1, 0x11, 0, 2],
            &[17, 1, 18, 0, 0x01, 0, 2],
            &[17, 1, 18, 0, 0x11, 0, 0],
        ] {
            assert_eq!(mouse.notches(bytes), None);
        }
    }

    #[test]
    fn direct_motion_replaces_windows_echo_in_either_order() {
        let ctx = egui::Context::default();
        let now = Instant::now();
        for order in [-1, 0, 1] {
            let mut session = Session::default();
            session.reports.lock().unwrap().ready = true;
            let mut input = RawInput::default();
            if order < 0 {
                input.events.push(line(1.0));
                session.merge(&ctx, &mut input, now);
                assert!(input.events.is_empty());
            }
            if order == 0 {
                input.events.push(line(1.0));
            }
            input.events.push(Event::ModifiersChanged(egui::Modifiers::SHIFT));
            let t = now + Duration::from_millis(8);
            *session.reports.lock().unwrap() = Reports { ready: true, notches: 2.0 / 15.0, last: Some(t) };
            session.merge(&ctx, &mut input, t);
            assert!(matches!(input.events.as_slice(), [Event::ModifiersChanged(_),
                Event::MouseWheel { delta, modifiers, .. }] if delta.y == 2.0 / 15.0 && modifiers.shift));
            input.events.clear();
            if order > 0 {
                input.events.push(line(1.0));
            }
            session.merge(&ctx, &mut input, t + WAIT);
            assert!(input.events.is_empty());
            session.merge(&ctx, &mut input, t + ECHO);
            assert!(input.events.is_empty());
        }
    }

    #[test]
    fn standard_wheels_fall_back_and_other_axes_pass_through() {
        let ctx = egui::Context::default();
        let mut session = Session::default();
        let now = Instant::now();
        let mut input = RawInput { events: vec![line(-1.0)], ..Default::default() };
        session.merge(&ctx, &mut input, now);
        assert_eq!(input.events, [line(-1.0)]);
        session.reports.lock().unwrap().ready = true;
        session.merge(&ctx, &mut input, now);
        assert!(input.events.is_empty());
        session.merge(&ctx, &mut input, now + WAIT);
        assert_eq!(input.events, [line(-1.0)]);
        let mut pixels = line(4.0);
        if let Event::MouseWheel { unit, .. } = &mut pixels {
            *unit = MouseWheelUnit::Point;
        }
        let mut horizontal = line(0.0);
        if let Event::MouseWheel { delta, .. } = &mut horizontal {
            delta.x = 2.0;
        }
        input.events = vec![horizontal.clone(), pixels.clone(), line(1.0)];
        session.reports.lock().unwrap().notches = 0.25;
        session.merge(&ctx, &mut input, now + ECHO);
        assert_eq!(input.events[..2], [horizontal, pixels]);
        assert_eq!(input.events.len(), 3);
    }

    #[test]
    fn egui_receives_one_fractional_event_for_both_scrolling_and_zoom() {
        let ctx = egui::Context::default();
        let mut store = Store::open();
        store.set_bool(KEY, true);
        let wheel = Wheel::install(&ctx, &store);
        let input = RawInput { events: vec![Event::PointerMoved(egui::pos2(32.0, 32.0))], ..Default::default() };
        ctx.run_ui(input, |_| {}).textures_delta.clear();
        let reports = wheel.lock().unwrap().session.as_ref().unwrap().reports.clone();
        *reports.lock().unwrap() = Reports { ready: true, notches: 2.0 / 15.0, last: Some(Instant::now()) };
        let input = RawInput { events: vec![line(1.0)], ..Default::default() };
        let mut output = ctx.run_ui(input, |ui| {
            let notches = crate::widgets::wheel_notches(ui.ctx());
            assert!((notches - 2.0 / 15.0).abs() < 1e-7);
            assert!((crate::widgets::wheel_log_zoom(notches).exp() - 1.0404).abs() < 1e-7);
            assert!(ui.input(|i| i.smooth_scroll_delta.y) > 0.0);
        });
        output.textures_delta.clear();
    }

    #[test]
    fn opt_in_is_saved_and_losing_focus_releases_the_reader() {
        let mut store = Store::open();
        let mut wheel = Wheel::new(&store);
        let ctx = egui::Context::default();
        let mut input = RawInput { events: vec![Event::PointerMoved(egui::Pos2::ZERO), line(1.0)], ..Default::default() };
        wheel.input(&ctx, &mut input);
        assert!(!wheel.enabled() && wheel.session.is_none());
        wheel.set_enabled(true, &mut store);
        assert!(Wheel::new(&store).enabled());
        for leave in [false, true] {
            wheel.session = Some(Session::default());
            input.focused = leave;
            if leave {
                input.events.push(Event::PointerGone);
            }
            wheel.input(&ctx, &mut input);
            assert!(wheel.session.is_none());
            assert_eq!(input.events[1], line(1.0));
        }
        wheel.set_enabled(false, &mut store);
        assert!(!Wheel::new(&store).enabled());
    }
}
