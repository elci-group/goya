//! Paella: compiles admitted Goya scenes to Pollo packages for authorised
//! PS4 homebrew environments, with a report for every outcome (PAELLA-001).
//!
//! A successful build publishes exactly one verified `.pkg` with its report;
//! every failure exits nonzero with a report naming the first causal
//! obstruction. Nothing here signs packages for retail consoles or claims
//! console compatibility: hardware qualification is a separate step.

pub mod bundle;
pub mod exec;
pub mod formats;
pub mod frontend;
pub mod gamepad;
pub mod lower;
pub mod manifest;
pub mod native;
pub mod pipeline;
pub mod report;
pub mod toolchain;
pub mod util;

/// The Pollo runtime version this Paella embeds.
pub const POLLO_VERSION: &str = "0.1.0";
