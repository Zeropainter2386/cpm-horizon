// The Horizon mod's side: `format::data_block` (what the server is sent) and the texture sheet
// (`cpm_horizon/src/sheet.rs`, included here) over a small model built in the test.
use cpm_core::write::{Writer, checksummed};
use cpm_core::{LoadedModel, PoseInput};

#[path = "../../../cpm_horizon/src/sheet.rs"]
mod sheet;
#[path = "../../../cpm_horizon/src/send.rs"]
mod send;
#[path = "../../../cpm_horizon/src/links.rs"]
mod links;

/// Model data: a 64x64 green texture and one 8x8x8 cube on the head.
fn data() -> Vec<u8> {
    let mut img = cpm_core::skin::Image::new(64, 64);
    img.argb.fill(0xFF00_FF00);
    let png = img.encode_png();
    let mut skin_type = Writer::new();
    skin_type.u8(1);
    let mut tex = Writer::new();
    let mut block = Writer::new();
    block.bytes(&png);
    tex.i16(64).i16(64).block(&block);
    let mut c = Writer::new();
    c.varint(1);
    c.u8(0x03).varint(0);
    c.var_vec3([0.0; 3]).angle([0.0; 3]);
    c.var_vec3([8.0; 3]).var_vec3([-4.0, -8.0, -4.0]).varint(0).varint(0);
    let mut body = Writer::new();
    body.object_block(11, &skin_type).object_block(5, &tex).object_block(21, &c);
    body.object_block(0, &Writer::new());
    checksummed(0x53, &body.into_bytes())
}

/// A `.cpmmodel` file holding `data`: name, description, data, no overflow, no icon.
fn file(data: &[u8]) -> Vec<u8> {
    let mut w = Writer::new();
    let mut d = Writer::new();
    d.bytes(data);
    w.utf("Test").utf("a test").block(&d).block(&Writer::new()).block(&Writer::new());
    checksummed(0x53, &w.into_bytes())
}

#[test]
fn data_block_is_what_the_server_gets() {
    let data = data();
    let f = file(&data);
    assert_eq!(cpm_core::format::data_block(&f).unwrap(), data);
    // And it reads back as the same model, as another player's client loads it.
    let raw = cpm_core::format::read_definition(&data).unwrap();
    assert_eq!(raw, cpm_core::format::read_cpmmodel(&f).unwrap().data);
}

#[test]
fn data_block_refuses_a_broken_file() {
    let mut f = file(&data());
    let n = f.len();
    f[n - 1] ^= 0xFF;
    assert!(cpm_core::format::data_block(&f).is_err());
}

#[test]
fn model_draws_from_its_place_in_the_sheet() {
    let model = LoadedModel::from_file(cpm_core::format::read_cpmmodel(&file(&data())).unwrap()).unwrap();
    assert!(sheet::drawable(&model));
    let size = sheet::model_composite(&model).size;
    assert_eq!(size, [68, 64]);
    let mut parts = vec![(sheet::Key::Entity(7), size), (sheet::Key::Own, size)];
    sheet::pack_order(&mut parts);
    let (placed, height) = sheet::pack(&parts);
    assert_eq!(placed, vec![(sheet::Key::Own, [0, 0]), (sheet::Key::Entity(7), [68, 0])]);
    let mut rgba = vec![0u8; (sheet::SHEET_PX * height * 4) as usize];
    for (_, at) in &placed {
        assert!(sheet::put_model(&mut rgba, height, &model, *at));
    }
    // The second copy's texture starts at x 68: green, opaque; the white patch at x 64..68.
    let px = |x: usize, y: usize| &rgba[(y * 1024 + x) * 4..][..4];
    assert_eq!(px(68, 0), &[0, 255, 0, 255]);
    assert_eq!(px(65, 1), &[255, 255, 255, 255]);

    let mut model = model;
    let boxes = model.pose(&PoseInput::default());
    let quads = sheet::quads(&model, &boxes, [68, 0], &sheet::Worn::default()).quads;
    assert!(!quads.is_empty());
    // Every UV is inside that model's part of the sheet (68..136 pixels = 1.0625..2.125 texels).
    for q in &quads {
        for u in [q.uv[0], q.uv[2]] {
            assert!((1.0625..=2.125).contains(&u), "u {u}");
        }
        for v in [q.uv[1], q.uv[3]] {
            assert!((0.0..=1.0).contains(&v), "v {v}");
        }
    }
    // The head cube sits above the feet, within about two blocks.
    let top = quads.iter().flat_map(|q| q.corners).map(|c| c[1]).fold(f32::MIN, f32::max);
    assert!(top > 1.5 && top < 2.5, "top {top}");
}

/// Worn armour is drawn on the model with the game's armour sprites (leather tinted, plus its
/// overlay); the model's own boxes stay on the sheet; nothing worn adds no sprites.
#[test]
fn worn_armour_draws_with_the_games_sprites() {
    let mut model = LoadedModel::from_file(cpm_core::format::read_cpmmodel(&file(&data())).unwrap()).unwrap();
    let bare = model.pose(&PoseInput::default());
    assert_eq!(sheet::quads(&model, &bare, [0, 0], &sheet::Worn::default()).sprites, vec![sheet::SPRITE]);

    let mut worn = sheet::Worn::default();
    worn.armor[sheet::slot_index(cpm_core::ArmorSlot::Chestplate)] =
        sheet::armor_layers("minecraft:iron_chestplate", cpm_core::ArmorSlot::Chestplate, None);
    worn.armor[sheet::slot_index(cpm_core::ArmorSlot::Boots)] =
        sheet::armor_layers("minecraft:leather_boots", cpm_core::ArmorSlot::Boots, Some(0x3366FF));
    let input = PoseInput {
        equipment: cpm_core::Equipment { chest: true, feet: true, chest_humanoid: true, ..Default::default() },
        ..Default::default()
    };
    let posed = model.pose_with_items(&input);
    let q = sheet::quads(&model, &posed.boxes, [0, 0], &worn);
    for name in ["entity/equipment/humanoid/iron", "entity/equipment/humanoid/leather", "entity/equipment/humanoid/leather_overlay"] {
        let i = q.sprites.iter().position(|s| s == name).unwrap_or_else(|| panic!("{name} missing: {:?}", q.sprites));
        let on: Vec<_> = q.quads.iter().filter(|x| x.sprite == i).collect();
        assert!(!on.is_empty(), "{name} draws nothing");
        // Armour UVs cover the 64x32 armour texture, as 16 texels a side.
        for x in &on {
            assert!(x.uv.iter().all(|u| (0.0..=16.0).contains(u)), "{name} uv {:?}", x.uv);
        }
    }
    let leather = q.sprites.iter().position(|s| s == "entity/equipment/humanoid/leather").unwrap();
    assert!(q.quads.iter().filter(|x| x.sprite == leather).all(|x| x.tint == 0x3366FF));
    // The model's own cube is still drawn from the sheet.
    assert!(q.quads.iter().any(|x| x.sprite == 0));
    // The held items' anchors are there for the hands and the head.
    assert_eq!(posed.items.len(), 3);
}

/// Writes `cpm-test.cpmmodel` (for trying the mod in game) to `$CPM_SAMPLE_OUT`: the vanilla
/// body coloured by part (head red, body blue, arms yellow, legs green, no outer layer) and a
/// magenta 10x3x10 colour cube on top of the head. `cargo test --test horizon_sheet -- --ignored`.
#[test]
#[ignore]
fn write_sample() {
    let Ok(out) = std::env::var("CPM_SAMPLE_OUT") else { return };
    let mut img = cpm_core::skin::Image::new(64, 64);
    img.argb.fill(0);
    let mut rect = |x0: u32, y0: u32, x1: u32, y1: u32, c: u32| {
        for y in y0..y1 {
            for x in x0..x1 {
                img.argb[(y * 64 + x) as usize] = c;
            }
        }
    };
    let (red, blue, yellow, green) = (0xFFE0_3030, 0xFF30_50E0, 0xFFF0_D020, 0xFF30_C040);
    rect(0, 0, 32, 16, red); // head
    rect(0, 16, 16, 32, green); // right leg
    rect(16, 16, 40, 32, blue); // body
    rect(40, 16, 56, 32, yellow); // right arm
    rect(16, 48, 32, 64, green); // left leg
    rect(32, 48, 48, 64, yellow); // left arm
    let png = img.encode_png();
    let mut skin_type = Writer::new();
    skin_type.u8(1);
    let mut tex = Writer::new();
    let mut block = Writer::new();
    block.bytes(&png);
    tex.i16(64).i16(64).block(&block);
    let mut c = Writer::new();
    c.varint(1);
    // A colour cube (mesh, no texture: drawn from the sheet's white patch times its colour):
    // a magenta 10x3x10 slab on top of the head, wider than the head so it shows from any side.
    c.u8(0x01).varint(0);
    c.var_vec3([0.0; 3]).angle([0.0; 3]);
    c.var_vec3([10.0, 3.0, 10.0]).var_vec3([-5.0, -11.0, -5.0]).bytes(&[0xFF, 0x20, 0xFF]);
    let mut body = Writer::new();
    body.object_block(11, &skin_type).object_block(5, &tex).object_block(21, &c);
    body.object_block(0, &Writer::new());
    let data = checksummed(0x53, &body.into_bytes());
    let mut w = Writer::new();
    let mut d = Writer::new();
    d.bytes(&data);
    w.utf("CPM Horizon test").utf("Coloured parts and a magenta slab on the head").block(&d).block(&Writer::new()).block(&Writer::new());
    let bytes = checksummed(0x53, &w.into_bytes());
    // It must load as the mod loads it.
    let model = LoadedModel::from_file(cpm_core::format::read_cpmmodel(&bytes).unwrap()).unwrap();
    assert!(sheet::drawable(&model));
    std::fs::write(out, bytes).unwrap();
}

/// Offline preview: every `.cpmmodel` in `$CPM_PREVIEW_IN` drawn as the mod draws it (the same
/// sheet packing, pose and quads), front, side and back, into `$CPM_PREVIEW_OUT/<name>.png`, with
/// a line per model on stdout (loads, size, why it's refused).
/// `cargo test --test horizon_sheet preview -- --ignored --nocapture`.
#[test]
#[ignore]
fn preview() {
    let (Ok(input), Ok(output)) = (std::env::var("CPM_PREVIEW_IN"), std::env::var("CPM_PREVIEW_OUT")) else { return };
    std::fs::create_dir_all(&output).unwrap();
    let mut names: Vec<_> = std::fs::read_dir(&input).unwrap().flatten().map(|e| e.path()).collect();
    names.sort();
    let ext = |p: &std::path::Path, e: &str| p.extension().is_some_and(|x| x.eq_ignore_ascii_case(e));
    for path in names.into_iter().filter(|p| ext(p, "cpmmodel") || ext(p, "cpmproject")) {
        let name = path.file_stem().unwrap().to_string_lossy().to_string();
        let mut bytes = std::fs::read(&path).unwrap();
        // An editor project: exported as the editor's Export does, and the .cpmmodel kept.
        if ext(&path, "cpmproject") {
            let project = match cpm_core::project::read_project(&bytes) {
                Ok(p) => p,
                Err(e) => {
                    println!("{name}: REFUSED: project does not read: {e}");
                    continue;
                }
            };
            // A UUID-locked project is only previewed here, in memory: its copy protection is set
            // aside for the drawing and no .cpmmodel is written (the creator locked it to one
            // player; that player exports it from the CPM editor).
            let mut project = project;
            let locked = project.copy_protection.eq_ignore_ascii_case("uuid_lock");
            // The account it is for ($CPM_OWNER_UUID): exported locked to it, as the Java editor
            // locks it to the player exporting it.
            let owner = std::env::var("CPM_OWNER_UUID").ok().and_then(|u| u128::from_str_radix(&u.replace('-', ""), 16).ok());
            if locked {
                if let Some(owner) = owner {
                    let file = cpm_core::export::export_model_locked(&project, owner).unwrap();
                    std::fs::write(std::path::Path::new(&output).join(format!("{name}.cpmmodel")), &file).unwrap();
                    println!("{name}: note: UUID-locked by its creator: exported locked to {owner:032x}");
                } else {
                    println!("{name}: note: UUID-locked by its creator: preview only, no .cpmmodel written");
                }
                project.copy_protection = "normal".into();
            }
            for w in &project.warnings {
                println!("{name}: note: {w}");
            }
            bytes = match cpm_core::export::export_model(&project) {
                Ok(b) => b,
                Err(e) => {
                    println!("{name}: REFUSED: export failed: {e}");
                    continue;
                }
            };
            if !locked {
                std::fs::write(std::path::Path::new(&output).join(format!("{name}.cpmmodel")), &bytes).unwrap();
            }
        }
        let send = match cpm_core::format::data_block(&bytes) {
            Ok(d) => match cpm_core::format::uuid_lock(&d) {
                Some(l) => format!("sends {} KiB, locked to {l:032x}", d.len() / 1024),
                None => format!("sends {} KiB", d.len() / 1024),
            },
            Err(e) => format!("cannot be sent: {e}"),
        };
        let mut model = match cpm_core::format::read_cpmmodel(&bytes).and_then(LoadedModel::from_file) {
            Ok(m) => m,
            Err(e) => {
                println!("{name}: REFUSED: {e}");
                continue;
            }
        };
        if !sheet::drawable(&model) {
            println!("{name}: REFUSED: uses the player's own skin (no texture of its own)");
            continue;
        }
        let original = model.png_px;
        let mut as_others = cpm_core::format::read_cpmmodel(&bytes).and_then(LoadedModel::from_file).unwrap();
        let shrink = sheet::shrink_to_fit(&mut model, sheet::MAX_OWN_PART_PX);
        let others = sheet::shrink_to_fit(&mut as_others, sheet::MAX_PART_PX);
        if others > 1 {
            println!("{name}: note: others see its texture {original:?} at 1/{others}");
        }
        if shrink == 0 {
            println!("{name}: REFUSED: textures too big to fit the sheet");
            continue;
        }
        if shrink > 1 {
            println!("{name}: note: you see its texture {original:?} at 1/{shrink}");
        }
        let size = sheet::model_composite(&model).size;
        let (placed, height) = sheet::pack(&[(sheet::Key::Own, size)]);
        if placed.is_empty() {
            println!("{name}: REFUSED: texture part {size:?} does not fit the 1024 sheet");
            continue;
        }
        let mut rgba = vec![0u8; (sheet::SHEET_PX * height * 4) as usize];
        sheet::put_model(&mut rgba, height, &model, [0, 0]);
        let boxes = model.pose(&PoseInput::default());
        let quads = sheet::quads(&model, &boxes, [0, 0], &sheet::Worn::default()).quads;
        println!("{name}: OK, texture {:?}, part {size:?}, {} boxes, {} faces, {send}", model.png_px, boxes.len(), quads.len());
        let img = render(&quads, &rgba, height);
        std::fs::write(std::path::Path::new(&output).join(format!("{name}.png")), img).unwrap();
        if others > 1 {
            // As other players see it, shrunk further.
            let size = sheet::model_composite(&as_others).size;
            let (_, height) = sheet::pack(&[(sheet::Key::Own, size)]);
            let mut rgba = vec![0u8; (sheet::SHEET_PX * height * 4) as usize];
            sheet::put_model(&mut rgba, height, &as_others, [0, 0]);
            let boxes = as_others.pose(&PoseInput::default());
            let img = render(&sheet::quads(&as_others, &boxes, [0, 0], &sheet::Worn::default()).quads, &rgba, height);
            std::fs::write(std::path::Path::new(&output).join(format!("{name}-as-others-see-it.png")), img).unwrap();
        }
    }
}

const PX_PER_BLOCK: f32 = 96.0;
const VIEW_W: usize = 192;
const VIEW_H: usize = 288;

/// Three orthographic views (front, left side, back) side by side, z-buffered, as a PNG.
fn render(quads: &[sheet::Quad], sheet_rgba: &[u8], sheet_h: u32) -> Vec<u8> {
    let w = VIEW_W * 3;
    let mut img = vec![0u8; w * VIEW_H * 4];
    for px in img.chunks_mut(4) {
        px.copy_from_slice(&[70, 80, 95, 255]);
    }
    // (screen x of a point, depth: larger is nearer)
    let views: [fn([f32; 3]) -> (f32, f32); 3] = [|p| (p[0], p[2]), |p| (-p[2], p[0]), |p| (-p[0], -p[2])];
    for (vi, view) in views.iter().enumerate() {
        let mut depth = vec![f32::MIN; VIEW_W * VIEW_H];
        for q in quads {
            let [u0, v0, u1, v1] = q.uv.map(|t| t * sheet::SHEET_PX as f32 / 16.0);
            let uv = [[u0, v0], [u0, v1], [u1, v1], [u1, v0]];
            let pts: Vec<(f32, f32, f32)> = q
                .corners
                .iter()
                .map(|&c| {
                    let (x, d) = view(c);
                    (VIEW_W as f32 / 2.0 + x * PX_PER_BLOCK, VIEW_H as f32 - 16.0 - c[1] * PX_PER_BLOCK, d)
                })
                .collect();
            for tri in [[0usize, 1, 2], [0, 2, 3]] {
                let [a, b, c] = tri.map(|i| pts[i]);
                let area = (b.0 - a.0) * (c.1 - a.1) - (c.0 - a.0) * (b.1 - a.1);
                if area.abs() < 1e-6 {
                    continue;
                }
                let (x0, x1) = (a.0.min(b.0).min(c.0).floor().max(0.0) as usize, a.0.max(b.0).max(c.0).ceil().min(VIEW_W as f32 - 1.0) as usize);
                let (y0, y1) = (a.1.min(b.1).min(c.1).floor().max(0.0) as usize, a.1.max(b.1).max(c.1).ceil().min(VIEW_H as f32 - 1.0) as usize);
                for y in y0..=y1 {
                    for x in x0..=x1 {
                        let (px, py) = (x as f32 + 0.5, y as f32 + 0.5);
                        let wa = ((b.0 - px) * (c.1 - py) - (c.0 - px) * (b.1 - py)) / area;
                        let wb = ((c.0 - px) * (a.1 - py) - (a.0 - px) * (c.1 - py)) / area;
                        let wc = 1.0 - wa - wb;
                        if wa < 0.0 || wb < 0.0 || wc < 0.0 {
                            continue;
                        }
                        let d = wa * a.2 + wb * b.2 + wc * c.2;
                        if d < depth[y * VIEW_W + x] {
                            continue;
                        }
                        let [ua, va] = uv[tri[0]];
                        let [ub, vb] = uv[tri[1]];
                        let [uc, vc] = uv[tri[2]];
                        let (u, v) = (wa * ua + wb * ub + wc * uc, wa * va + wb * vb + wc * vc);
                        let (tx, ty) = ((u.max(0.0) as u32).min(sheet::SHEET_PX - 1), (v.max(0.0) as u32).min(sheet_h - 1));
                        let t = &sheet_rgba[((ty * sheet::SHEET_PX + tx) * 4) as usize..][..4];
                        if t[3] < 10 {
                            continue;
                        }
                        depth[y * VIEW_W + x] = d;
                        let tint = [(q.tint >> 16) & 255, (q.tint >> 8) & 255, q.tint & 255];
                        let o = (y * w + vi * VIEW_W + x) * 4;
                        for k in 0..3 {
                            img[o + k] = (t[k] as u32 * tint[k] / 255) as u8;
                        }
                        img[o + 3] = 255;
                    }
                }
            }
        }
    }
    cpm_core::png::encode_rgba(w as u32, VIEW_H as u32, &img)
}

/// The Java editor's UUID lock, exported and read back (needs a UUID-locked project in
/// `tests/samples/projects`; skipped without one).
#[test]
fn uuid_lock_round_trip() {
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/samples/projects");
    let Some(path) = std::fs::read_dir(&dir).into_iter().flatten().flatten().map(|e| e.path()).find(|p| p.extension().is_some_and(|e| e == "cpmproject")) else {
        eprintln!("skipping: no project in tests/samples/projects");
        return;
    };
    let project = cpm_core::project::read_project(&std::fs::read(path).unwrap()).unwrap();
    if !project.copy_protection.eq_ignore_ascii_case("uuid_lock") {
        return;
    }
    let owner = 0x0123_4567_89ab_cdef_fedc_ba98_7654_3210u128;
    assert!(cpm_core::export::export_model(&project).is_err());
    let file = cpm_core::export::export_model_locked(&project, owner).unwrap();
    let data = cpm_core::format::data_block(&file).unwrap();
    assert_eq!(cpm_core::format::uuid_lock(&data), Some(owner));
    // Least significant half first, as IOHelper.writeUUID.
    let at = data.windows(16).position(|w| w == [0xfe, 0xdc, 0xba, 0x98, 0x76, 0x54, 0x32, 0x10, 0x01, 0x23, 0x45, 0x67, 0x89, 0xab, 0xcd, 0xef]);
    assert!(at.is_some());
    // And it still loads.
    LoadedModel::from_file(cpm_core::format::read_cpmmodel(&file).unwrap()).unwrap();
}

/// How long posing and building the quads takes per frame, for each `.cpmmodel` in
/// `$CPM_PREVIEW_IN`, walking and looking around (version 2 poses every frame).
/// `cargo test --release --test horizon_sheet pose_speed -- --ignored --nocapture`.
#[test]
#[ignore]
fn pose_speed() {
    let Ok(input) = std::env::var("CPM_PREVIEW_IN") else { return };
    for path in std::fs::read_dir(&input).unwrap().flatten().map(|e| e.path()) {
        if !path.extension().is_some_and(|x| x.eq_ignore_ascii_case("cpmmodel")) {
            continue;
        }
        let bytes = std::fs::read(&path).unwrap();
        let Ok(file) = cpm_core::format::read_cpmmodel(&bytes) else { continue };
        let Ok(mut model) = LoadedModel::from_file(file) else { continue };
        let n = 600u64;
        let start = std::time::Instant::now();
        let mut faces = 0;
        for i in 0..n {
            let input = PoseInput {
                time_ms: i * 16,
                walk_speed: 0.8,
                walk_position: i as f32 * 0.3,
                head_yaw: (i as f32 * 0.05).sin() * 40.0,
                pitch: (i as f32 * 0.03).sin() * 30.0,
                on_ground: true,
                health: Some(1.0),
                ..Default::default()
            };
            let posed = model.pose_with_items(&input);
            faces = sheet::quads(&model, &posed.boxes, [0, 0], &sheet::Worn::default()).quads.len();
            let _ = model.tick_textures(i * 16);
        }
        let per = start.elapsed().as_secs_f64() * 1000.0 / n as f64;
        println!("{}: {per:.3} ms a frame, {faces} faces", path.file_name().unwrap().to_string_lossy());
    }
}

/// The lowest point of each `.cpmmodel` in `$CPM_PREVIEW_IN`, standing and sneaking (blocks
/// from the feet; the game lowers a sneaking player a further 0.125).
#[test]
#[ignore]
fn sneak_height() {
    let Ok(input) = std::env::var("CPM_PREVIEW_IN") else { return };
    for path in std::fs::read_dir(&input).unwrap().flatten().map(|e| e.path()) {
        if !path.extension().is_some_and(|x| x.eq_ignore_ascii_case("cpmmodel")) {
            continue;
        }
        let Ok(file) = cpm_core::format::read_cpmmodel(&std::fs::read(&path).unwrap()) else { continue };
        let Ok(mut model) = LoadedModel::from_file(file) else { continue };
        for sneaking in [false, true] {
            for t in [0u64, 2000] {
                let posed = model.pose(&PoseInput { sneaking, on_ground: true, time_ms: t, ..Default::default() });
                let q = sheet::quads(&model, &posed, [0, 0], &sheet::Worn::default()).quads;
                let low = q.iter().flat_map(|q| q.corners).map(|c| c[1]).fold(f32::MAX, f32::min);
                println!("{} sneaking={sneaking} t={t}: lowest {low:.4}", path.file_name().unwrap().to_string_lossy());
            }
        }
    }
}

/// Model data with a `px` x `px` noisy texture (too big to send at 256 and over), UUID-locked
/// to 42.
fn big_data(px: u32) -> Vec<u8> {
    let mut img = cpm_core::skin::Image::new(px, px);
    let mut seed = 7u32;
    for (i, p) in img.argb.iter_mut().enumerate() {
        seed = seed.wrapping_mul(1_103_515_245).wrapping_add(12345);
        // Blocks of colour with noise in them, as a painted texture has.
        let base = ((i as u32 / 8) % 7) * 0x0024_1A10;
        *p = 0xFF00_0000 | (base ^ (seed >> 12 & 0x0F_0F0F)) & 0xFF_FFFF;
    }
    let png = img.encode_png();
    let mut skin_type = Writer::new();
    skin_type.u8(1);
    let mut tex = Writer::new();
    let mut block = Writer::new();
    block.bytes(&png);
    tex.i16(px as i16).i16(px as i16).block(&block);
    let mut c = Writer::new();
    c.varint(1);
    c.u8(0x03).varint(0);
    c.var_vec3([0.0; 3]).angle([0.0; 3]);
    c.var_vec3([8.0; 3]).var_vec3([-4.0, -8.0, -4.0]).varint(0).varint(0);
    let mut lock = Writer::new();
    lock.bytes(&42u64.to_be_bytes()).bytes(&0u64.to_be_bytes());
    let mut body = Writer::new();
    body.object_block(11, &skin_type).object_block(5, &tex).object_block(21, &c).object_block(9, &lock);
    body.object_block(0, &Writer::new());
    checksummed(0x53, &body.into_bytes())
}

/// A model too big to send goes out with its texture halved (or smaller) until it fits: the
/// copy still loads, keeps its declared texture size and its UUID lock, and is drawn from the
/// smaller image. One that fits goes as it is.
#[test]
fn too_big_models_are_sent_with_smaller_textures() {
    let fits = |d: &[u8]| d.len() <= 32_000;
    assert_eq!(send::fit(&data(), &fits), send::Fit::AsIs);

    let big = big_data(512);
    assert!(big.len() > 32_000, "the test model should be too big ({} bytes)", big.len());
    let send::Fit::Copy { data: small, shrink, cape_hidden: false } = send::fit(&big, &fits) else { panic!("not shrunk") };
    assert!(fits(&small) && shrink >= 1, "shrink {shrink}, {} bytes", small.len());
    assert_eq!(cpm_core::format::uuid_lock(&small), Some(42));
    let raw = cpm_core::format::read_definition(&small).unwrap();
    assert_eq!(raw.texture.as_ref().unwrap().declared, [512, 512]);
    assert_eq!(cpm_core::format::read_definition(&big).unwrap().cubes.len(), raw.cubes.len());
    let file = cpm_core::format::ModelFile { name: "x".into(), desc: String::new(), data: raw, icon_png: Vec::new() };
    let model = LoadedModel::from_file(file).unwrap();
    assert_eq!(model.texture_px, [512, 512]);
    assert_eq!(model.png_px, [512 / shrink, 512 / shrink]);

    // Halving alone, kept for the comparison: a quarter of the pixels.
    let half = send::shrink_textures(&big, 2).unwrap();
    assert!(half.len() < big.len());
    assert_eq!(cpm_core::format::read_definition(&half).unwrap().texture.unwrap().declared, [512, 512]);

    // Nothing makes a model whose cubes alone are too big fit.
    assert!(matches!(send::fit(&big, &|_: &[u8]| false), send::Fit::TooBig(_)));
}

/// Model data with texture `img` (declared at its size), one cube, and with `cape` a cape part
/// (a `CAPE` root made from the cube): as `data`, uncompressed.
fn model_with(img: &cpm_core::skin::Image, cape: bool) -> Vec<u8> {
    let png = img.encode_png();
    let mut skin_type = Writer::new();
    skin_type.u8(1);
    let mut tex = Writer::new();
    let mut block = Writer::new();
    block.bytes(&png);
    tex.i16(img.w as i16).i16(img.h as i16).block(&block);
    let mut c = Writer::new();
    c.varint(1);
    c.u8(0x03).varint(0);
    c.var_vec3([0.0; 3]).angle([0.0; 3]);
    c.var_vec3([8.0; 3]).var_vec3([-4.0, -8.0, -4.0]).varint(0).varint(0);
    let mut body = Writer::new();
    body.object_block(11, &skin_type).object_block(5, &tex).object_block(21, &c);
    if cape {
        // ROOT_INFO: ROOT_MODEL | ROOT_CREATE, RootModelType.CAPE, from cube 10.
        let mut root = Writer::new();
        root.u8(0b110).u8(0).varint(10);
        body.object_block(22, &root);
    }
    body.object_block(0, &Writer::new());
    checksummed(0x53, &body.into_bytes())
}

/// A texture of fine stripes in a few colours (as some real models have: thin coloured lines on white). Too
/// big as it is, it goes at full size packed again (indexed), every pixel kept, rather than
/// halved: halving blends such lines into new colours (salmon and white into pink).
#[test]
fn few_colour_textures_are_sent_full_size() {
    let mut img = cpm_core::skin::Image::new(256, 256);
    for (i, p) in img.argb.iter_mut().enumerate() {
        let (x, y) = (i % 256, i / 256);
        *p = match (x % 4, y % 16) {
            (0, _) => 0xFFB3_5347,
            (_, 0) => 0xFF20_2020,
            _ => 0xFFFF_FFFF,
        };
    }
    let data = model_with(&img, false);
    let fits = |d: &[u8]| d.len() <= 32_767;
    assert!(!fits(&data), "the test model should be too big ({} bytes)", data.len());
    let send::Fit::Copy { data: copy, shrink: 1, cape_hidden: false } = send::fit(&data, &fits) else { panic!("not sent at full size") };
    assert!(fits(&copy));
    let tex = cpm_core::format::read_definition(&copy).unwrap().texture.unwrap();
    assert_eq!(tex.png[25], 3, "indexed");
    let (h, rgba) = cpm_core::png::decode(&tex.png, 1 << 20).unwrap();
    assert_eq!((h.width, h.height), (256, 256));
    let want: Vec<u8> = img.argb.iter().flat_map(|p| [(p >> 16) as u8, (p >> 8) as u8, *p as u8, (p >> 24) as u8]).collect();
    assert_eq!(rgba, want);
}

/// A cape part with no cape texture: the copy sent gets a see-through one (Java CPM would put
/// its "CAPE" placeholder on a player without a cape). Without a cape part, nothing changes.
#[test]
fn an_empty_cape_part_is_sent_hidden() {
    let mut img = cpm_core::skin::Image::new(64, 64);
    img.argb.fill(0xFF00_FF00);
    let fits = |d: &[u8]| d.len() <= 32_767;
    assert_eq!(send::fit(&model_with(&img, false), &fits), send::Fit::AsIs);
    let caped = model_with(&img, true);
    assert!(cpm_core::format::read_definition(&caped).unwrap().cape_texture.is_none());
    let send::Fit::Copy { data, shrink: 1, cape_hidden: true } = send::fit(&caped, &fits) else { panic!("cape not hidden") };
    let raw = cpm_core::format::read_definition(&data).unwrap();
    let cape = raw.cape_texture.expect("a cape texture");
    assert_eq!(cape.declared, [64, 32]);
    assert_eq!(cpm_core::png::decode(&cape.png, 16).unwrap().1, vec![0, 0, 0, 0]);
    assert_eq!(raw.extra_roots, cpm_core::format::read_definition(&caped).unwrap().extra_roots);
    assert_eq!(raw.texture, cpm_core::format::read_definition(&caped).unwrap().texture);
    // Hidden once: the copy needs no more.
    assert!(send::hide_empty_cape(&data).is_none());
}

/// The models in `$CPM_PREVIEW_IN`: their size, and what `fit` sends for each.
#[test]
#[ignore]
fn send_sizes() {
    let Ok(input) = std::env::var("CPM_PREVIEW_IN") else { return };
    for path in std::fs::read_dir(&input).unwrap().flatten().map(|e| e.path()) {
        if !path.extension().is_some_and(|x| x.eq_ignore_ascii_case("cpmmodel")) {
            continue;
        }
        let bytes = std::fs::read(&path).unwrap();
        let Ok(data) = cpm_core::format::data_block(&bytes) else { continue };
        let start = std::time::Instant::now();
        let fit = send::fit(&data, &|d: &[u8]| d.len() + 32 <= 32_767);
        let took = start.elapsed();
        let what = match &fit {
            send::Fit::AsIs => "as is".to_owned(),
            send::Fit::Copy { data: d, shrink, cape_hidden } => {
                let m = cpm_core::format::read_definition(d).unwrap();
                format!("cape hidden {cape_hidden}, textures 1/{shrink}: {} bytes, lock {:?}, png {} bytes", d.len(), cpm_core::format::uuid_lock(d).map(|u| format!("{u:032x}")), m.texture.map_or(0, |t| t.png.len()))
            }
            send::Fit::TooBig(n) => format!("too big ({n})"),
        };
        println!("{}: {} bytes -> {what} in {took:?}", path.file_name().unwrap().to_string_lossy(), data.len());
        // `$CPM_SEND_OUT`: the copy that is sent, as a .cpmmodel, to preview.
        if let (Ok(out), send::Fit::Copy { data: d, .. }) = (std::env::var("CPM_SEND_OUT"), &fit) {
            std::fs::create_dir_all(&out).unwrap();
            std::fs::write(std::path::Path::new(&out).join(path.file_name().unwrap()), file(d)).unwrap();
        }
    }
}

/// How many boxes each `.cpmmodel` in `$CPM_PREVIEW_IN` draws as the head turns and nods.
#[test]
#[ignore]
fn boxes_by_head_look() {
    let Ok(input) = std::env::var("CPM_PREVIEW_IN") else { return };
    for path in std::fs::read_dir(&input).unwrap().flatten().map(|e| e.path()) {
        if !path.extension().is_some_and(|x| x.eq_ignore_ascii_case("cpmmodel")) {
            continue;
        }
        let Ok(file) = cpm_core::format::read_cpmmodel(&std::fs::read(&path).unwrap()) else { continue };
        let Ok(mut model) = LoadedModel::from_file(file) else { continue };
        let mut line = String::new();
        for yaw in [-80.0f32, -60.0, -40.0, -20.0, -5.0, 0.0, 5.0, 20.0, 40.0, 60.0, 80.0] {
            let n = model.pose(&PoseInput { head_yaw: yaw, on_ground: true, time_ms: 5000, ..Default::default() }).len();
            line += &format!(" {yaw}:{n}");
        }
        println!("{} yaw{line}", path.file_name().unwrap().to_string_lossy());
        let mut line = String::new();
        for pitch in [-80.0f32, -40.0, 0.0, 40.0, 80.0] {
            let n = model.pose(&PoseInput { pitch, on_ground: true, time_ms: 5000, ..Default::default() }).len();
            line += &format!(" {pitch}:{n}");
        }
        println!("{} pitch{line}", path.file_name().unwrap().to_string_lossy());
    }
}

/// Prints each model's texture sheets, original and as sent (`CPM_SHEETS_IN` = folder of
/// `.cpmmodel` files).
#[test]
#[ignore]
fn sheets_report() {
    let Ok(dir) = std::env::var("CPM_SHEETS_IN") else { return };
    for e in std::fs::read_dir(dir).unwrap() {
        let path = e.unwrap().path();
        let bytes = std::fs::read(&path).unwrap();
        let file = cpm_core::format::read_cpmmodel(&bytes).unwrap();
        let d = &file.data;
        let desc = |t: &Option<cpm_core::format::RawTexture>| t.as_ref().map(|t| format!("{:?} {}B", t.declared, t.png.len()));
        if let (Ok(out), Some(t)) = (std::env::var("CPM_SHEETS_PNG"), &d.texture) {
            let name = path.file_stem().unwrap().to_string_lossy().to_string();
            std::fs::write(format!("{out}/{name}.png"), &t.png).unwrap();
            let (h, rgba) = cpm_core::png::decode(&t.png, 1 << 24).unwrap();
            std::fs::write(format!("{out}/{name}.rgba"), &rgba).unwrap();
            println!("decoded {}x{} {} bytes", h.width, h.height, rgba.len());
        }
        println!("{}: skin {:?} cape {:?} elytra {:?} keep_vanilla {:?} anim_tex {} roots {:?}", path.display(), desc(&d.texture), desc(&d.cape_texture), desc(&d.elytra_texture), d.keep_vanilla, d.anim_textures.len(), d.extra_roots);
    }
}

/// A link model (as a CPM player's export: the data is the link alone) is read with the page
/// the player saved: under its own name, or, while it is the one link waiting, under any name
/// (then renamed for the link). A page that isn't that model's data is refused.
#[test]
fn link_models_are_read_from_the_saved_page() {
    use cpm_core::format::{self, SkinType};
    let link = "git:someone/0123abcd";
    let link_file = cpm_core::link::link_model("Example", "", SkinType::Default, link);
    let data = format::data_block(&link_file).unwrap().to_vec();
    assert!(data.len() < 64, "a link model is tiny ({} bytes)", data.len());
    let raw = format::read_definition(&data).unwrap();
    assert_eq!(raw.link.as_deref(), Some(link));

    let dir = std::env::temp_dir().join(format!("cpm_links_test_{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let read = |target: &[u8]| {
        let target = target.to_vec();
        format::read_definition_resolving(&data, &|l| {
            if l == link { Ok(target.clone()) } else { Err(cpm_core::CpmError::NeedsLink(l.to_owned())) }
        })
    };
    let fits = |t: &[u8]| read(t).is_ok_and(|r| r.link.is_none());
    // Nothing saved yet; then a page that isn't a model.
    assert!(links::find(&dir, link, true, &fits).is_none());
    std::fs::write(dir.join("raw"), b"<html>404</html>").unwrap();
    assert!(links::find(&dir, link, true, &fits).is_none());
    // The page as the gist serves it (base64 of the package, a line break after), saved as "raw (1)".
    let page = cpm_core::link::gist_text(&file(&data_with_lock())).unwrap();
    std::fs::write(dir.join("raw (1)"), format!("{page}
")).unwrap();
    // Not the one link waiting: only its own name counts.
    assert!(links::find(&dir, link, false, &fits).is_none());
    let target = links::find(&dir, link, true, &fits).expect("the saved page");
    let named = dir.join(links::file_name(link).unwrap());
    assert!(named.is_file() && !dir.join("raw (1)").exists(), "renamed for the link");
    assert!(links::find(&dir, link, false, &fits).is_some(), "found by name from then on");
    let model = read(&target).unwrap();
    assert!(model.link.is_none() && model.texture.is_some() && !model.cubes.is_empty());
    // The creator's lock inside the linked data counts.
    assert_eq!(model.lock, Some(42));
    let _ = std::fs::remove_dir_all(&dir);
}

/// `data` with a UUID lock (42).
fn data_with_lock() -> Vec<u8> {
    let d = data();
    let raw_end = d.len() - 2 - 2; // before END (type, empty block) and the checksum
    let mut lock = Writer::new();
    lock.bytes(&42u64.to_be_bytes()).bytes(&0u64.to_be_bytes());
    let mut part = Writer::new();
    part.object_block(9, &lock).object_block(0, &Writer::new());
    let mut body = d[1..raw_end].to_vec();
    body.extend_from_slice(&part.into_bytes());
    checksummed(0x53, &body)
}

/// A real saved page (`$CPM_LINK_PAGE`) for link `$CPM_LINK`: read as the mod reads it.
#[test]
#[ignore]
fn real_link_page() {
    let (Ok(page), Ok(link)) = (std::env::var("CPM_LINK_PAGE"), std::env::var("CPM_LINK")) else { return };
    let file = cpm_core::link::link_model("x", "", cpm_core::format::SkinType::Default, &link);
    let mut data = cpm_core::format::data_block(&file).unwrap().to_vec();
    if std::env::var("CPM_LINK_DEF").is_ok() {
        // DEFINITION_LINK (4) in place of PACKAGE_LINK (20): same size; fix the checksum.
        let i = data.iter().position(|&b| b == 20).unwrap();
        data[i] = 4;
        let n = data.len();
        data = cpm_core::write::checksummed(0x53, &data[1..n - 2]);
    }
    println!("link model data: {} bytes", data.len());
    let target = links::decode(&std::fs::read(page).unwrap()).expect("decodes");
    let raw = cpm_core::format::read_definition_resolving(&data, &|_| Ok(target.clone())).expect("resolves");
    println!("cubes {} texture {:?} lock {:?} link {:?}", raw.cubes.len(), raw.texture.as_ref().map(|t| t.declared), raw.lock, raw.link);
    let model = cpm_core::LoadedModel::from_file(cpm_core::format::ModelFile { name: String::new(), desc: String::new(), data: raw, icon_png: Vec::new() }).expect("loads");
    println!("loaded: texture {:?} png {:?}", model.texture_px, model.png_px);
}
