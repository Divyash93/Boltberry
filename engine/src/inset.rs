//! More cameras. Each one draws the world into a picture of its own, and a berry kind can show that picture:
//! half of the screen for the second player, a small map, or a television in the world.

use crate::{Camera, KindId, TextureId, berries::Table};

/// What one more camera sees in this picture.
#[derive(Clone, Debug)]
pub struct Inset {
    /// From [`crate::Engine::add_inset`]. Kinds that show such a picture are not seen by these cameras.
    pub picture: TextureId,
    /// How many pixels it is wide and high.
    pub size: [u32; 2],
    pub camera: Camera,
    /// It does not see these kinds. What is `fixed` on the screen is never seen.
    pub hidden: Vec<KindId>,
}

/// Hides tables for one camera. Gives back which ones, because others can be hidden already.
pub(crate) fn hide(tables: &mut [Table], hides: impl Fn(usize, &Table) -> bool) -> Vec<usize> {
    let hidden: Vec<usize> = (0..tables.len()).filter(|i| tables[*i].kind.visible && hides(*i, &tables[*i])).collect();
    hidden.iter().for_each(|i| tables[*i].kind.visible = false);
    hidden
}

pub(crate) fn show(tables: &mut [Table], hidden: Vec<usize>) {
    hidden.into_iter().for_each(|i| tables[i].kind.visible = true);
}
