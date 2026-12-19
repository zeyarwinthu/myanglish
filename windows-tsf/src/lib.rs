#![cfg(windows)]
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

mod candidates;
#[allow(unsafe_code)]
mod com;
mod config;
mod guard;
mod ids;
mod keys;
mod log;
mod paths;
