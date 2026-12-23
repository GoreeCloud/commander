//! GoreeCloud Commander device core: scoped, read-only and denied by default.
//!
//! There is no network listener here. Files change only where the owner allows
//! it, each change can be undone, and by default the owner approves it first.
//! Programs run only if the owner approved them, and only inside a sandbox.
//! Everything a client can reach is named in a policy file that the device
//! owner controls, and that file is read again for every single call.

pub mod access;
pub mod changes;
pub mod clock;
pub mod commands;
pub mod fault;
pub mod inherited;
pub mod mcp;
pub mod policy;
pub mod receipts;
pub mod tools;
pub mod work;
