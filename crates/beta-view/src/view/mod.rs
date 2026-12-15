//! Internal module tree for the scene, camera, mapping and vertex code.
//!
//! Every public item is re-exported here and again from the crate root, so the
//! public paths (`beta_view::Scene`, `beta_view::Camera`, ...) are unchanged.

mod camera;
mod error;
mod mapping;
mod scene;
mod vertex;

pub use camera::*;
pub use error::*;
pub use mapping::*;
pub use scene::*;
pub use vertex::*;

#[cfg(test)]
mod tests;
