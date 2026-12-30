//! The window's commands kept out of `lib.rs`, by what they are about: a file for each field
//! (docs/AFTER-1.0.md, "Where sessions meet").

#[cfg(desktop)]
pub mod calibre_columns;
pub mod fields;
pub mod people;
pub mod reader;
pub mod reading_life;
#[cfg(desktop)]
pub mod served;
pub mod taking;
pub mod text;
