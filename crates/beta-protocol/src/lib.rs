//! Network protocol for Minecraft Beta 1.7.3.
//!
//! NET-001-C01 establishes the crate skeleton; packet/registry/codec and the
//! client connection loop are implemented by the dependent NET-001 tasks.

pub mod codec;
pub mod connection;
pub mod packet;
pub mod registry;
pub mod server;
