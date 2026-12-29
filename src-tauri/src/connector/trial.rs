//! What a theme tried and a layout tried have in common (`themes`, `layout`). The window wears one
//! thing at a time, on a page of made-up books, and writes it nowhere (`src/trials.ts`). No tool
//! keeps one: `theme_keep` and `layout_keep` ask, and the user's press in the window keeps
//! (docs/CONNECTOR.md, decision 5).
//!
//! A trial is the assistant's that made it. Another may try something in its place, but neither
//! asks to keep it nor drops it; and it does not outlast its own: the window drops it when that
//! assistant goes, or when its area is turned off.

use super::caller::{Caller, RESTS};
use super::tools::{Effect, Tool};
use super::{Answer, Area, Shared, Told, lock};
use crate::error::{AppError, AppResult};
use serde_json::{Value, json};
use std::sync::Arc;
use std::time::{Duration, Instant};
use tokio::sync::OwnedMutexGuard;

/// What changes the window's look: nothing is lost by it, nor asked of the network.
pub const WEARS: Effect = Effect { read_only: false, idempotent: true, open_world: false };

/// How long the picture of a trial does for the same one tried again: an assistant that asks a
/// thousand times has the window pictured once a minute.
const SAME_PICTURE: Duration = Duration::from_secs(60);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Trial {
    Theme,
    Layout,
}

/// What the window wears for an assistant, and the number of its connection.
pub type Owned = Option<(Trial, u64)>;

/// The turn to try something: held for as long as it takes, it is given to the next once the window
/// has rested.
pub struct Turn(OwnedMutexGuard<Option<Instant>>);

impl Drop for Turn {
    fn drop(&mut self) {
        *self.0 = Some(Instant::now() + RESTS);
    }
}

impl Trial {
    fn area(self) -> Area {
        match self {
            Trial::Theme => Area::Themes,
            Trial::Layout => Area::Layout,
        }
    }

    /// What this tool tries, when it tries something.
    pub fn of(tool: &Tool) -> Option<Trial> {
        match tool.name {
            "theme_try" => Some(Trial::Theme),
            "layout_try" => Some(Trial::Layout),
            _ => None,
        }
    }

    /// What the window is asked to end the trial (`windowTools.ts`).
    fn drop_kind(self) -> &'static str {
        match self {
            Trial::Theme => "themeDrop",
            Trial::Layout => "layoutDrop",
        }
    }
}

impl Caller {
    /// The window wears what this call tried: with its picture, or why there is none. `of`: what the
    /// picture is of, the last one doing again for the same.
    pub(super) fn tried(&self, trial: Trial, mut value: Value, of: Value) -> AppResult<Value> {
        *lock(&self.trying) = Some((trial, self.connection));
        // (the assistant went while it was being shown, or the user turned this off: nobody else
        // would give the window back)
        if self.gone() || self.allowed(trial.area()).is_err() {
            self.end_those(|_, owner| owner == self.connection);
            return Err(AppError::new("connectorNoTrial", "the assistant had disconnected"));
        }
        self.awaited()?;
        match self.picture_of(of) {
            Ok(picture) => value["picture"] = picture,
            Err(why) => value["noPicture"] = why.into(),
        }
        Ok(value)
    }

    /// Refused when what the window wears is another assistant's. (When it wears nothing of this
    /// kind, the window says how the last one ended.)
    pub(super) fn its_own(&self, trial: Trial) -> AppResult<()> {
        match *lock(&self.trying) {
            Some((worn, owner)) if worn == trial && owner != self.connection => Err(AppError::new("connectorNoTrial", "another assistant's trial is under way")),
            _ => Ok(()),
        }
    }

    /// The assistant gives the window back.
    pub(super) fn dropped(&self, trial: Trial) -> AppResult<Answer> {
        self.its_own(trial)?;
        let value = self.ask_window(trial.drop_kind(), json!({}))?;
        lock(&self.trying).take_if(|owned| *owned == (trial, self.connection));
        Ok(Answer { value, summary: String::new(), books: None })
    }
}

impl Shared {
    /// Waits for the turn to try something, and for the window to have rested since the last.
    pub(super) async fn turn_to_try(self: Arc<Shared>) -> Turn {
        let turn = self.turn_to_try.clone().lock_owned().await;
        let rested = *turn;
        if let Some(rested) = rested {
            // (nothing is held if this is given up on the way: the next waits what is left)
            tokio::time::sleep_until(rested.into()).await;
        }
        Turn(turn)
    }

    /// The picture of the trial there is: the last one, when it is of this very thing and of a
    /// moment ago. One is taken at a time, whoever asks.
    fn picture_of(&self, of: Value) -> Result<Value, String> {
        let mut last = lock(&self.pictured);
        if let Some((was, picture, taken)) = &*last
            && *was == of
            && taken.elapsed() < SAME_PICTURE
        {
            return Ok(picture.clone());
        }
        let picture = self.picture()?;
        *last = Some((of, picture.clone(), Instant::now()));
        Ok(picture)
    }

    /// An assistant is gone: what it was trying ends.
    pub(super) fn trials_left(&self, connection: u64) {
        self.end_those(|_, owner| owner == connection);
    }

    /// The settings changed: what is tried in an area that is now off ends.
    pub(super) fn trials_allowed(&self) {
        self.end_those(|trial, _| self.allowed(trial.area()).is_err());
    }

    /// The window is given back. Not waited for: it may be closing too.
    fn end_those(&self, over: impl Fn(Trial, u64) -> bool) {
        let ended = lock(&self.trying).take_if(|(trial, owner)| over(*trial, *owner));
        if let Some((trial, _)) = ended {
            (self.tell)(Told::Ask { id: self.next_number(), kind: trial.drop_kind().into(), payload: json!({ "left": true }) });
        }
    }
}
