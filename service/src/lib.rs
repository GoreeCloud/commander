//! GoreeCloud Commander device core: scoped, read-only and denied by default.
//!
//! There is no network listener and no way to change the owner's files here.
//! Programs run only if the owner approved them, and only inside a sandbox.
//! Everything a client can reach is named in a policy file that the device
//! owner controls, and that file is read again for every single call.

pub mod access;
pub mod clock;
pub mod commands;
pub mod fault;
pub mod inherited;
pub mod mcp;
pub mod policy;
pub mod receipts;
pub mod tools;
