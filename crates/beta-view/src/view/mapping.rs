/// A tile lookup is keyed by the optional block ID immediately above the state.
/// `None` means that the original method is context-independent; `Some(id)` is an
/// exact world-aware mapping case from the native corpus.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub struct BlockStateKey {
    pub id: u8,
    pub metadata: u8,
    pub above_id: Option<u8>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BlockMapping {
    pub key: BlockStateKey,
    pub render_type: u8,
    pub opaque: bool,
    pub full_cube: bool,
    pub alpha_opaque_faces: [bool; 6],
    pub tiles: [u16; 6],
    /// The native adapter's supported flag includes render type, bounds, and texture.
    pub supported: bool,
}

impl BlockMapping {
    #[must_use]
    pub fn is_renderable_cube(&self) -> bool {
        self.supported
            && self.render_type == 0
            && self.opaque
            && self.full_cube
            && self.alpha_opaque_faces.into_iter().all(|opaque| opaque)
            && self.tiles.into_iter().all(|tile| tile < 256)
    }
}
