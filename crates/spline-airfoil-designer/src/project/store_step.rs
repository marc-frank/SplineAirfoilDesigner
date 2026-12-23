//! Storing a mix, over itself or as a new one, and deleting one, as a step
//! that can be taken back and taken again: undo in Mixing.

use std::sync::Arc;

use super::model::{AirfoilKey, ProjectAirfoil, ProjectFile, Run};
use crate::geometry::Outline;
use crate::{Error, Result};

/// What a project holds of a stored mix: its airfoil and its run; none
/// where it holds none.
#[derive(Debug, Clone, PartialEq)]
struct Held {
    airfoil: Option<Arc<ProjectAirfoil>>,
    run: Option<Arc<Run>>,
}

impl Held {
    fn of(project: &ProjectFile, key: AirfoilKey, number: u32) -> Held {
        Held {
            airfoil: project.airfoils.binary_search_by_key(&key, |a| a.key).ok().map(|i| project.airfoils[i].clone()),
            run: project.runs.binary_search_by_key(&number, |r| r.number).ok().map(|i| project.runs[i].clone()),
        }
    }

    fn outline(&self) -> Option<&Outline> {
        self.airfoil.as_ref().map(|a| &a.outline)
    }
}

/// Whether two runs of one number are the same mix stored: of the same
/// sources, weights and locks, with the same curve. What was measured of
/// them since and what they are aligned to make no difference.
fn same_run(a: &Run, b: &Run) -> bool {
    a.airfoil == b.airfoil
        && a.mix == b.mix
        && a.cut == b.cut
        && a.result.degree == b.result.degree
        && a.result.section_control_points == b.result.section_control_points
        && a.result.section_knots == b.result.section_knots
}

/// What a step does to the mix's run.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StoreKind {
    Added,
    Updated,
    Deleted,
}

/// A mix stored in a project, or deleted, as a step to take back and to take again:
/// what the project held of the mix's airfoil and run before, and what it
/// held after.
///
/// A step is taken (either way) only where the project holds exactly what
/// the step left there, and where nothing else would go with it or lose
/// what it was made of ([`Self::refusal`]). Then it changes that airfoil
/// and that run and nothing besides. The numbers given stay given: a run
/// taken out leaves its number to itself, which it has again when the step
/// is taken again.
#[derive(Debug, Clone)]
pub struct StoreStep {
    key: AirfoilKey,
    number: u32,
    before: Held,
    after: Held,
}

impl StoreStep {
    /// Adds a mix ([`ProjectFile::add_mix`]).
    pub fn add(project: &mut ProjectFile, outline: Outline, run: Run) -> Result<StoreStep> {
        // The airfoil of these points may be there already, without the mix.
        let held = project.held_airfoil(&outline).map(|key| Held::of(project, key, project.held_mix(&outline, &run).unwrap_or(0)));
        let (key, number) = project.add_mix(outline, run)?;
        let before = held.unwrap_or(Held { airfoil: None, run: None });
        Ok(StoreStep { key, number, before, after: Held::of(project, key, number) })
    }

    /// Updates mix run `number` in place ([`ProjectFile::replace_mix`]).
    pub fn update(project: &mut ProjectFile, number: u32, outline: Outline, run: Run) -> Result<StoreStep> {
        let key = project.run(number).map_or(AirfoilKey(0), |r| r.airfoil);
        let before = Held::of(project, key, number);
        project.replace_mix(number, outline, run)?;
        Ok(StoreStep { key, number, before, after: Held::of(project, key, number) })
    }

    /// Deletes mix run `number`, and its airfoil with it where the project
    /// has nothing else of it: one with fits of its own stays. A mix made
    /// of this one keeps its curve, its source gone.
    pub fn delete(project: &mut ProjectFile, number: u32) -> Result<StoreStep> {
        let Some(run) = project.run(number) else {
            return Err(Error::new(crate::i18n::tf("core-mix-update-gone", &[("run", number.into())])));
        };
        if !run.is_mix() || run.search.is_some() {
            return Err(Error::new(crate::i18n::tf("core-mix-update-not-mix", &[("run", number.into())])));
        }
        let key = run.airfoil;
        let before = Held::of(project, key, number);
        project.runs.retain(|r| r.number != number);
        if project.runs_of(key).next().is_none() && !project.searches.iter().any(|s| s.airfoil == key) {
            project.airfoils.retain(|a| a.key != key);
        }
        Ok(StoreStep { key, number, before, after: Held::of(project, key, number) })
    }

    /// What the step does.
    pub fn kind(&self) -> StoreKind {
        match (&self.before.run, &self.after.run) {
            (None, _) => StoreKind::Added,
            (Some(_), Some(_)) => StoreKind::Updated,
            (Some(_), None) => StoreKind::Deleted,
        }
    }

    /// The mix's airfoil and its run's number.
    pub fn place(&self) -> (AirfoilKey, u32) {
        (self.key, self.number)
    }

    /// What the mix was stored as, or was called where it was deleted.
    pub fn name(&self) -> &str {
        self.after.outline().or(self.before.outline()).map_or("", Outline::display_name)
    }

    /// What the mix updated was called before; none where it was added.
    pub fn name_before(&self) -> Option<&str> {
        self.before.run.as_ref().and(self.before.outline()).map(Outline::display_name)
    }

    /// Whether taking it changes the airfoil (it comes, goes, or has
    /// another outline), not its run alone.
    pub fn changes_airfoil(&self) -> bool {
        self.before.outline() != self.after.outline()
    }

    /// Whether taking it puts other points in the airfoil's place: the
    /// airfoil comes, goes, or has an outline of other points. What was
    /// fitted to the points stays theirs where it does not (a new name, a
    /// lock).
    pub fn replaces_points(&self) -> bool {
        let points = |held: &Held| held.outline().map(|o| o.coordinates.clone());
        points(&self.before) != points(&self.after)
    }

    /// What the project holds where the step is to be taken, and what it
    /// holds then.
    fn ways(&self, back: bool) -> (&Held, &Held) {
        if back {
            (&self.after, &self.before)
        } else {
            (&self.before, &self.after)
        }
    }

    /// Why the step cannot be taken back (`back`) or again, in the active
    /// language and worded to follow a colon; None where it can. It cannot where the project
    /// no longer holds the run or the airfoil as the step left them
    /// (deleted, updated since); where the airfoil, which would go or get
    /// other points, has other runs or searches; where the run, which
    /// would go, is a source of another mix (a mix deleted is deleted again
    /// all the same, as it was); or where another airfoil took
    /// the name the airfoil would have.
    pub fn refusal(&self, project: &ProjectFile, back: bool) -> Option<String> {
        let (from, to) = self.ways(back);
        let now = Held::of(project, self.key, self.number);
        let run = ("run", self.number.into());
        match (&from.run, &now.run) {
            (Some(_), None) => return Some(crate::i18n::tf("core-mix-update-gone", &[run])),
            (None, Some(_)) => return Some(crate::i18n::tf("core-mix-step-there", &[run])),
            (Some(a), Some(b)) if !same_run(a, b) => return Some(crate::i18n::tf("core-mix-step-changed", &[run])),
            _ => {}
        }
        let airfoil = |a: &Held| ("airfoil", a.outline().map_or("", Outline::display_name).to_string().into());
        if now.outline() != from.outline() {
            return Some(match (&from.airfoil, &now.airfoil) {
                (_, None) => crate::i18n::tf("core-mix-step-airfoil-gone", &[airfoil(from)]),
                (None, _) => crate::i18n::tf("core-mix-step-airfoil-there", &[airfoil(&now)]),
                _ => crate::i18n::tf("core-mix-step-airfoil-changed", &[airfoil(&now)]),
            });
        }
        if self.changes_airfoil() {
            let others = project.runs_of(self.key).any(|r| r.number != self.number) || project.searches.iter().any(|s| s.airfoil == self.key);
            if others && self.replaces_points() {
                return Some(crate::i18n::tf("core-mix-step-other-runs", &[airfoil(&now)]));
            }
            if let Some(to) = to.outline() {
                let name = to.display_name();
                if project.airfoils.iter().any(|a| a.key != self.key && a.outline.display_name() == name) {
                    return Some(crate::i18n::tf("core-mix-step-name", &[("airfoil", name.into())]));
                }
            }
        }
        if to.run.is_none() && self.kind() != StoreKind::Deleted {
            let names = |r: &&Arc<Run>| r.mix.iter().flatten().any(|s| s.run == Some(self.number));
            if let Some(mix) = project.runs.iter().find(names) {
                let name = project.airfoil(mix.airfoil).map_or("", |a| a.outline.display_name());
                return Some(crate::i18n::tf("core-mix-step-source", &[run, ("airfoil", name.into())]));
            }
        }
        None
    }

    /// Takes the step back (`back`) or again; an error, the project
    /// unchanged, where [`Self::refusal`] gives a reason. An alignment
    /// chosen since is no part of the step: an airfoil and run updated stay
    /// aligned as they are, and those taken out come back as they were
    /// then.
    pub fn take(&mut self, project: &mut ProjectFile, back: bool) -> Result<()> {
        if let Some(reason) = self.refusal(project, back) {
            return Err(Error::new(reason));
        }
        let now = Held::of(project, self.key, self.number);
        let mut to = self.ways(back).1.clone();
        if let (Some(now), Some(airfoil)) = (&now.airfoil, &mut to.airfoil) {
            *airfoil = if airfoil.outline == now.outline { now.clone() } else { Arc::new(ProjectAirfoil { align: now.align, ..ProjectAirfoil::clone(airfoil) }) };
        }
        put(&mut project.airfoils, self.key, to.airfoil.clone(), |a| a.key);
        if let (Some(now), Some(run)) = (&now.run, &mut to.run) {
            if now.aligned_to() != run.aligned_to() {
                let transform = project.transform_for(run, now.aligned_to());
                *run = Arc::new(Run { transform, ..Run::clone(run) });
            }
        }
        put(&mut project.runs, self.number, to.run.clone(), |r| r.number);
        // Kept as the project had it, to put back when the step is taken
        // the other way.
        if back {
            self.after = now;
        } else {
            self.before = now;
        }
        Ok(())
    }
}

/// Puts `item` in the place of `key` in a list ordered by it: in place of
/// the one there, or between its neighbours; none takes the one there out.
fn put<T, K: Ord>(list: &mut Vec<T>, key: K, item: Option<T>, of: impl Fn(&T) -> K) {
    match (list.binary_search_by_key(&key, &of), item) {
        (Ok(i), Some(item)) => list[i] = item,
        (Ok(i), None) => {
            list.remove(i);
        }
        (Err(i), Some(item)) => list.insert(i, item),
        (Err(_), None) => {}
    }
}
