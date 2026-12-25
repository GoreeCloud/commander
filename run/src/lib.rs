//! Runs one exact command, but only after the owner approved it on a phone.
//!
//! This is a program of its own, so Commander itself never runs anything
//! outside its sandbox. It uses Commander's protocol, receipts and signature
//! check. An approved command runs as the owner's account, without a shell and
//! without administrator rights, in a unit of its own that systemd limits.

pub mod carry;
pub mod desk;
pub mod policy;
pub mod server;
