//! What the server is sent of the player's model. Horizon (as vanilla) refuses a payload to
//! the server over 32,767 bytes, and a detailed model's data is often bigger, mostly its
//! texture. So the copy that is sent may differ from the file:
//! - A model with a cape part but no cape texture gets a see-through cape texture: Java CPM
//!   would otherwise put CPM's "CAPE" placeholder on a player who has no cape.
//! - Its textures are written again, packed smaller (an indexed PNG when an image has 256
//!   colours or fewer), at full size.
//! - Only if that is still too big are its textures halved (again, until it fits): other
//!   players see it a little softer, the wearer still draws the full one.

use cpm_core::format::{self, NewTexture, SHEET_CAPE};
use cpm_core::png;

/// The most times smaller a texture is made (a 1024 one becomes 64).
pub const MAX_SHRINK: u32 = 16;

/// What can be sent for a model.
#[derive(Debug, PartialEq)]
pub enum Fit {
    /// The data as it is.
    AsIs,
    /// A copy: its textures `shrink` times smaller on each side (1: full size, packed again),
    /// and with `cape_hidden`, a see-through cape texture added.
    Copy { data: Vec<u8>, shrink: u32, cape_hidden: bool },
    /// Too big even with its textures [`MAX_SHRINK`] times smaller (its size then, in bytes).
    TooBig(usize),
}

/// `data` (a model's data block) made to pass `fits` (whether a block can be sent).
pub fn fit(data: &[u8], fits: &dyn Fn(&[u8]) -> bool) -> Fit {
    let caped = hide_empty_cape(data);
    let cape_hidden = caped.is_some();
    let base = caped.as_deref().unwrap_or(data);
    if fits(base) {
        return match caped {
            Some(data) => Fit::Copy { data, shrink: 1, cape_hidden },
            None => Fit::AsIs,
        };
    }
    let mut k = 1;
    let mut last = base.len();
    while k <= MAX_SHRINK {
        let Ok(smaller) = shrink_textures(base, k) else { return Fit::TooBig(last) };
        if fits(&smaller) {
            return Fit::Copy { data: smaller, shrink: k, cape_hidden };
        }
        last = smaller.len();
        k *= 2;
    }
    Fit::TooBig(last)
}

/// `data` with a see-through cape texture, when it has a cape part (a `CAPE` root) and no cape
/// texture of its own; None when it needs none (or won't read). Java CPM draws such a part with
/// the player's cape, or with its "CAPE" placeholder for a player without one; this draws it
/// with nothing. The declared size is the cape sheet's (64x32), so the image can be one pixel.
pub fn hide_empty_cape(data: &[u8]) -> Option<Vec<u8>> {
    let raw = format::read_definition(data).ok()?;
    let has_cape_root = raw.extra_roots.iter().any(|r| r.root == ROOT_CAPE);
    if !has_cape_root || raw.cape_texture.is_some() {
        return None;
    }
    let clear = png::encode_rgba_best(1, 1, &[0, 0, 0, 0]);
    format::add_texture(data, SHEET_CAPE, [64, 32], &clear).ok()
}

/// `RootModelType.CAPE.ordinal()`.
const ROOT_CAPE: u8 = 0;

/// `data` with every texture image `k` times smaller on each side (averaged, see-through pixels
/// weighted out: [`crate::sheet::downsample`]; 1 keeps the pixels), written as small as this
/// mod's PNG writer makes it ([`png::encode_rgba_best`]). The declared texture sizes stay, so
/// the model's UVs still land where they did. An image that won't decode, or is already smaller
/// than `k`, is kept.
pub fn shrink_textures(data: &[u8], k: u32) -> cpm_core::Result<Vec<u8>> {
    format::replace_textures(data, &mut |_, _, bytes| {
        let (h, rgba) = png::decode(bytes, 4096 * 4096).ok()?;
        if h.width < k || h.height < k {
            return None;
        }
        let (small, size) = if k == 1 {
            (rgba, [h.width, h.height])
        } else {
            crate::sheet::downsample(&rgba, [h.width, h.height], k)
        };
        let png = png::encode_rgba_best(size[0], size[1], &small);
        // At full size, keep the file's own image if this one is no smaller.
        if k == 1 && png.len() >= bytes.len() {
            return None;
        }
        Some(NewTexture { png, shrink: k })
    })
}
