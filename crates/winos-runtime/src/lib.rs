//! Runtime management: everything between the interface and the Windows processes.
pub mod audio;
pub mod diagnose;
pub mod environment;
pub mod gamepad;
pub mod install;
#[cfg(test)]
mod launch_bench;
pub mod lnk;
pub mod patches;
pub mod probe;
pub mod process;
pub mod reset;
pub mod service;
pub mod session;
pub mod vkbridge;
pub mod window_look;

pub use service::{Service, Snapshot};
pub use winos_core as core;
pub use winos_xserver as xserver;
