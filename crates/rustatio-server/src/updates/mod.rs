//! Updates of the server itself.
//!
//! The server looks for a newer release at startup, then every 12 hours (never with the "off"
//! mode). The standalone binary of the releases can replace itself: with the user's consent
//! each time ("ask"), or as soon as a release is found ("auto"). A server in Docker, or built
//! by hand, only tells that a release is out.

mod binary;
mod release;
mod service;

pub use service::{InstallRefused, UpdateMode, UpdateService, UpdateStatus};

#[cfg(test)]
mod tests;
