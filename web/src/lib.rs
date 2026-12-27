//! Changes one DNS record at Porkbun, or makes an older version of a website
//! live at Cloudflare Pages, but only after the owner approved exactly that on
//! a phone.
//!
//! It uses Commander's protocol, receipts and signature check, and the merge
//! program's way to reach the internet. It has no code to buy, move, unlock or
//! delete a domain, and none to publish or delete a website.

pub mod desk;
pub mod dns;
pub mod policy;
pub mod server;
pub mod site;
