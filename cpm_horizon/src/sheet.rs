//! The texture sheet: every model's texture packed into the one runtime image slot the mod API
//! has (`host.mod_image`, the `horizon/modimage` sprite, 1024 x 1024), and each posed box turned
//! into quads that sample its model's part of it.
//!
//! Each model's part ([`Composite`]) is its texture at the top left, a 4-pixel white patch to its
//! right (untextured "colour" cubes draw it times their colour), then its own elytra and cape
//! sheets when it has them. The parts are shelf-packed ([`pack`]): the local player's first,
//! then the others by height. A part that does not fit is left out, and that player is drawn
//! vanilla. Layout and UV mapping follow the CPM port's `runtime.rs` (Scrapper1824, MIT).

use cpm_core::glam::Vec3;
use cpm_core::{ArmorSlot, BoxTexture, LoadedModel, PosedBox, Sheet};

/// The sprite `mod_image` fills.
pub const SPRITE: &str = "horizon/modimage";
/// Its side in pixels.
pub const SHEET_PX: u32 = 1024;
/// The white patch's side.
pub const WHITE_PX: u32 = 4;
/// Light for glowing faces: full sky and block light (sky in bits 0..8, block in 8..16).
pub const FULL_BRIGHT: u32 = 240 | (240 << 8);

/// Whose part of the sheet: the local player's chosen model, or another player's by entity id.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Key {
    Own,
    Entity(i32),
}

/// Where the pieces of one model's part sit, from the part's top left, in pixels.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Composite {
    pub size: [u32; 2],
    pub white: [u32; 2],
    pub elytra: Option<[u32; 2]>,
    pub cape: Option<[u32; 2]>,
}

/// The [`Composite`] of a texture `png` pixels in size and optional elytra and cape sheets.
pub fn composite(png: [u32; 2], elytra: Option<[u32; 2]>, cape: Option<[u32; 2]>) -> Composite {
    let [pw, ph] = png;
    let at = [pw + WHITE_PX, 0];
    let [ew, eh] = elytra.unwrap_or([0, 0]);
    let cape_at = [at[0] + ew, 0];
    let [cw, ch] = cape.unwrap_or([0, 0]);
    Composite {
        size: [cape_at[0] + cw, ph.max(WHITE_PX).max(eh).max(ch)],
        white: [pw, 0],
        elytra: elytra.map(|_| at),
        cape: cape.map(|_| cape_at),
    }
}

/// A sheet that is usable: a decoded image of its stated size.
fn usable(sheet: &Option<Sheet>) -> Option<&Sheet> {
    sheet.as_ref().filter(|e| {
        let [w, h] = e.png_px;
        w > 0 && h > 0 && e.texture_px[0] > 0 && e.texture_px[1] > 0 && e.rgba.len() == (w * h * 4) as usize
    })
}

pub fn model_composite(model: &LoadedModel) -> Composite {
    composite(model.png_px, usable(&model.elytra).map(|e| e.png_px), usable(&model.cape).map(|e| e.png_px))
}

/// Whether the model can be drawn from the sheet: it has a texture of its own. A model that
/// uses the player's own skin cannot (the mod API does not give mods the skin's pixels).
pub fn drawable(model: &LoadedModel) -> bool {
    let [w, h] = model.png_px;
    w > 0 && h > 0 && model.texture_rgba.len() == (w * h * 4) as usize
}

/// The largest side another player's model part may have in the sheet: four of them fit.
pub const MAX_PART_PX: u32 = 512;
/// The largest side the local player's own part may have: it is drawn closest, so it keeps more
/// detail (a 646 x 642 part still leaves room for four 512-limited others beside and below it).
pub const MAX_OWN_PART_PX: u32 = 768;

/// Shrinks a model's images by the smallest whole factor that brings its part within
/// `max` pixels a side ([`MAX_PART_PX`]: a 642-pixel texture to 321), averaging each block of pixels. UVs need no
/// change: they map through each image's real size (`png_px`). The factor used (1: unchanged).
/// Animated textures write at the full size, so a shrunk model's must stay off.
pub fn shrink_to_fit(model: &mut LoadedModel, max: u32) -> u32 {
    let sizes = |k: u32| {
        let d = |s: [u32; 2]| [s[0].div_ceil(k), s[1].div_ceil(k)];
        composite(
            d(model.png_px),
            usable(&model.elytra).map(|e| d(e.png_px)),
            usable(&model.cape).map(|e| d(e.png_px)),
        )
        .size
    };
    let Some(k) = (1..=16).find(|&k| {
        let [w, h] = sizes(k);
        w <= max && h <= max
    }) else {
        return 0;
    };
    if k == 1 {
        return 1;
    }
    let (rgba, px) = downsample(&model.texture_rgba, model.png_px, k);
    model.texture_rgba = rgba;
    model.png_px = px;
    for sheet in [&mut model.elytra, &mut model.cape] {
        if let Some(e) = sheet.as_mut().filter(|e| e.rgba.len() == (e.png_px[0] * e.png_px[1] * 4) as usize) {
            let (rgba, px) = downsample(&e.rgba, e.png_px, k);
            e.rgba = rgba;
            e.png_px = px;
        }
    }
    k
}

/// `rgba` (`size` pixels) with each `k` x `k` block averaged into one pixel (alpha-weighted, so
/// see-through pixels don't darken the edges).
pub fn downsample(rgba: &[u8], size: [u32; 2], k: u32) -> (Vec<u8>, [u32; 2]) {
    let [w, h] = size;
    let (nw, nh) = (w.div_ceil(k), h.div_ceil(k));
    let mut out = vec![0u8; (nw * nh * 4) as usize];
    for y in 0..nh {
        for x in 0..nw {
            let (mut sum, mut a_sum, mut n) = ([0u32; 3], 0u32, 0u32);
            for sy in y * k..((y + 1) * k).min(h) {
                for sx in x * k..((x + 1) * k).min(w) {
                    let p = &rgba[((sy * w + sx) * 4) as usize..][..4];
                    let a = p[3] as u32;
                    for c in 0..3 {
                        sum[c] += p[c] as u32 * a;
                    }
                    a_sum += a;
                    n += 1;
                }
            }
            let o = ((y * nw + x) * 4) as usize;
            if a_sum > 0 {
                for c in 0..3 {
                    out[o + c] = (sum[c] / a_sum) as u8;
                }
            }
            out[o + 3] = (a_sum / n.max(1)) as u8;
        }
    }
    (out, [nw, nh])
}

/// Shelf-packs `parts` (key, size) into the sheet in the order given: each on the current shelf
/// when it fits there, else on a new shelf below. Returns where each placed part's top left is,
/// and the height used. Parts that do not fit are left out.
pub fn pack(parts: &[(Key, [u32; 2])]) -> (Vec<(Key, [u32; 2])>, u32) {
    let mut placed = Vec::new();
    let (mut x, mut y, mut shelf) = (0u32, 0u32, 0u32);
    for &(key, [w, h]) in parts {
        if w == 0 || h == 0 || w > SHEET_PX || h > SHEET_PX {
            continue;
        }
        if x + w > SHEET_PX {
            y += shelf;
            x = 0;
            shelf = 0;
        }
        if y + h > SHEET_PX {
            continue;
        }
        placed.push((key, [x, y]));
        x += w;
        shelf = shelf.max(h);
    }
    (placed, (y + shelf).min(SHEET_PX))
}

/// Orders parts for [`pack`]: the local player's first, then the tallest first (fewer gaps).
pub fn pack_order(parts: &mut [(Key, [u32; 2])]) {
    parts.sort_by(|a, b| match (a.0, b.0) {
        (Key::Own, Key::Own) => std::cmp::Ordering::Equal,
        (Key::Own, _) => std::cmp::Ordering::Less,
        (_, Key::Own) => std::cmp::Ordering::Greater,
        _ => b.1[1].cmp(&a.1[1]).then(b.1[0].cmp(&a.1[0])).then(a.0.cmp(&b.0)),
    });
}

/// Copies `rgba` (`size` pixels) into `out` (`out_w` pixels wide) at `at`.
fn blit(out: &mut [u8], out_w: u32, at: [u32; 2], rgba: &[u8], size: [u32; 2]) {
    let row = (size[0] * 4) as usize;
    for y in 0..size[1] as usize {
        let to = ((at[1] as usize + y) * out_w as usize + at[0] as usize) * 4;
        out[to..to + row].copy_from_slice(&rgba[y * row..][..row]);
    }
}

/// Writes `model`'s part into `rgba` (the sheet, [`SHEET_PX`] wide, `height` rows) at `base`.
/// False (nothing written) when it does not fit there.
pub fn put_model(rgba: &mut [u8], height: u32, model: &LoadedModel, base: [u32; 2]) -> bool {
    let c = model_composite(model);
    let fits = base[0] + c.size[0] <= SHEET_PX
        && base[1] + c.size[1] <= height
        && rgba.len() >= (SHEET_PX * height * 4) as usize
        && drawable(model);
    if !fits {
        return false;
    }
    let w = SHEET_PX;
    blit(rgba, w, base, &model.texture_rgba, model.png_px);
    for y in 0..WHITE_PX {
        let at = (((base[1] + y) * w + base[0] + c.white[0]) * 4) as usize;
        rgba[at..at + (WHITE_PX * 4) as usize].fill(255);
    }
    if let (Some(at), Some(e)) = (c.elytra, usable(&model.elytra)) {
        blit(rgba, w, add2(base, at), &e.rgba, e.png_px);
    }
    if let (Some(at), Some(e)) = (c.cape, usable(&model.cape)) {
        blit(rgba, w, add2(base, at), &e.rgba, e.png_px);
    }
    true
}

fn add2(a: [u32; 2], b: [u32; 2]) -> [u32; 2] {
    [a[0] + b[0], a[1] + b[1]]
}

/// Sheet pixels to the sprite's texels (16 a side), as `quad` takes them.
pub fn to_texels(px: [f32; 4]) -> [f32; 4] {
    px.map(|v| v * 16.0 / SHEET_PX as f32)
}

/// A face's `uv` (pixels of the declared size `texture_px` of an image placed at `at`) in sprite
/// texels: scaled to the image's real size `png_px` first, as CPM stretches the PNG over the
/// declared size.
pub fn slot_uv(uv: [f32; 4], texture_px: [u32; 2], png_px: [u32; 2], at: [u32; 2]) -> [f32; 4] {
    let scale = |png: u32, declared: u32| if declared == 0 { 1.0 } else { png as f32 / declared as f32 };
    let (sx, sy) = (scale(png_px[0], texture_px[0]), scale(png_px[1], texture_px[1]));
    let (x, y) = (at[0] as f32, at[1] as f32);
    to_texels([x + uv[0] * sx, y + uv[1] * sy, x + uv[2] * sx, y + uv[3] * sy])
}

/// The centre of the white patch at `at`, for every corner.
pub fn white_uv_at(at: [u32; 2]) -> [f32; 4] {
    let [u, v, ..] = to_texels([(at[0] + WHITE_PX / 2) as f32, (at[1] + WHITE_PX / 2) as f32, 0.0, 0.0]);
    [u, v, u, v]
}

/// One face to draw: corners in the player's draw frame (blocks; TL, BL, BR, TR), its UV in
/// sprite texels, 0xRRGGBB tint, whether it glows (drawn full bright), and which sprite it samples
/// (an index into [`Quads::sprites`]; 0 is the sheet, [`SPRITE`]).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Quad {
    pub corners: [[f32; 3]; 4],
    pub uv: [f32; 4],
    pub tint: u32,
    pub glow: bool,
    pub sprite: usize,
}

/// A posed model as faces, and the sprites they sample (the sheet first).
#[derive(Debug, Clone, PartialEq)]
pub struct Quads {
    pub quads: Vec<Quad>,
    pub sprites: Vec<String>,
}

impl Quads {
    fn sprite(&mut self, name: &str) -> usize {
        match self.sprites.iter().position(|s| s == name) {
            Some(i) => i,
            None => {
                self.sprites.push(name.to_owned());
                self.sprites.len() - 1
            }
        }
    }
}

/// What the player wears that the model draws in its own shape: per armour slot (helmet,
/// chestplate, leggings, boots) its texture layers (sprite, 0xRRGGBB tint), and the worn
/// elytra's sprite.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Worn {
    pub armor: [Vec<(String, u32)>; 4],
    pub elytra: Option<String>,
}

/// Leather armour's colour when it isn't dyed (`DyedItemColor.LEATHER_COLOR`).
pub const LEATHER_UNDYED: u32 = 0xA0_6540;

/// The armour slot index in [`Worn::armor`].
pub fn slot_index(slot: ArmorSlot) -> usize {
    match slot {
        ArmorSlot::Helmet => 0,
        ArmorSlot::Chestplate => 1,
        ArmorSlot::Leggings => 2,
        ArmorSlot::Boots => 3,
    }
}

/// The texture layers of the vanilla armour item `item` (`minecraft:diamond_helmet`) worn in
/// `slot`, as the game names its equipment sprites: `entity/equipment/humanoid/<material>`
/// (`humanoid_leggings` for leggings), `golden` as `gold`, `turtle` as `turtle_scute`; leather
/// tinted with its dye (`dyed`) plus its untinted overlay. Empty for anything else (a modded
/// item, a pumpkin, another slot's piece).
pub fn armor_layers(item: &str, slot: ArmorSlot, dyed: Option<u32>) -> Vec<(String, u32)> {
    let suffix = match slot {
        ArmorSlot::Helmet => "_helmet",
        ArmorSlot::Chestplate => "_chestplate",
        ArmorSlot::Leggings => "_leggings",
        ArmorSlot::Boots => "_boots",
    };
    let Some(material) = item.strip_prefix("minecraft:").and_then(|m| m.strip_suffix(suffix)).filter(|m| !m.is_empty())
    else {
        return Vec::new();
    };
    let asset = match material {
        "golden" => "gold",
        "turtle" => "turtle_scute",
        other => other,
    };
    let kind = if slot == ArmorSlot::Leggings { "humanoid_leggings" } else { "humanoid" };
    let base = format!("entity/equipment/{kind}/{asset}");
    if asset != "leather" {
        return vec![(base, 0xFF_FFFF)];
    }
    vec![(base, dyed.unwrap_or(LEATHER_UNDYED) & 0xFF_FFFF), (format!("entity/equipment/{kind}/leather_overlay"), 0xFF_FFFF)]
}

/// The worn elytra's sprite.
pub const ELYTRA_SPRITE: &str = "entity/equipment/wings/elytra";

/// A face's `uv` (pixels of a `texture_px` texture) on a sprite of its own (an armour or elytra
/// texture): its fraction of the texture, in texels of 16 a side.
pub fn own_uv(uv: [f32; 4], texture_px: [u32; 2]) -> [f32; 4] {
    let d = |v: u32| if v == 0 { 1.0 } else { v as f32 };
    let (w, h) = (d(texture_px[0]), d(texture_px[1]));
    [uv[0] / w * 16.0, uv[1] / h * 16.0, uv[2] / w * 16.0, uv[3] / h * 16.0]
}

fn mul_rgb(a: u32, b: u32) -> u32 {
    let ch = |s: u32| ((a >> s & 255) * (b >> s & 255) / 255) << s;
    ch(16) | ch(8) | ch(0)
}

/// `boxes` (posed from `model`, whose part is at `base`) as quads. Skin boxes sample the model's
/// texture, untextured boxes the white patch, elytra and cape boxes the model's own sheets.
/// Armour boxes take each of their slot's worn layers in `worn`, and elytra boxes without the
/// model's own sheet the worn elytra's sprite. Boxes with nothing to sample (an empty slot, the
/// player's own cape) are left out.
pub fn quads(model: &LoadedModel, boxes: &[PosedBox], base: [u32; 2], worn: &Worn) -> Quads {
    let c = model_composite(model);
    let mut out = Quads { quads: Vec::with_capacity(boxes.len() * 6), sprites: vec![SPRITE.to_owned()] };
    // Per box: (sprite, uv mapping, tint) for each pass.
    type Map = Box<dyn Fn([f32; 4]) -> [f32; 4]>;
    for b in boxes {
        let mut passes: Vec<(usize, Map, u32)> = Vec::new();
        if !b.textured {
            let w = white_uv_at(add2(base, c.white));
            passes.push((0, Box::new(move |_| w), b.tint));
        } else {
            match b.texture {
                BoxTexture::Skin => {
                    let (tp, pp) = (b.texture_px, model.png_px);
                    passes.push((0, Box::new(move |uv| slot_uv(uv, tp, pp, base)), b.tint));
                }
                BoxTexture::Elytra => match (c.elytra, usable(&model.elytra), &worn.elytra) {
                    (Some(at), Some(e), _) => {
                        let (tp, pp, at) = (b.texture_px, e.png_px, add2(base, at));
                        passes.push((0, Box::new(move |uv| slot_uv(uv, tp, pp, at)), b.tint));
                    }
                    (_, _, Some(sprite)) => {
                        let i = out.sprite(sprite);
                        let tp = b.texture_px;
                        passes.push((i, Box::new(move |uv| own_uv(uv, tp)), b.tint));
                    }
                    _ => {}
                },
                BoxTexture::Cape => {
                    if let (Some(at), Some(e)) = (c.cape, usable(&model.cape)) {
                        let (tp, pp, at) = (b.texture_px, e.png_px, add2(base, at));
                        passes.push((0, Box::new(move |uv| slot_uv(uv, tp, pp, at)), b.tint));
                    }
                }
                BoxTexture::Armor(slot) => {
                    for (sprite, tint) in &worn.armor[slot_index(slot)] {
                        let i = out.sprite(sprite);
                        let tp = b.texture_px;
                        passes.push((i, Box::new(move |uv| own_uv(uv, tp)), mul_rgb(b.tint, *tint)));
                    }
                }
                BoxTexture::PlayerCape => {}
            }
        }
        for (sprite, map, tint) in &passes {
            for face in b.faces.iter().flatten() {
                let corners = face.corners.map(|p| b.transform.transform_point3(Vec3::from_array(p)).to_array());
                out.quads.push(Quad { corners, uv: map(face.uv), tint: tint & 0xFF_FFFF, glow: b.glow, sprite: *sprite });
            }
        }
    }
    out
}

/// Orders `quads` farthest first from `eye` (in the same frame as the corners), as Minecraft
/// sorts the translucent entity buffer CPM draws in, so see-through faces blend over what is
/// behind them. A stable sort: ties keep the model's order.
pub fn back_to_front(quads: &mut [Quad], eye: [f32; 3]) {
    let eye = Vec3::from_array(eye);
    let dist = |q: &Quad| {
        let c = q.corners.iter().fold(Vec3::ZERO, |s, p| s + Vec3::from_array(*p)) / 4.0;
        (c - eye).length_squared()
    };
    let mut keyed: Vec<(f32, Quad)> = quads.iter().map(|q| (dist(q), *q)).collect();
    keyed.sort_by(|a, b| b.0.total_cmp(&a.0));
    for (slot, (_, q)) in quads.iter_mut().zip(keyed) {
        *slot = q;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn composite_layout() {
        let c = composite([64, 64], Some([64, 32]), None);
        assert_eq!(c.white, [64, 0]);
        assert_eq!(c.elytra, Some([68, 0]));
        assert_eq!(c.cape, None);
        assert_eq!(c.size, [132, 64]);
    }

    #[test]
    fn packs_on_shelves() {
        let mut parts = vec![(Key::Entity(2), [500, 64]), (Key::Own, [68, 64]), (Key::Entity(1), [500, 128])];
        pack_order(&mut parts);
        assert_eq!(parts[0].0, Key::Own);
        assert_eq!(parts[1].0, Key::Entity(1));
        let (placed, h) = pack(&parts);
        assert_eq!(placed, vec![(Key::Own, [0, 0]), (Key::Entity(1), [68, 0]), (Key::Entity(2), [0, 128])]);
        assert_eq!(h, 192);
    }

    #[test]
    fn too_big_is_left_out() {
        let (placed, h) = pack(&[(Key::Own, [2000, 64]), (Key::Entity(1), [64, 64])]);
        assert_eq!(placed, vec![(Key::Entity(1), [0, 0])]);
        assert_eq!(h, 64);
    }

    #[test]
    fn uv_maps_into_the_sheet() {
        // A 64x64 texture at (0,0): its full width is 64/1024 of the sprite = 1 texel.
        assert_eq!(slot_uv([0.0, 0.0, 64.0, 64.0], [64, 64], [64, 64], [0, 0]), [0.0, 0.0, 1.0, 1.0]);
        // A 128x128 PNG over a declared 64x64 texture, placed at (128, 0).
        assert_eq!(slot_uv([0.0, 0.0, 64.0, 64.0], [64, 64], [128, 128], [128, 0]), [2.0, 0.0, 4.0, 2.0]);
        assert_eq!(white_uv_at([62, 0]), [1.0, 0.03125, 1.0, 0.03125]);
    }

    #[test]
    fn downsample_averages_blocks() {
        // 2x2 -> 1x1: one opaque red, one opaque blue, two clear pixels.
        let px = [255, 0, 0, 255, 0, 0, 255, 255, 0, 0, 0, 0, 9, 9, 9, 0];
        let (out, size) = downsample(&px, [2, 2], 2);
        assert_eq!(size, [1, 1]);
        assert_eq!(out, vec![127, 0, 127, 127]);
        // Odd sizes round up.
        assert_eq!(downsample(&[0; 3 * 3 * 4], [3, 3], 2).1, [2, 2]);
    }

    #[test]
    fn armour_sprites_are_the_games_names() {
        assert_eq!(armor_layers("minecraft:diamond_helmet", ArmorSlot::Helmet, None), vec![("entity/equipment/humanoid/diamond".to_owned(), 0xFF_FFFF)]);
        assert_eq!(armor_layers("minecraft:golden_leggings", ArmorSlot::Leggings, None)[0].0, "entity/equipment/humanoid_leggings/gold");
        assert_eq!(armor_layers("minecraft:turtle_helmet", ArmorSlot::Helmet, None)[0].0, "entity/equipment/humanoid/turtle_scute");
        let leather = armor_layers("minecraft:leather_boots", ArmorSlot::Boots, Some(0x123456));
        assert_eq!(leather, vec![("entity/equipment/humanoid/leather".to_owned(), 0x123456), ("entity/equipment/humanoid/leather_overlay".to_owned(), 0xFF_FFFF)]);
        assert!(armor_layers("minecraft:diamond_helmet", ArmorSlot::Boots, None).is_empty());
        assert!(armor_layers("minecraft:carved_pumpkin", ArmorSlot::Helmet, None).is_empty());
        assert!(armor_layers("othermod:steel_helmet", ArmorSlot::Helmet, None).is_empty());
    }

    #[test]
    fn sorts_far_first() {
        let q = |z: f32| Quad { corners: [[0.0, 0.0, z]; 4], uv: [0.0; 4], tint: 0, glow: false, sprite: 0 };
        let mut v = vec![q(1.0), q(5.0), q(3.0)];
        back_to_front(&mut v, [0.0, 0.0, 0.0]);
        assert_eq!(v.iter().map(|q| q.corners[0][2]).collect::<Vec<_>>(), vec![5.0, 3.0, 1.0]);
    }
}
