//! Merges a pull request on GitHub, but only after the owner approved exactly
//! that version on a phone.
//!
//! This is a program of its own, so Commander itself needs no network. It uses
//! Commander's protocol, receipts and signature check. It can read a pull
//! request and merge it, and has no code for anything else on GitHub.

pub mod desk;
pub mod github;
pub mod look;
pub mod policy;
pub mod server;
pub mod web;
