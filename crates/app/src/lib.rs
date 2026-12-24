//! PS2Online: the private online servers of the PS2's Medius games in a window, drawn with GPUI (Zed's UI framework).
//! The servers run in a process of their own (`ps2-online`), which this starts, follows and stops.
//!
//! `base` has no workbench knowledge, `platform` holds the registries, `workbench` renders what is registered, and
//! every feature lives in `contrib`.
//!
//! It is a program of its own (`main.rs`), and a library: Code Designer Studio has the servers' page in its own window.
//! It gives a [`platform::host::Host`] to `contrib::online::activate_in`, then takes over what that registered.

pub mod base;
pub mod contrib;
pub mod platform;
pub mod theme;
pub mod workbench;
