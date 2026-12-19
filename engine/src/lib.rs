#![deny(unsafe_code)]
#![cfg_attr(
    not(test),
    deny(
        clippy::unwrap_used,
        clippy::expect_used,
        clippy::panic,
        clippy::indexing_slicing
    )
)]

pub mod binary;
pub mod convert;
mod crc32;
pub mod dict;
mod engine;
mod error;
pub mod learning;
pub mod myanmar;
pub mod pairs;
pub mod rules;
pub mod spec;
pub mod syllables;

pub use engine::{Commit, Engine, EngineConfig, KeyResult, Settings, State};
pub use error::EngineError;
