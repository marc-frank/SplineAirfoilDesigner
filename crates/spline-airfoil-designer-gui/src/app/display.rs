//! The plot and view choices kept between sessions: the plot toggles and
//! their settings, the trace, the live preview, the convergence axes and
//! the runs plot's columns. Each is one entry of [`CHOICES`], from which
//! they are both written and read.

use serde_json::Value;

use crate::app::App;
use crate::dialogs::{COMB_DENSITIES, COMB_HEIGHTS};
use crate::job::LiveMode;
use crate::overlays::Quantity;
use crate::plots::{CombLaw, CURVE_DENSITIES};
use crate::runs::{XAxis, COLUMNS};
use crate::trace::Channel;

/// What a choice is, and how a value kept is taken: one it cannot be
/// leaves it as it is.
enum Choice {
    /// On or off.
    Flag(fn(&mut App) -> &mut bool),
    /// A whole number, held within its limits.
    Count(fn(&mut App) -> &mut usize, (usize, usize)),
    /// Any other: the value kept for it, and what takes one.
    Other(fn(&App) -> Value, fn(&mut App, &Value)),
}

/// Every choice with the key it is kept under.
const CHOICES: [(&str, Choice); 24] = [
    ("display/curve", Choice::Flag(|a| &mut a.main_plot.show_curve)),
    ("display/curve_density", Choice::Count(|a| &mut a.main_plot.curve_density, CURVE_DENSITIES)),
    ("display/polygon", Choice::Flag(|a| &mut a.main_plot.show_polygon)),
    ("display/knots", Choice::Flag(|a| &mut a.main_plot.show_knots)),
    ("display/extrema", Choice::Flag(|a| &mut a.main_plot.show_extrema)),
    ("display/comb", Choice::Flag(|a| &mut a.main_plot.comb_on)),
    (
        "display/comb_quantity",
        Choice::Other(
            |a| a.main_plot.comb.quantity.order().into(),
            |a, kept| a.main_plot.comb.quantity = kept.as_i64().map_or(a.main_plot.comb.quantity, Quantity::of_order),
        ),
    ),
    (
        "display/comb_linear",
        Choice::Other(
            |a| (a.main_plot.comb.law == CombLaw::Linear).into(),
            |a, kept| a.main_plot.comb.law = kept.as_bool().map_or(a.main_plot.comb.law, |linear| if linear { CombLaw::Linear } else { CombLaw::Compressed }),
        ),
    ),
    ("display/comb_auto", Choice::Flag(|a| &mut a.main_plot.comb.auto)),
    // The comb's numbers as their fields take them (dialogs::comb_toggle).
    (
        "display/comb_height",
        Choice::Other(
            |a| a.main_plot.comb.height.into(),
            |a, kept| a.main_plot.comb.height = kept.as_f64().map_or(a.main_plot.comb.height, |height| height.clamp(COMB_HEIGHTS.0, COMB_HEIGHTS.1)),
        ),
    ),
    ("display/comb_density", Choice::Count(|a| &mut a.main_plot.comb.density, COMB_DENSITIES)),
    ("display/deviation", Choice::Flag(|a| &mut a.main_plot.deviation_on)),
    ("display/deviation_auto", Choice::Flag(|a| &mut a.main_plot.deviation_auto)),
    (
        "display/deviation_scale",
        Choice::Other(
            |a| a.main_plot.deviation_scale.into(),
            |a, kept| a.main_plot.deviation_scale = kept.as_f64().filter(|scale| *scale > 0.0).unwrap_or(a.main_plot.deviation_scale),
        ),
    ),
    ("display/trace_deviation", Choice::Flag(|a| &mut a.trace.deviation)),
    ("display/trace_curvature", Choice::Flag(|a| &mut a.trace.curvature)),
    (
        "display/trace_last",
        Choice::Other(
            |a| (a.trace.last == Channel::Curvature).into(),
            |a, kept| a.trace.last = kept.as_bool().map_or(a.trace.last, |curvature| if curvature { Channel::Curvature } else { Channel::Deviation }),
        ),
    ),
    ("display/trace_data_curvature", Choice::Flag(|a| &mut a.trace.data_curvature)),
    ("display/mix_sources", Choice::Flag(|a| &mut a.mix_view.plot.show_compared)),
    (
        "display/live",
        Choice::Other(
            |a| (a.live_mode as usize).into(),
            |a, kept| a.live_mode = kept.as_i64().map_or(a.live_mode, |mode| LiveMode::ALL[mode.clamp(0, LiveMode::ALL.len() as i64 - 1) as usize]),
        ),
    ),
    (
        "display/loss_x",
        Choice::Other(
            |a| a.loss().x_axis.into(),
            |a, kept| a.set_loss_axes(kept.as_i64().map_or(a.loss().x_axis, |axis| axis.clamp(0, 1) as usize), a.loss().log_mode),
        ),
    ),
    (
        "display/loss_log",
        Choice::Other(
            |a| a.loss().log_mode.into(),
            |a, kept| a.set_loss_axes(a.loss().x_axis, kept.as_i64().map_or(a.loss().log_mode, |mode| mode.clamp(0, 3) as usize)),
        ),
    ),
    (
        "display/runs_x",
        Choice::Other(
            |a| a.explorer.x_axis.name().into(),
            |a, kept| a.explorer.x_axis = kept.as_str().and_then(XAxis::named).unwrap_or(a.explorer.x_axis),
        ),
    ),
    (
        "display/runs_y",
        Choice::Other(
            |a| COLUMNS[a.explorer.y_column].name.into(),
            |a, kept| a.explorer.y_column = COLUMNS.iter().position(|c| Some(c.name) == kept.as_str()).unwrap_or(a.explorer.y_column),
        ),
    ),
];

impl App {
    /// The value of every choice, under its key.
    pub(crate) fn display(&mut self) -> Vec<(&'static str, Value)> {
        let value = |app: &mut App, choice: &Choice| match choice {
            Choice::Flag(at) => (*at(app)).into(),
            Choice::Count(at, _) => (*at(app)).into(),
            Choice::Other(is, _) => is(app),
        };
        CHOICES.iter().map(|(key, choice)| (*key, value(self, choice))).collect()
    }

    /// The choices of the last session (the defaults where none).
    pub(crate) fn load_display(&mut self) {
        for (key, choice) in &CHOICES {
            let Some(kept) = self.store.value(key).cloned() else { continue };
            match choice {
                Choice::Flag(at) => {
                    if let Some(on) = kept.as_bool() {
                        *at(self) = on;
                    }
                }
                Choice::Count(at, (least, most)) => {
                    if let Some(count) = kept.as_i64() {
                        *at(self) = count.clamp(*least as i64, *most as i64) as usize;
                    }
                }
                Choice::Other(_, take) => take(self, &kept),
            }
        }
        self.saved_display = self.display();
    }

    /// Writes the choices that changed, in one write of the settings file.
    pub(super) fn save_display(&mut self) {
        let now = self.display();
        if now == self.saved_display {
            return;
        }
        let was = std::mem::replace(&mut self.saved_display, now.clone());
        self.store.set_many(|store| {
            for ((key, value), _) in now.into_iter().zip(was).filter(|(now, was)| now != was) {
                store.set_value(key, value);
            }
        });
    }
}
