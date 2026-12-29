//! Toki's core: everything without a window. The app crate draws it;
//! the CLI (`toki-core`) runs each part from a terminal.

pub mod agenda;
pub mod almanac;
pub mod by_day;
pub mod cities;
pub mod config;
pub mod day;
pub mod edit;
pub mod faces;
pub mod ics;
mod packs;
pub mod paths;
pub mod process;
pub mod repeat;
pub mod update;
pub mod weather;
pub mod you;
