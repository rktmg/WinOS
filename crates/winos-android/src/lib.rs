//! Android entry points. Java forwards platform events; everything else happens in Rust.
//! The crate is empty on other systems, so the workspace builds everywhere.
#![cfg(target_os = "android")]
mod audio;
mod engine;
mod jni;
mod window;
