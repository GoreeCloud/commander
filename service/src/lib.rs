//! GoreeCloud Commander device core: scoped, read-only and denied by default.
//!
//! There is no network listener, no command execution and no write path here.
//! Everything a client can reach is named in a policy file that the device
//! owner controls, and that file is read again for every single call.

pub mod access;
pub mod clock;
pub mod fault;
pub mod mcp;
pub mod policy;
pub mod receipts;
pub mod tools;
