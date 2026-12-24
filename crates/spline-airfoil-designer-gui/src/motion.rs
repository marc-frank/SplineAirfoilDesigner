//! Universal wheel smoothing and momentum across every platform and mouse.
//!
//! A two-stage momentum cascade (`dr1/dt = -r1 / τ_rise`,
//! `dr2/dt = r1 / τ_rise - r2 / τ_decay`) gives every wheel step a crisp
//! ramp-up (`τ_rise = 0.10 T`) feeding a smooth momentum coast tail
//! (`τ_decay = 0.40 T`) with zero overshoot and exact distance conservation.
//!
//! Trackpad and OS-momentum events pass through untouched, so native touch
//! gestures remain 1:1, where the system tells them from a wheel: macOS and
//! Wayland report them in points (`Point`), macOS also with their source
//! (`Trackpad`, `Momentum`). In the browser (whose pixels are made lines by
//! `widgets::wheel_as_desktop`), on Windows and on X11 the events do not
//! say which device they are of: a touchpad there is treated as a wheel and
//! glides like one.

use std::collections::HashMap;

use eframe::egui::{self, emath::TSTransform, Event, MouseWheelSource, MouseWheelUnit, RawInput, ViewportId};

/// Stage time constants as fractions of the configured duration `T`:
/// at 350 ms scrolling, `τ_rise = 35 ms` and `τ_decay = 140 ms`;
/// at 650 ms zooming, `τ_rise = 65 ms` and `τ_decay = 260 ms`.
const RISE_SHARE: f64 = 0.10;
const DECAY_SHARE: f64 = 0.40;

/// What is left of a glide when it ends, too little to be seen: the last
/// step goes all of it, so the way is exact and the repaints end. Of a
/// scroll in points, of a zoom in its logarithm (a tenth of a point at
/// 1000 points from the pointer), of the trace as a share of the stretch
/// in view.
pub const SCROLL_SETTLE: f64 = 0.05;
pub const ZOOM_SETTLE: f64 = 1e-4;
pub const STRETCH_SETTLE: f64 = 5e-5;

/// One axis of a two-stage wheel momentum glide.
#[derive(Clone, Copy, Debug, Default)]
pub struct GlideAxis {
    /// Fast input reservoir (`τ_rise`).
    r1: f64,
    /// Momentum coast reservoir (`τ_decay`).
    r2: f64,
    /// True after a new impulse starts from rest, so the first step excludes
    /// prior idle time before the wheel event arrived.
    fresh: bool,
}

impl GlideAxis {
    pub fn push(&mut self, delta: f64) {
        if delta == 0.0 || !delta.is_finite() {
            return;
        }
        if !self.active() {
            self.fresh = true;
        }
        // Reversing direction immediately brakes opposing coasting momentum
        // by folding it back into stage 1 while preserving exact algebraic travel.
        if self.r2 != 0.0 && delta.signum() != self.r2.signum() {
            self.r1 += self.r2;
            self.r2 = 0.0;
        }
        self.r1 += delta;
    }

    pub fn active(&self) -> bool {
        self.r1 != 0.0 || self.r2 != 0.0
    }

    pub fn fresh(&self) -> bool {
        self.fresh
    }

    pub fn clear(&mut self) {
        *self = Self::default();
    }

    /// Adjust remaining travel when both view and target are shifted externally
    /// (e.g. clamping a simultaneous pan on the trace).
    pub fn shift_remaining(&mut self, delta: f64) {
        if delta.is_finite() {
            self.r1 += delta;
        }
    }

    /// Advance by `dt` seconds over nominal duration `duration_ms` and return
    /// the displacement to apply on this frame.
    pub fn advance(&mut self, dt: f64, duration_ms: u64, settle: f64) -> f64 {
        if !self.active() {
            return 0.0;
        }
        self.fresh = false;
        if duration_ms == 0 {
            let step = self.r1 + self.r2;
            self.clear();
            return step;
        }
        let dt = dt.clamp(0.0, 0.1);
        let t = duration_ms as f64 / 1000.0;
        let tr = RISE_SHARE * t;
        let td = DECAY_SHARE * t;
        let a1 = (-dt / tr).exp();
        let a2 = (-dt / td).exp();
        let nr1 = self.r1 * a1;
        let nr2 = self.r2 * a2 + self.r1 * (td / (td - tr)) * (a2 - a1);
        if nr1.abs() + nr2.abs() <= settle {
            let step = self.r1 + self.r2;
            self.clear();
            return step;
        }
        let step = (self.r1 + self.r2) - (nr1 + nr2);
        self.r1 = nr1;
        self.r2 = nr2;
        step
    }

    /// Advance using `ctx`'s frame clock and request another repaint until
    /// settled.
    pub fn step_ctx(&mut self, ctx: &egui::Context, duration_ms: u64, settle: f64) -> f64 {
        if !self.active() {
            return 0.0;
        }
        let dt = step_dt(ctx, self.fresh);
        let step = self.advance(dt, duration_ms, settle);
        if self.active() {
            ctx.request_repaint();
        }
        step
    }
}

/// Frame time step for a glide: excludes idle time before the wheel event on
/// the first frame of a glide started from rest.
pub fn step_dt(ctx: &egui::Context, fresh: bool) -> f64 {
    f64::from(ctx.input(|i| if fresh { i.stable_dt.min(i.predicted_dt) } else { i.stable_dt }))
}

#[derive(Default)]
struct ViewportScroll {
    axes: [GlideAxis; 2],
    taken: Vec<Event>,
    emitted: egui::Vec2,
}

struct ScrollMotion {
    scroll_ms: u64,
    viewports: HashMap<ViewportId, ViewportScroll>,
}

/// Install universal wheel scrolling and horizontal-pan smoothing on `ctx`.
/// Register after platform wheel normalization (`windows_wheel::install`).
pub fn install(ctx: &egui::Context, scroll_ms: u64) {
    ctx.add_plugin(ScrollMotion { scroll_ms, viewports: HashMap::new() });
    ctx.add_plugin(Entrances);
}

pub fn set_scroll_ms(ctx: &egui::Context, scroll_ms: u64) {
    let _ = ctx.with_plugin::<ScrollMotion, _>(|m| m.scroll_ms = scroll_ms);
}

/// Ends the glides of the window's scroll: across and down, or down alone.
pub fn cancel_scroll(ctx: &egui::Context, down_only: bool) {
    let id = ctx.viewport_id();
    let _ = ctx.with_plugin::<ScrollMotion, _>(|m| {
        if let Some(vp) = m.viewports.get_mut(&id) {
            vp.axes[usize::from(down_only)..].iter_mut().for_each(GlideAxis::clear);
        }
    });
}

fn is_discrete_wheel(event: &Event) -> bool {
    matches!(
        event,
        Event::MouseWheel { unit: MouseWheelUnit::Line | MouseWheelUnit::Page, source, .. }
            if !matches!(source, MouseWheelSource::Trackpad | MouseWheelSource::Momentum)
    )
}

impl egui::Plugin for ScrollMotion {
    fn debug_name(&self) -> &'static str {
        "Wheel scroll motion"
    }

    fn input_hook(&mut self, ctx: &egui::Context, input: &mut RawInput) {
        if !input.events.iter().any(is_discrete_wheel) {
            return;
        }
        let (line_speed, horiz_mod, vert_mod, zoom_mod) = ctx.options(|o| {
            (
                o.input_options.line_scroll_speed,
                o.input_options.horizontal_scroll_modifier,
                o.input_options.vertical_scroll_modifier,
                o.input_options.zoom_modifier,
            )
        });
        let page_height = input.screen_rect.map_or_else(|| ctx.viewport_rect().height(), |r| r.height());
        let vp = self.viewports.entry(input.viewport_id).or_default();
        for event in input.events.iter_mut().filter(|e| is_discrete_wheel(e)) {
            // Hold until `on_begin_pass` so egui's built-in 100 ms filter does
            // not double-count these events while plots and fields still see
            // the original `Event::MouseWheel` events.
            vp.taken.push(event.clone());
            if let Event::MouseWheel { unit, delta, modifiers, .. } = event {
                if !modifiers.matches_any(zoom_mod) {
                    let mut pts = *delta * if *unit == MouseWheelUnit::Page { page_height } else { line_speed };
                    let is_h = modifiers.matches_any(horiz_mod);
                    let is_v = modifiers.matches_any(vert_mod);
                    if is_h && !is_v {
                        pts = egui::vec2(pts.x + pts.y, 0.0);
                    } else if !is_h && is_v {
                        pts = egui::vec2(0.0, pts.x + pts.y);
                    }
                    vp.axes[0].push(f64::from(pts.x));
                    vp.axes[1].push(f64::from(pts.y));
                }
                // egui is told of the step without its distance: it notes
                // when the user scrolled, so no tooltip opens meanwhile, and
                // draws the frame after, which shows what this one scrolls.
                *delta = egui::Vec2::ZERO;
            }
        }
    }

    fn on_begin_pass(&mut self, ui: &mut egui::Ui) {
        if ui.ctx().current_pass_index() != 0 {
            return;
        }
        let id = ui.ctx().viewport_id();
        let Some(vp) = self.viewports.get_mut(&id) else { return };
        if !vp.taken.is_empty() {
            let taken = std::mem::take(&mut vp.taken);
            ui.ctx().input_mut(|i| {
                i.events.retain(|e| !is_discrete_wheel(e));
                i.events.extend(taken);
            });
        }
        let dx = vp.axes[0].step_ctx(ui.ctx(), self.scroll_ms, SCROLL_SETTLE) as f32;
        let dy = vp.axes[1].step_ctx(ui.ctx(), self.scroll_ms, SCROLL_SETTLE) as f32;
        vp.emitted = egui::vec2(dx, dy);
        if vp.emitted != egui::Vec2::ZERO {
            ui.ctx().input_mut(|i| i.smooth_scroll_delta += vp.emitted);
        }
    }

    fn on_end_pass(&mut self, ui: &mut egui::Ui) {
        if ui.ctx().current_pass_index() != 0 {
            return;
        }
        let id = ui.ctx().viewport_id();
        let Some(vp) = self.viewports.get_mut(&id) else { return };
        if vp.emitted != egui::Vec2::ZERO {
            let rem = ui.ctx().input(|i| i.smooth_scroll_delta);
            if vp.emitted.x != 0.0 && rem.x != 0.0 {
                vp.axes[0].clear();
            }
            if vp.emitted.y != 0.0 && rem.y != 0.0 {
                vp.axes[1].clear();
            }
            // Columns view redirects vertical scroll into horizontal when all
            // rows fit; stop the vertical glide if that horizontal scroll hit
            // its bound and went unconsumed.
            if vp.emitted.x == 0.0 && vp.emitted.y != 0.0 && rem.x != 0.0 && rem.y == 0.0 {
                vp.axes[1].clear();
            }
            vp.emitted = egui::Vec2::ZERO;
        }
    }
}

/// The time of a transition in seconds, and how often they were ended all
/// at once ([`settle`]).
#[derive(Clone, Copy, Default)]
struct Transitions {
    seconds: f64,
    settled: u32,
}

fn transitions_id() -> egui::Id {
    egui::Id::unique("transitions")
}

fn transitions(ctx: &egui::Context) -> Transitions {
    ctx.data(|d| d.get_temp(transitions_id())).unwrap_or_default()
}

/// How long a transition takes: what is chosen, opened or shown moves to
/// where it goes in this time, slowing down as it arrives. 0: at once.
pub fn set_transition_ms(ctx: &egui::Context, ms: u64) {
    ctx.data_mut(|d| d.get_temp_mut_or_default::<Transitions>(transitions_id()).seconds = ms as f64 / 1000.0);
}

/// Every transition is at its end: what is drawn next is drawn as it is
/// (the colours changed, say).
pub fn settle(ctx: &egui::Context) {
    ctx.data_mut(|d| d.get_temp_mut_or_default::<Transitions>(transitions_id()).settled += 1);
}

fn time(ctx: &egui::Context) -> f64 {
    ctx.input(|i| i.time)
}

/// How much of the way, 0 to 1, what began to move at `start` for `seconds`
/// has gone when the frame drawn now shows, slowing down as it arrives.
/// Until it is there, the next frame follows this one.
fn way(ctx: &egui::Context, start: f64, seconds: f64) -> f32 {
    let t = (time(ctx) + ctx.input(|i| f64::from(i.predicted_dt)) - start) / seconds.max(f64::MIN_POSITIVE);
    if t >= 1.0 {
        return 1.0;
    }
    ctx.request_repaint();
    egui::emath::easing::cubic_out(t.max(0.0) as f32)
}

/// How much longer than a control's a movement across a plot takes, which
/// goes farther.
const PLOT_SHARE: f64 = 1.5;

/// How far a movement on a plot has gone, 0 to 1: it begins (`start`) where
/// this is asked first.
pub fn on_plot(ctx: &egui::Context, start: &mut Option<f64>) -> f32 {
    let seconds = transitions(ctx).seconds * PLOT_SHARE;
    way(ctx, *start.get_or_insert_with(|| time(ctx)), seconds)
}

/// What `id` has shown and is on its way to.
#[derive(Clone)]
struct Tween<T> {
    key: u64,
    from: T,
    /// As it was drawn last.
    at: T,
    start: f64,
    pass: u64,
    settled: u32,
}

/// `to`, or a value on the way there from what `id` showed before: the way
/// begins where `key` changes, not where `to` does, so what moves for
/// another reason (a scroll, the window's size) is not followed late. What
/// was not drawn in the pass before is at its place at once. `share`
/// is of a transition's whole time.
fn tween<T: Clone + Send + Sync + 'static>(ctx: &egui::Context, id: egui::Id, key: impl std::hash::Hash, to: T, share: f64, between: impl Fn(&T, &T, f32) -> T) -> T {
    let Transitions { seconds, settled } = transitions(ctx);
    let seconds = seconds * share;
    if seconds <= 0.0 {
        return to;
    }
    let key = {
        use std::hash::Hasher;
        let mut h = std::collections::hash_map::DefaultHasher::new();
        key.hash(&mut h);
        h.finish()
    };
    let (now, pass) = (time(ctx), ctx.cumulative_pass_nr());
    let last = ctx.data(|d| d.get_temp::<Tween<T>>(id)).filter(|t| t.pass + 1 >= pass && t.settled == settled);
    let mut tween = match last {
        Some(t) if t.key == key => t,
        Some(t) => Tween { key, from: t.at.clone(), start: now, ..t },
        None => Tween { key, from: to.clone(), at: to.clone(), start: f64::NEG_INFINITY, pass, settled },
    };
    let t = way(ctx, tween.start, seconds);
    tween.at = if t < 1.0 { between(&tween.from, &to, t) } else { to };
    tween.pass = pass;
    let at = tween.at.clone();
    ctx.data_mut(|d| d.insert_temp(id, tween));
    at
}

/// How far `id` is open, 0 to 1: on its way since `open` changed.
pub fn opening(ctx: &egui::Context, id: egui::Id, open: bool) -> f32 {
    tween(ctx, id, open, f32::from(u8::from(open)), 1.0, |a, b, t| egui::lerp(*a..=*b, t))
}

/// How far what came last to `id` has come, 0 to 1: on its way since `key`
/// changed.
pub fn arrival(ctx: &egui::Context, id: egui::Id, key: impl std::hash::Hash) -> f32 {
    let come = std::cell::Cell::new(1.0);
    tween(ctx, id, key, (), 1.0, |_, _, t| come.set(t));
    come.get()
}

/// Where the marker `id` of what is chosen stands: at `to`, or on its way
/// there from the choice before, `key` telling them apart. Both are places
/// from `origin`, which may move.
pub fn slide(ctx: &egui::Context, id: egui::Id, key: impl std::hash::Hash, origin: egui::Pos2, to: egui::Rect) -> egui::Rect {
    let to = to.translate(-origin.to_vec2());
    tween(ctx, id, key, to, 1.0, |a, b, t| a.lerp_towards(b, t)).translate(origin.to_vec2())
}

/// How a page chosen by tabs comes in: from the side its tab lies on, over
/// the last stretch, fading in. Only what is painted moves, as of a menu.
#[derive(Clone, Copy, Default)]
pub struct Page {
    /// How far beside its place it is, and how much of it is not there yet.
    by: f32,
    missing: f32,
}

/// The page `key` of those `id` tells apart, `place` along its tabs: on its
/// way in since `key` changed.
pub fn page(ctx: &egui::Context, id: egui::Id, key: impl std::hash::Hash, place: f32) -> Page {
    let page = std::cell::Cell::new(Page::default());
    tween(ctx, id, key, place, 1.0, |from, to, t| {
        let side = if to < from { -1.0 } else { 1.0 };
        page.set(Page { by: side * (1.0 - t) * crate::theme::size::PAGE_SLIDE, missing: 1.0 - t });
        *to
    });
    page.get()
}

impl Page {
    /// What of the page `add` draws in `rect`, on `ground`.
    pub fn show<R>(self, ui: &mut egui::Ui, rect: egui::Rect, ground: egui::Color32, add: impl FnOnce(&mut egui::Ui) -> R) -> R {
        let layer = ui.layer_id();
        let first = ui.ctx().graphics_mut(|g| g.entry(layer).next_idx());
        let drawn = add(ui);
        if self.missing > 0.0 {
            let beside = TSTransform::from_translation(egui::vec2(self.by, 0.0));
            ui.ctx().graphics_mut(|g| {
                let list = g.entry(layer);
                for i in first.0..list.next_idx().0 {
                    list.mutate_shape(egui::layers::ShapeIdx(i), |s| {
                        s.transform_after_tessellation = beside * s.transform_after_tessellation;
                        s.clip_rect = beside.mul_rect(s.clip_rect).intersect(rect);
                    });
                }
            });
            ui.painter().rect_filled(rect, 0.0, crate::theme::faint(ground, self.missing));
        }
        drawn
    }
}

/// The fill of the control `id`: `to`, or on its way there from the colour
/// before, in half a transition's time.
pub fn fade(ctx: &egui::Context, id: egui::Id, to: egui::Color32) -> egui::Color32 {
    tween(ctx, id, to, to, 0.5, |a, b, t| a.lerp_to_gamma(*b, t))
}

/// Menus, popovers, tooltips and dialogs inside the window come in: they
/// fade in, and one a click opened grows out of where it was clicked. Only
/// what is painted moves: what is under the pointer is where it stays. They
/// close at once.
struct Entrances;

/// How long after a click what it opened is there, in seconds; the time of
/// the click is known to a rounding error.
const CLICKED: f64 = 0.1;

impl egui::Plugin for Entrances {
    fn debug_name(&self) -> &'static str {
        "Entrances"
    }

    fn on_end_pass(&mut self, ui: &mut egui::Ui) {
        let ctx = ui.ctx();
        let seconds = transitions(ctx).seconds;
        if seconds <= 0.0 {
            return;
        }
        let clicked = ctx.input(|i| i.pointer.latest_pos().map(|at| (at, i.time - f64::from(i.pointer.time_since_last_click()))));
        for layer in ctx.memory(|m| m.areas().visible_layer_ids()) {
            let state = egui::AreaState::load(ctx, layer.id);
            let Some((state, since)) = state.and_then(|s| Some((s, s.last_became_visible_at?))) else { continue };
            let shown = way(ctx, since, seconds);
            if shown >= 1.0 {
                continue;
            }
            // A click a few frames before it opened it.
            let from = clicked.filter(|(_, at)| (since - at).abs() < CLICKED).map(|(at, _)| state.rect().clamp(at).to_vec2());
            let grown = from.map_or(TSTransform::IDENTITY, |from| {
                TSTransform::from_translation(from) * TSTransform::from_scaling(egui::lerp(crate::theme::size::ENTRANCE_SCALE..=1.0, shown)) * TSTransform::from_translation(-from)
            });
            ctx.graphics_mut(|g| {
                let Some(list) = g.get_mut(layer) else { return };
                for i in 0..list.next_idx().0 {
                    list.mutate_shape(egui::layers::ShapeIdx(i), |s| {
                        egui::epaint::shape_transform::adjust_colors(&mut s.shape, move |c| {
                            if *c != egui::Color32::PLACEHOLDER {
                                *c = crate::theme::faint(*c, shown);
                            }
                        });
                    });
                }
                list.transform_after_rounding(grown);
            });
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn glide_preserves_exact_distance_and_coasts_with_chrome_like_momentum() {
        let mut g = GlideAxis::default();
        g.push(40.0);
        let dt = 1.0 / 60.0;
        let first = g.advance(dt, 350, SCROLL_SETTLE);
        let second = g.advance(dt, 350, SCROLL_SETTLE);
        // Smooth ramp-up from rest, then long momentum coast tail.
        assert!(first > 0.0 && second > first, "first={first}, second={second}");
        let mut total = first + second;
        for _ in 0..150 {
            total += g.advance(dt, 350, SCROLL_SETTLE);
        }
        assert!(!g.active());
        assert!((total - 40.0).abs() < 1e-9, "total={total}");
    }

    #[test]
    fn consecutive_spins_build_momentum_and_reversals_brake_without_overshoot() {
        let mut g = GlideAxis::default();
        let dt = 1.0 / 60.0;
        let mut total = 0.0;
        for _ in 0..6 {
            g.push(40.0);
            total += g.advance(dt, 350, SCROLL_SETTLE);
        }
        assert!(g.r2 > 50.0, "continuous spin fills momentum reservoir: {}", g.r2);
        // Reversing brakes coasting reservoir while conserving algebraic sum.
        g.push(-40.0);
        assert_eq!(g.r2, 0.0);
        for _ in 0..150 {
            total += g.advance(dt, 350, SCROLL_SETTLE);
        }
        assert!((total - 200.0).abs() < 1e-9, "total={total}");
    }

    /// A glide ends once what is left cannot be seen: a notch scrolls for
    /// about a second and zooms for little more than two (review finding
    /// 436).
    #[test]
    fn a_glide_ends_once_nothing_more_can_be_seen_to_move() {
        let frames = |distance: f64, duration_ms: u64, settle: f64| {
            let mut g = GlideAxis::default();
            g.push(distance);
            let (mut frames, mut total, mut last) = (0, 0.0, 0.0);
            while g.active() {
                last = g.advance(1.0 / 60.0, duration_ms, settle);
                total += last;
                frames += 1;
            }
            assert!((total - distance).abs() < 1e-9, "the whole way: {total}");
            assert!(last < 2.0 * settle, "no jump at the end: {last}");
            frames
        };
        let scroll = frames(40.0, 350, SCROLL_SETTLE);
        let zoom = frames(crate::widgets::wheel_log_zoom(1.0), 650, ZOOM_SETTLE);
        assert!((50..=65).contains(&scroll), "{scroll} frames of a scroll");
        assert!((110..=140).contains(&zoom), "{zoom} frames of a zoom");
    }

    #[test]
    fn zero_duration_moves_immediately() {
        let mut g = GlideAxis::default();
        g.push(13.333);
        assert!((g.advance(1.0 / 60.0, 0, SCROLL_SETTLE) - 13.333).abs() < 1e-12);
        assert!(!g.active());
    }

    #[test]
    fn fractional_steps_glide_smoothly_instead_of_snapping_in_one_frame() {
        let mut g = GlideAxis::default();
        let tiny = 40.0 / 120.0;
        g.push(tiny);
        let first = g.advance(1.0 / 60.0, 350, SCROLL_SETTLE);
        assert!(first > 0.0 && first < tiny * 0.25, "first={first} of {tiny}");
        assert!(g.active());
        let mut total = first;
        for _ in 0..150 {
            total += g.advance(1.0 / 60.0, 350, SCROLL_SETTLE);
        }
        assert!((total - tiny).abs() < 1e-9);
    }

    fn wheel_step(notches: f32) -> Event {
        Event::MouseWheel { unit: MouseWheelUnit::Line, delta: egui::vec2(0.0, notches), modifiers: Default::default(), phase: egui::TouchPhase::Move, source: MouseWheelSource::Wheel }
    }

    /// egui is told of a wheel step: no tooltip opens while the wheel
    /// scrolls, however long that takes, and one does once it rests.
    /// Review finding 87.
    #[test]
    fn no_tooltip_opens_while_the_wheel_scrolls() {
        let ctx = egui::Context::default();
        install(&ctx, 350);
        let mut open = false;
        let mut frame = |k: usize, events: Vec<Event>| {
            let input = RawInput { time: Some(k as f64 / 60.0), events, ..Default::default() };
            let mut output = ctx.run_ui(input, |ui| {
                let row = ui.allocate_response(egui::vec2(200.0, 200.0), egui::Sense::hover());
                open = row.is_tooltip_open();
                row.on_hover_text("what the row says");
            });
            output.textures_delta.clear();
            open
        };
        frame(0, vec![Event::PointerMoved(egui::pos2(60.0, 60.0))]);
        for k in 1..90 {
            let events = if k % 6 == 1 { vec![wheel_step(-1.0)] } else { vec![] };
            assert!(!frame(k, events), "open in frame {k}");
        }
        assert!((90..180).any(|k| frame(k, vec![])), "at rest it opens");
    }

    /// With no glide a step is on screen once the window comes to rest: the
    /// frame that scrolls asks for the one that draws it. The step moves the
    /// content once. Review finding 87.
    #[test]
    fn a_step_without_a_glide_is_drawn_before_the_window_rests() {
        let ctx = egui::Context::default();
        install(&ctx, 0);
        let mut time = 0.0;
        let mut top = 0.0;
        // Frames until egui asks for none at once.
        let mut settle = |events: Vec<Event>| {
            let mut events = Some(events);
            for _ in 0..200 {
                time += 1.0 / 60.0;
                let input = RawInput { time: Some(time), events: events.take().unwrap_or_default(), ..Default::default() };
                let mut output = ctx.run_ui(input, |ui| {
                    egui::ScrollArea::vertical().max_height(200.0).show(ui, |ui| {
                        top = ui.allocate_response(egui::vec2(200.0, 2000.0), egui::Sense::hover()).rect.top();
                    });
                });
                output.textures_delta.clear();
                if output.viewport_output[&ViewportId::ROOT].repaint_delay > std::time::Duration::from_millis(100) {
                    return top;
                }
            }
            panic!("the window does not rest");
        };
        let before = settle(vec![Event::PointerMoved(egui::pos2(60.0, 60.0))]);
        assert_eq!(settle(vec![wheel_step(-1.0)]), before - 40.0);
        assert_eq!(settle(vec![wheel_step(-1.0)]), before - 80.0);
    }
}
