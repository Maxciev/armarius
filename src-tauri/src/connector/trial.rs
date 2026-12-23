//! What a theme tried and a layout tried have in common (`themes`, `layout`). The window wears one
//! thing at a time, on a page of made-up books, and writes it nowhere (`src/trials.ts`). No tool
//! keeps one: `theme_keep` and `layout_keep` ask, and the user's press in the window keeps
//! (docs/CONNECTOR.md, decision 5).
//!
//! A trial does not outlast the assistant that made it: `Shared` knows whose each is, and has the
//! window drop it when that assistant goes, or when its area is turned off.

use super::tools::{Effect, Tool};
use super::{Answer, Area, Shared, Told, lock};
use crate::error::{AppError, AppResult};
use serde_json::{Value, json};
use std::time::{Duration, Instant};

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

/// Whose trial each is: the number of the connection that tried last, a theme's, then a layout's.
pub type Owners = [Option<u64>; 2];

impl Trial {
    const ALL: [Trial; 2] = [Trial::Theme, Trial::Layout];

    fn area(self) -> Area {
        match self {
            Trial::Theme => Area::Themes,
            Trial::Layout => Area::Layout,
        }
    }

    /// The tool that tries, and what the window is asked to end the trial (`windowTools.ts`).
    fn words(self) -> (&'static str, &'static str) {
        match self {
            Trial::Theme => ("theme_try", "themeDrop"),
            Trial::Layout => ("layout_try", "layoutDrop"),
        }
    }
}

impl Shared {
    /// This connection calls this tool: what it tries from now on is its own.
    pub(super) fn called_by(&self, connection: u64, tool: &Tool) {
        if let Some(trial) = Trial::ALL.into_iter().find(|trial| trial.words().0 == tool.name)
            && self.allowed(trial.area()).is_ok()
        {
            lock(&self.trying)[trial as usize] = Some(connection);
        }
    }

    /// What was tried, with its picture or why there is none. `of`: what the picture is of, the
    /// last one doing again for the same.
    pub(super) fn tried(&self, trial: Trial, mut value: Value, of: Value) -> AppResult<Value> {
        match self.picture_of(of) {
            Ok(picture) => value["picture"] = picture,
            Err(why) => value["noPicture"] = why.into(),
        }
        // (the assistant went while its trial was being shown: nobody would drop it)
        if lock(&self.trying)[trial as usize].is_none() {
            self.end(trial);
            return Err(AppError::new("connectorNoTrial", "the assistant was gone"));
        }
        Ok(value)
    }

    /// The assistant gives the window back.
    pub(super) fn dropped(&self, trial: Trial) -> AppResult<Answer> {
        let value = self.ask_window(trial.words().1, json!({}))?;
        lock(&self.trying)[trial as usize].take();
        Ok(Answer { value, summary: String::new(), books: None })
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

    fn end_those(&self, over: impl Fn(Trial, u64) -> bool) {
        for trial in Trial::ALL {
            let ended = lock(&self.trying)[trial as usize].take_if(|owner| over(trial, *owner));
            if ended.is_some() {
                self.end(trial);
            }
        }
    }

    /// The window is given back. Not waited for: it may be closing too.
    fn end(&self, trial: Trial) {
        (self.tell)(Told::Ask { id: self.next_number(), kind: trial.words().1.into(), payload: json!({ "left": true }) });
    }
}
