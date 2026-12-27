//! Panels for real devices.
//!
//! Each is behind a feature of its own, since it knows a device and may bring a
//! dependency in; the rest of the crate knows neither. `docs/backends.md` says what such a
//! panel has to get right.
//!
//! - [`eros`] (feature `eros`): the e-ink driver of eros, through its frame buffer.

#[cfg(feature = "eros")]
pub mod eros;
