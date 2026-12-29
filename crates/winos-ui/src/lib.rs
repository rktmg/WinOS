//! WinOS interface. Rendering and logic run in Rust on every platform; the host supplies
//! a pixel surface, input events and a few platform services.
pub mod app;
#[cfg(test)]
mod audit;
#[cfg(test)]
mod bench_tests;
pub mod canvas;
#[cfg(test)]
mod desk_tests;
mod desktop;
mod icon_data;
mod personalize;
pub mod play;
mod screens;
pub mod text;
pub mod ui;
pub mod wallpaper;
mod windows;

pub use app::{brand_image, App, HostCmd, HostEvent, Page, Pick};
