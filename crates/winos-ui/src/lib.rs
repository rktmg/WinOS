//! WinOS interface. Rendering and logic run in Rust on every platform; the host supplies
//! a pixel surface, input events and a few platform services.
pub mod app;
#[cfg(test)]
mod audit;
pub mod canvas;
mod desktop;
mod icon_data;
pub mod play;
mod screens;
pub mod text;
pub mod ui;
pub mod wallpaper;

pub use app::{brand_image, App, HostCmd, HostEvent, Page, Pick};
