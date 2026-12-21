//! The commands of the File and Edit menus (their submenus aside) and the
//! Fit menu's Fit spline, each written once: the text of its item, its
//! key, why it is not available, and what it does. A menu draws its items
//! from them ([`App::command_menu`]); a key does what its item does
//! ([`Command::run`]), and where the item is not available it changes
//! nothing and says the item's reason on the status line, as every other
//! way to the command does ([`App::refused`]). Undo and Redo first settle
//! what is pending in the mix, as reaching their item would, then decide
//! ([`App::undo_or_redo`]).

use std::borrow::Cow;

use eframe::egui::{self, Ui};

use crate::app::{busy, no_files, no_project, App, MenuLayout};
use crate::i18n::s;
use crate::mixing::Mode;
use crate::theme::Palette;

/// A command of the File or the Edit menu, or Fit spline.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Command {
    /// Any file the app opens, an airfoil or a project.
    Open,
    OpenFolder,
    /// Ctrl+Shift+O, a project only: a key without an item.
    OpenProject,
    NewNaca,
    NewProject,
    SaveProject,
    SaveProjectAs,
    SaveAirfoil,
    SaveSpline,
    /// The splines of the selected runs, in Mixing of the selected mixes.
    SaveSplines,
    ExportCad,
    /// The runs as Parquet, which the browser has no writer for.
    #[cfg(not(target_arch = "wasm32"))]
    ExportRuns,
    Exit,
    Undo,
    Redo,
    RestoreDeleted,
    /// The selected runs, in Mixing the selected mixes.
    Copy,
    /// The selected runs, in Mixing the selected mixes.
    Delete,
    Paste,
    RemoveAirfoil,
    Preferences,
    FitSpline,
}

/// What a menu shows, in order.
pub(crate) enum Entry {
    Command(Command),
    /// The text of a submenu's entry, why it is not available, and what
    /// it holds.
    Submenu(&'static str, Option<&'static str>, fn(&mut App, &mut Ui)),
    Rule,
}

/// `why` unless `ok`, as a reason.
fn unless(ok: bool, why: &str) -> Option<String> {
    (!ok).then(|| why.to_string())
}

impl Command {
    /// Every command, for the tests that check the menus' keys.
    #[cfg(test)]
    pub(crate) const ALL: &'static [Command] = &[
        Command::Open,
        Command::OpenFolder,
        Command::OpenProject,
        Command::NewNaca,
        Command::NewProject,
        Command::SaveProject,
        Command::SaveProjectAs,
        Command::SaveAirfoil,
        Command::SaveSpline,
        Command::SaveSplines,
        Command::ExportCad,
        #[cfg(not(target_arch = "wasm32"))]
        Command::ExportRuns,
        Command::Exit,
        Command::Undo,
        Command::Redo,
        Command::RestoreDeleted,
        Command::Copy,
        Command::Delete,
        Command::Paste,
        Command::RemoveAirfoil,
        Command::Preferences,
        Command::FitSpline,
    ];

    /// The text of its item, its access key marked ("&Open..."). Undo and
    /// Redo name their step, Restore deleted runs what it brings back; in
    /// Mixing, Copy and Delete name the mixes. Ctrl+Shift+O, which has no
    /// item, by the words the Keyboard shortcuts window says it in.
    pub(crate) fn text(self, app: &App) -> Cow<'static, str> {
        let mixing = app.mode == Mode::Mixing;
        Cow::Borrowed(match self {
            Command::Open => s("menu-open"),
            Command::OpenFolder => s("menu-open-folder"),
            Command::OpenProject => s("keys-open-project"),
            Command::NewNaca => s("menu-new-naca"),
            Command::NewProject => s("menu-new-project"),
            Command::SaveProject => s("menu-save-project"),
            Command::SaveProjectAs => s("menu-save-project-as"),
            Command::SaveAirfoil => s("menu-save-airfoil"),
            Command::SaveSpline => s("menu-save-spline"),
            Command::SaveSplines => s("menu-save-splines"),
            Command::ExportCad => s("menu-export-cad"),
            #[cfg(not(target_arch = "wasm32"))]
            Command::ExportRuns => s("menu-export-parquet"),
            Command::Exit => s("menu-exit"),
            Command::Undo => return Cow::Owned(if mixing { app.mix_undo_text() } else { app.undo_text() }),
            Command::Redo => return Cow::Owned(if mixing { app.mix_redo_text() } else { app.redo_text() }),
            Command::RestoreDeleted => return Cow::Owned(app.restore_text()),
            Command::Copy => s(if mixing { "mixing-menu-copy-selected" } else { "menu-copy-runs" }),
            Command::Delete => s(if mixing { "mixing-menu-delete-selected" } else { "menu-delete-runs" }),
            Command::Paste => s("menu-paste-airfoil"),
            Command::RemoveAirfoil => s("menu-remove-airfoil"),
            Command::Preferences => s("menu-preferences"),
            Command::FitSpline => s("menu-fit-spline"),
        })
    }

    /// Its key as the menus show it (in English; the menu says it in the
    /// active language's key names), "" for none. Ctrl+Enter is a key of
    /// Fitting: Mixing does not take it. The browser's menus leave out the
    /// keys the browser keeps (a new window).
    pub(crate) fn key(self, mode: Mode) -> &'static str {
        match self {
            Command::Open => "Ctrl+O",
            Command::OpenProject => "Ctrl+Shift+O",
            Command::NewNaca => super::browsers_own("Ctrl+N"),
            Command::NewProject => super::browsers_own("Ctrl+Shift+N"),
            Command::SaveProject => "Ctrl+S",
            Command::SaveProjectAs => "Ctrl+Shift+S",
            Command::ExportCad => "Ctrl+E",
            Command::Exit => crate::keys::EXIT,
            Command::Undo => "Ctrl+Z",
            Command::Redo => "Ctrl+Y",
            Command::Copy => "Ctrl+C",
            Command::Delete => "Delete",
            Command::Paste => "Ctrl+V",
            Command::Preferences => "Ctrl+,",
            Command::FitSpline if mode == Mode::Fitting => "Ctrl+Enter",
            _ => "",
        }
    }

    /// Why it is not available now, as its item's tooltip and its key on
    /// the status line say it; None where it is. While a fit runs nothing
    /// that changes the fit settings, the fit on screen or, in Fitting,
    /// the project is available, nor are the exports of the fit or the mix
    /// ([`busy`]); in Mixing, Undo, Redo and Delete wait only where an
    /// airfoil they change is being fitted. What writes what the project
    /// holds stays available: the saves of the project and of the selected
    /// runs' splines, and Export runs as Parquet.
    pub(crate) fn why_not(self, app: &mut App) -> Option<String> {
        let busy = app.fitting().then(|| busy().to_string());
        let mixing = app.mode == Mode::Mixing;
        match self {
            Command::Open | Command::OpenProject | Command::NewNaca | Command::Paste => busy,
            Command::OpenFolder => busy.or(unless(super::keeps_files(), no_files())),
            Command::NewProject => busy.or(unless(app.projects.file.is_some(), s("menu-project-empty"))),
            Command::SaveProject | Command::SaveProjectAs => unless(app.projects.file.is_some(), no_project()),
            // In Mixing the exports write the mix: not available where Add
            // to project is not, for the same reason.
            Command::SaveAirfoil | Command::SaveSpline | Command::ExportCad if mixing => app.mix_why_not(),
            Command::SaveAirfoil | Command::SaveSpline | Command::ExportCad => busy.or(unless(app.fit().is_some(), s("window-no-fit"))),
            Command::SaveSplines => {
                let select_first = s(if mixing { "mixing-select-mixes-first" } else { "window-select-runs-first" });
                unless(super::keeps_files(), no_files()).or(unless(!app.selected_on_screen().is_empty(), select_first))
            }
            #[cfg(not(target_arch = "wasm32"))]
            Command::ExportRuns => unless(!app.projects.runs().is_empty(), s("window-no-runs-yet")).or(app.exporting.is_some().then(|| crate::actions::exporting().to_string())),
            Command::Exit => super::WEB.then(|| s("window-browser-closes-page").to_string()),
            Command::Undo => app.step_waits(true).or(unless(if mixing { app.mix_can_undo() } else { app.history.can_undo() }, s("window-nothing-to-undo"))),
            Command::Redo => app.step_waits(false).or(unless(if mixing { app.mix_can_redo() } else { app.history.can_redo() }, s("window-nothing-to-redo"))),
            Command::RestoreDeleted => busy.or(unless(!app.projects.deleted.is_empty(), s("window-no-deleted-runs"))),
            Command::Copy if mixing => unless(!app.picked_mixes().is_empty(), s("mixing-select-mixes-first")),
            Command::Copy => unless(!app.projects.selected.is_empty(), s("window-select-runs-first")),
            Command::Delete if mixing => {
                let mixes = app.picked_mixes();
                app.delete_mixes_why_not(&mixes)
            }
            Command::Delete => app.delete_runs_why_not().map(str::to_string),
            // The airfoil Fitting shows, which Mixing does not.
            Command::RemoveAirfoil if mixing => Some(s("menu-fitting-only").to_string()),
            Command::RemoveAirfoil => busy.or(unless(app.projects.current.is_some(), s("window-no-airfoil-on-screen"))),
            Command::Preferences => None,
            Command::FitSpline => busy.or(unless(app.airfoil.is_some(), s("window-open-airfoil-to-fit"))),
        }
    }

    /// Does what its item does, where it is available; else changes
    /// nothing and says why on the status line ([`App::refused`]). Undo
    /// and Redo go by [`App::undo_or_redo`], which settles what is pending
    /// in the mix first.
    pub(crate) fn run(self, app: &mut App, ctx: &egui::Context) {
        let step = matches!(self, Command::Undo | Command::Redo);
        if !step && app.refused(self) {
            return;
        }
        let mixing = app.mode == Mode::Mixing;
        match self {
            Command::Open => app.on_open(),
            Command::OpenFolder => app.on_open_folder(),
            Command::OpenProject => app.on_open_project(),
            Command::NewNaca => app.on_new_naca(),
            Command::NewProject => app.on_new_project(),
            Command::SaveProject => app.on_save_project(),
            Command::SaveProjectAs => app.on_save_project_as(),
            Command::SaveAirfoil => app.on_save_airfoil(),
            Command::SaveSpline => app.on_save_spline(),
            Command::SaveSplines => app.on_save_selected_splines(),
            Command::ExportCad => app.on_export_cad(),
            #[cfg(not(target_arch = "wasm32"))]
            Command::ExportRuns => app.on_export_runs(),
            Command::Exit => ctx.send_viewport_cmd(egui::ViewportCommand::Close),
            Command::Undo | Command::Redo => app.undo_or_redo(self == Command::Undo, ctx),
            Command::RestoreDeleted => app.restore_deleted_runs(),
            Command::Copy if mixing => {
                let mixes = app.picked_mixes().into_iter().collect();
                app.copy_mixes(ctx, &mixes);
            }
            Command::Copy => {
                let table = app.table();
                app.copy_selected_runs(ctx, &table);
            }
            Command::Delete if mixing => {
                let mixes = app.picked_mixes();
                app.delete_mix_rows(&mixes);
            }
            Command::Delete => app.confirm_delete_runs(),
            Command::Paste => app.on_paste(),
            Command::RemoveAirfoil => app.confirm_remove_airfoil(),
            Command::Preferences => app.open_preferences(),
            Command::FitSpline => app.fit_requested = true,
        }
    }
}

impl App {
    /// Why Undo (`undo`) or Redo waits for the fit that runs: in Fitting
    /// any fit, as the settings are locked while it runs; in Mixing one of
    /// an airfoil its step changes in the project.
    fn step_waits(&self, undo: bool) -> Option<String> {
        match (self.mode, undo) {
            (Mode::Mixing, true) => self.mix_undo_busy().map(str::to_string),
            (Mode::Mixing, false) => self.mix_redo_busy().map(str::to_string),
            (Mode::Fitting, _) => self.fitting().then(|| busy().to_string()),
        }
    }

    /// Undo (`undo`) or Redo, by its item or its key: the settings' history
    /// in Fitting, the mix's in Mixing. What is pending in the mix is
    /// settled first, as reaching the item would settle it, so that the
    /// command decides on the history as it stands: a handle of the chart
    /// held lets go and a name typed is taken, each a step where it changed
    /// the mix ([`App::settle_mix`]). A number typed into the field that has
    /// the keys and not taken is something Undo takes back, also where the
    /// history holds no step; where Undo or Redo takes a step, the number
    /// gives way to the values the step brings back. Where the command
    /// waits for the fit, or has nothing to take back or again, it changes
    /// nothing more and says why on the status line.
    fn undo_or_redo(&mut self, undo: bool, ctx: &egui::Context) {
        let mixing = self.mode == Mode::Mixing;
        if mixing {
            self.settle_mix();
        }
        let command = if undo { Command::Undo } else { Command::Redo };
        let typed = undo && crate::widgets::number_typed(ctx);
        let why = if typed { self.step_waits(undo) } else { command.why_not(self) };
        if let Some(why) = why {
            return self.set_status(why);
        }
        crate::widgets::forget_edits(ctx);
        match (undo, mixing) {
            (true, true) => self.mix_undo(),
            (true, false) => self.undo(),
            (false, true) => self.mix_redo(),
            (false, false) => self.redo(),
        }
    }

    /// Whether `command` is not available: then the status line says why
    /// and the caller does nothing.
    pub(crate) fn refused(&mut self, command: Command) -> bool {
        match command.why_not(self) {
            Some(why) => {
                self.set_status(why);
                true
            }
            None => false,
        }
    }

    /// Whether a fit runs: then the status line says `why` and the caller
    /// does nothing, as the running fit holds what it would change (a file
    /// dropped, read or opened, another airfoil shown, the default settings
    /// restored).
    pub(crate) fn refused_while_fitting(&mut self, why: &str) -> bool {
        let fitting = self.fitting();
        if fitting {
            self.set_status(why);
        }
        fitting
    }

    /// A menu of `entries`: each command's item drawn from it, not
    /// available with its reason in its tooltip, and done when chosen.
    pub(crate) fn command_menu(&mut self, ui: &mut Ui, p: &Palette, entries: &[Entry]) {
        let texts: Vec<(Cow<'static, str>, &'static str)> = entries
            .iter()
            .filter_map(|entry| match entry {
                Entry::Command(c) => Some((c.text(self), c.key(self.mode))),
                Entry::Submenu(text, ..) => Some((Cow::Borrowed(*text), "")),
                Entry::Rule => None,
            })
            .collect();
        let listed: Vec<(&str, &str)> = texts.iter().map(|(text, key)| (text.as_ref(), *key)).collect();
        let m = MenuLayout::of(ui, &listed);
        let m = if entries.iter().any(|e| matches!(e, Entry::Submenu(..))) { m.with_submenus() } else { m };
        let mut k = 0;
        for entry in entries {
            match entry {
                Entry::Rule => super::menu_separator(ui),
                Entry::Submenu(text, why, contents) => {
                    self.submenu(ui, p, &m, text, *why, *contents);
                    k += 1;
                }
                Entry::Command(c) => {
                    let why = c.why_not(self);
                    if m.item_why(ui, p, listed[k], why.as_deref()) {
                        c.run(self, ui.ctx());
                    }
                    k += 1;
                }
            }
        }
    }
}
