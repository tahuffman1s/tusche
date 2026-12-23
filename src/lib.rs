//! Tusche: a low-level graphics API for e-ink.
//!
//! An e-ink panel is slow to turn a dot (about an eighth of a second), quick only in black
//! and white, and takes a limited number of updates at once. Tusche is the layer between a
//! program that draws moving pictures and such a panel. It treats **every dot that turns as
//! a cost** and is made of parts that can be used alone:
//!
//! - [`pattern`]: greys as black and white dots, by a pattern fixed to the screen, so that
//!   what stands still in the picture is the same dots every time.
//! - [`paint`]: a picture of greys scaled onto the panel's dots through a pattern.
//! - [`surface`]: the same, kept between pictures: which tiles changed, and whether a dot
//!   really turned (a grey that hardly moved keeps its dots).
//! - [`tiles`]: the picture cut into tiles, and changed tiles as few rectangles.
//! - [`pace`]: which tiles go to the panel when, never more than it takes.
//! - [`panel`]: what a panel is to Tusche: a small trait and a description of its limits.
//!
//! Nothing here knows a device: buffers are plain bytes (0 black .. 255 white), time is
//! passed in, and the panel is a trait. The crate has no dependencies.

// Plain remainders and indexed loops read as the arithmetic they are.
#![allow(
    unknown_lints,
    clippy::manual_is_multiple_of,
    clippy::needless_range_loop
)]

pub mod pace;
pub mod paint;
pub mod panel;
pub mod pattern;
pub mod surface;
pub mod tiles;

pub use pace::{Leave, Out, Pace, Sender};
pub use paint::{paint, Target, View};
pub use panel::{Frame, Full, Mode, Panel, Profile, Rect, Update};
pub use pattern::Pattern;
pub use surface::Surface;
pub use tiles::{Cells, Grid, Join};
