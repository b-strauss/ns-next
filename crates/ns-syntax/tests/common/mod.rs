//! Shared helpers for `ns-syntax`'s integration tests.
//!
//! Each test binary that needs these declares `mod common;`, so this file is
//! compiled once per binary rather than linked once -- which is why the
//! allow below is here: a binary that uses only some of the helpers would
//! otherwise warn about the rest.

#![allow(
    dead_code,
    reason = "a test binary that uses only some of the helpers would otherwise warn about the rest"
)]

pub mod domain;
pub mod promises;
pub mod reference_repair;
pub mod regions;
