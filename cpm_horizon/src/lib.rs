//! Customizable Player Models for Horizon (Nightly 2026-11-22), on the mod API alone.
//!
//! - Your model: put `.cpmmodel` files in `<game folder>/player_models/` and press the
//!   "next model" key (J) to cycle through them (and back to none). It is drawn on you in third
//!   person and sent to the server.
//! - Other players: on a server with the CPM plugin (Bukkit/Paper/Fabric/Forge), their models
//!   come over the `cpm_net` channels. Once some are loaded a notice says
//!   they show as soon as they load (the "auto_show" setting in Options > Mods, on by default);
//!   the "show models" key (K) hides and shows them for the session. With the setting off, a
//!   notice says "N CPM models ready - press [K]".
//!
//! How it draws: every model's texture is packed into the mod API's one runtime image
//! (`host.mod_image`, the `horizon/modimage` sprite), and each player's posed boxes are drawn
//! as quads on it in `render_player_pre`, which then cancels the game's own drawing of that
//! player: worn armour and elytra are drawn in the model's shape (the game's armour sprites),
//! held and head items at the model's hands and head, and the name tag over it. If the game won't
//! draw an armour sprite, the mod falls back to version 1 for the session: the vanilla body is
//! hidden and the game draws armour, items and the name tag. See `sheet.rs`.
//!
//! Credits: Customizable Player Models by tom5454 (MIT); the Rust model reader and posing
//! (`cpm-core`) by Scrapper1824 (MIT); port to the Horizon mod API by Zeropainter2386.

mod links;
mod menu;
#[allow(dead_code)] // the protocol helpers not used yet stay for the next steps
mod net;
mod send;
mod sheet;

use cpm_core::format::{self, ModelFile};
use cpm_core::glam::Mat4;
use cpm_core::{ArmorSlot, Equipment, Hand, ItemSlot, Limits, LoadedModel, PoseInput, UseKind};
use mod_api::{
    ClientHost, ClientTickPreEvent, Corner, EquipmentSlot, Flow, HumanoidPart, Identifier, ItemDisplayContext,
    ItemStack, KeyRegistration, Registrar,
    RegistrationContext, RenderFramePreEvent, RenderGuiPostEvent, RenderPlayerPreEvent, ServerboundPlayPacket, Text,
    TextureAtlasStitchedEvent,
};
use sheet::{Key, Quad, Worn, SHEET_PX};
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::{LazyLock, Mutex};
use std::time::{Duration, Instant};

const ID: &str = "cpm_horizon";
const KEY_SHOW: &str = "show_models";
/// The Options > Mods toggle: show other players' models as soon as they load (K still hides
/// and shows them for the session).
const SETTING_AUTO_SHOW: &str = "auto_show";
const KEY_NEXT: &str = "next_model";
const DEFAULT_SHOW: &str = "key.keyboard.k";
/// The gesture menu: the own model's poses, gestures and toggles (CPM's own default is G).
const KEY_MENU: &str = "gesture_menu";
const DEFAULT_MENU: &str = "key.keyboard.g";
const DEFAULT_NEXT: &str = "key.keyboard.j";

/// Limits on other players' models: texture images up to 1024 pixels a side (shrunk to fit the
/// sheet, [`sheet::shrink_to_fit`]), at most 2000 cubes.
const REMOTE_LIMITS: Limits = Limits { max_texture_px: 1024, max_cubes: 2000 };
/// Version 2 animates: walking and looking poses, the model's own animations, animated textures.
/// False draws static models in the default standing pose, as version 1 did.
const ANIMATE: bool = true;
/// Animated textures are ticked (and the sheet sent again) at most this often.
const ANIM_STEP: Duration = Duration::from_millis(100);

/// The local player's chosen model.
struct Own {
    name: String,
    model: LoadedModel,
    /// What the server is sent: the file's data block, or a copy with smaller textures when it
    /// is too big to send. None for a model too big to send at all.
    data: Option<Vec<u8>>,
    /// Said in chat when it's chosen: how it goes to the others, if not as it is.
    note: Option<String>,
}

/// Whether model data `d` fits in one `set_skin` payload to the server.
fn sendable(d: &[u8]) -> bool {
    net::set_skin(Some(d)).1.len() <= SERVERBOUND_LIMIT
}

/// Another player's model, from the server.
struct RemoteModel {
    version: u64,
    model: Option<LoadedModel>,
    /// The player its creator locked it to (CPM's UUID lock), if any.
    lock: Option<u128>,
    /// A link model whose page isn't saved yet: its link.
    link: Option<String>,
}

/// Why another player's model can't be drawn.
enum Unloaded {
    /// A link model, its page not saved in the links folder yet.
    Link(String),
    Other(String),
}

/// Link models waiting for their page are looked for this often.
const LINK_SCAN: Duration = Duration::from_secs(2);

#[derive(Default)]
struct Sheet {
    /// [`SHEET_PX`] wide, `height` rows.
    rgba: Vec<u8>,
    height: u32,
    places: HashMap<Key, [u32; 2]>,
    /// The layout must be made again (a model came, went or changed).
    stale: bool,
    /// The pixels must be sent again (changed, or the atlas was rebuilt).
    upload: bool,
}

#[derive(Default)]
struct State {
    /// The world is open and the first tick ran (the selection was read).
    started: bool,
    dir: Option<PathBuf>,
    own: Option<Own>,
    own_file: Option<String>,
    net: net::Client,
    remote: HashMap<i32, RemoteModel>,
    /// The player chose to see the other players' models (the K key), this session.
    show: bool,
    /// How many ready models the last notice counted (a new notice only for more).
    announced: usize,
    /// The ready models' count, for the HUD notice.
    ready: usize,
    /// The local player's UUID.
    me: u128,
    /// The players a UUID-locked model was found on, by entity id: the lock is theirs.
    wearers: HashMap<i32, u128>,
    /// `minecraft:register` was sent for this connection.
    registered: bool,
    sheet: Sheet,
    last_anim: Option<Instant>,
    chat: Vec<String>,
    /// The game would not draw an armour or elytra sprite on a model: from then on (this
    /// session) armour, items and name tags are left to the game, drawn as in version 1.
    vanilla_layers: bool,
    /// Each drawn player's movement, measured from its position between frames.
    motion: HashMap<u32, Motion>,
    /// Each player's hands as the game last posed them (`get_arm_pose`, once a tick).
    arms: HashMap<u32, Arms>,
    /// When the local player's arm swing began (the attack key acted).
    swing: Option<Instant>,
    /// When the links folder was last looked in for waiting link models.
    link_scan: Option<Instant>,
    /// Link models to tell the player about (entity id, link), once each link a session.
    link_notes: Vec<(i32, String)>,
    link_noted: std::collections::HashSet<String>,
    /// Players' names by entity id, as they were last drawn (for the link notices).
    names: HashMap<u32, String>,
    /// Entities whose locked model was logged as not theirs (once each).
    lock_logged: std::collections::HashSet<i32>,
    /// Players' sizes (`minecraft:scale`) by entity id, as last read.
    scales: HashMap<u32, f32>,
    /// The gesture menu's page, and whether its Done button asked for it to close.
    menu_page: usize,
    menu_close: bool,
    /// The gesture data last sent to the server (None: send it again).
    gesture_sent: Option<Vec<u8>>,
}

/// A player's hands as the game posed them on its last tick: which is the main arm, what is
/// being used and for how long, and whether a loaded crossbow is held up.
#[derive(Clone, Copy)]
struct Arms {
    at: Instant,
    left_handed: bool,
    using: Option<(Hand, UseKind)>,
    ticks: i32,
    crossbow_charged: [bool; 2],
}

/// The use and crossbow state is that of the last tick, and is asked only while a hand holds
/// something: older than this, the hands were emptied.
const ARMS_FRESH: Duration = Duration::from_millis(250);
/// A swing lasts 6 ticks (without haste or mining fatigue), as `LivingEntity.getCurrentSwingDuration`.
const SWING: Duration = Duration::from_millis(300);
/// A held attack key restarts the swing once it is half done (`LivingEntity.swing`).
const SWING_RESTART: Duration = Duration::from_millis(150);
/// A bow is fully drawn after 20 ticks (CPM's `bowPullback`); a crossbow charges in 25 (no
/// Quick Charge: the enchantment isn't read).
const BOW_TICKS: f32 = 20.0;
const CROSSBOW_TICKS: f32 = 25.0;

/// The model's use pose for the game's use animation.
fn use_kind(a: mod_api::UseAnimation) -> Option<UseKind> {
    use mod_api::UseAnimation as A;
    Some(match a {
        A::Eat | A::Drink => UseKind::Eat,
        A::Block => UseKind::Block,
        A::Bow => UseKind::Bow,
        A::Trident => UseKind::Trident,
        A::Crossbow => UseKind::Crossbow,
        A::Spyglass => UseKind::Spyglass,
        A::TootHorn => UseKind::Horn,
        A::Brush => UseKind::Brush,
        A::Spear => UseKind::Spear,
        _ => return None,
    })
}

fn hand(h: mod_api::Hand) -> Hand {
    match h {
        mod_api::Hand::Main => Hand::Main,
        _ => Hand::Off,
    }
}

impl Arms {
    /// Sets `input`'s main arm, item use (with its pull) and loaded crossbows.
    fn apply(&self, input: &mut PoseInput) {
        input.left_handed = self.left_handed;
        let age = self.at.elapsed();
        if age > ARMS_FRESH {
            return;
        }
        input.crossbow_charged = self.crossbow_charged;
        if let Some((h, kind)) = self.using {
            // Between ticks the use goes on: add the part of a tick since.
            let ticks = self.ticks as f32 + (age.as_secs_f32() * 20.0).min(1.0);
            let pull = match kind {
                UseKind::Bow => (ticks / BOW_TICKS).clamp(0.0, 1.0),
                UseKind::Crossbow => (ticks / CROSSBOW_TICKS).clamp(0.0, 1.0),
                _ => 0.0,
            };
            input.using = Some((h, kind, pull));
        }
    }
}

/// A player's measured speed (blocks a second): the client can't read other players'
/// sprinting or velocity, so the mod times their moves itself.
#[derive(Clone, Copy)]
struct Motion {
    at: [f64; 3],
    time: Instant,
    horizontal: f32,
    vertical: f32,
}

/// The measured speeds are updated at most this often (a few ticks, so a tick's step and a
/// frame's lerp even out).
const MOTION_STEP: Duration = Duration::from_millis(100);

impl State {
    /// `id`'s speed (horizontal, vertical; blocks a second) as of position `at` now.
    fn motion(&mut self, id: u32, at: [f64; 3]) -> (f32, f32) {
        let now = Instant::now();
        let m = self.motion.entry(id).or_insert(Motion { at, time: now, horizontal: 0.0, vertical: 0.0 });
        let dt = now.duration_since(m.time);
        if dt >= MOTION_STEP {
            let secs = dt.as_secs_f64();
            let (dx, dy, dz) = (at[0] - m.at[0], at[1] - m.at[1], at[2] - m.at[2]);
            let h = ((dx * dx + dz * dz).sqrt() / secs) as f32;
            let v = (dy / secs) as f32;
            // A long gap (out of view, a teleport) starts over instead of averaging in.
            let fresh = dt > Duration::from_secs(1) || h > 100.0;
            m.horizontal = if fresh { 0.0 } else { (m.horizontal + h) / 2.0 };
            m.vertical = if fresh { 0.0 } else { (m.vertical + v) / 2.0 };
            m.at = at;
            m.time = now;
        }
        (m.horizontal, m.vertical)
    }
}

static STATE: LazyLock<Mutex<State>> = LazyLock::new(|| Mutex::new(State::default()));
static START: LazyLock<Instant> = LazyLock::new(Instant::now);

fn state() -> std::sync::MutexGuard<'static, State> {
    STATE.lock().unwrap_or_else(|e| e.into_inner())
}

fn time_ms() -> u64 {
    START.elapsed().as_millis() as u64
}

// ---- Files ---------------------------------------------------------------------------------

fn models_dir(instance: &Path) -> PathBuf {
    instance.join("player_models")
}

fn selection_file(instance: &Path) -> PathBuf {
    instance.join("config").join(ID).join("selected.txt")
}

/// The `.cpmmodel` file names in `dir`, sorted.
fn list_models(dir: &Path) -> Vec<String> {
    let mut names: Vec<String> = std::fs::read_dir(dir)
        .into_iter()
        .flatten()
        .flatten()
        .filter_map(|e| e.file_name().into_string().ok())
        .filter(|n| n.to_ascii_lowercase().ends_with(".cpmmodel"))
        .collect();
    names.sort();
    names
}

/// Loads `name` from the models folder.
fn load_own(dir: &Path, name: &str, me: u128) -> Result<Own, String> {
    let bytes = std::fs::read(dir.join(name)).map_err(|e| format!("cannot read {name}: {e}"))?;
    let file = format::read_cpmmodel(&bytes).map_err(|e| format!("{name}: {e}"))?;
    let mut model = LoadedModel::from_file(file).map_err(|e| format!("{name}: {e}"))?;
    if !sheet::drawable(&model) {
        return Err(format!("{name} uses your own skin as its texture, which this version cannot draw yet"));
    }
    if sheet::shrink_to_fit(&mut model, sheet::MAX_OWN_PART_PX) == 0 {
        return Err(format!("{name}: its textures are too big"));
    }
    let data = format::data_block(&bytes).ok().filter(|d| d.len() <= net::MAX_MODEL_BYTES);
    // The creator's UUID lock: the model is only for the player it was exported for.
    if let Some(lock) = data.as_deref().and_then(format::uuid_lock)
        && lock != me
    {
        return Err(format!(
            "{name} is locked by its creator to another account ({}); yours is {}",
            uuid_text(lock),
            uuid_text(me)
        ));
    }
    let (data, note) = match data {
        None => (None, None),
        Some(d) => match send::fit(&d, &sendable) {
            send::Fit::AsIs => (Some(d), None),
            send::Fit::Copy { data: copy, shrink, cape_hidden } => {
                log(&format!(
                    "{name}: sending a copy ({} bytes, from {}): textures 1/{shrink} size{}",
                    copy.len(),
                    d.len(),
                    if cape_hidden { ", empty cape part hidden" } else { "" }
                ));
                let note = (shrink > 1).then(|| {
                    format!(
                        "others see it with its texture at 1/{shrink} size ({} KB is over the 32 KB the server may be sent); you see it in full",
                        d.len().div_ceil(1024)
                    )
                });
                (Some(copy), note)
            }
            send::Fit::TooBig(n) => {
                log(&format!("{name}: {} bytes, still {n} with textures 1/{}: too big to send", d.len(), send::MAX_SHRINK));
                (None, Some("too big to send to the server even with a smaller texture: only you see it".to_owned()))
            }
        },
    };
    Ok(Own { name: name.trim_end_matches(".cpmmodel").to_owned(), model, data, note })
}

/// A model the server sent (its data block), with its UUID lock, or why it can't be drawn. A
/// link model is read with its page from the links folder of `models` (`only`: it's the one
/// link waiting, so a page saved under another name may be its).
fn load_remote(data: &[u8], models: Option<&Path>, only: bool) -> Result<(LoadedModel, Option<u128>), Unloaded> {
    let other = |e: cpm_core::CpmError| Unloaded::Other(e.to_string());
    let mut raw = format::read_definition(data).map_err(other)?;
    if let Some(link) = raw.link.clone() {
        if links::url(&link).is_none() {
            return Err(Unloaded::Other(format!("a link model ({link}) on a host CPM doesn't use")));
        }
        let Some(dir) = models.map(links::dir) else { return Err(Unloaded::Link(link)) };
        let read = |target: &[u8]| {
            let target = target.to_vec();
            format::read_definition_resolving(data, &|l| {
                if l == link { Ok(target.clone()) } else { Err(cpm_core::CpmError::NeedsLink(l.to_owned())) }
            })
        };
        let fits = |target: &[u8]| read(target).is_ok_and(|r| r.link.is_none());
        let Some(target) = links::find(&dir, &link, only, &fits) else { return Err(Unloaded::Link(link)) };
        raw = read(&target).map_err(other)?;
        log(&format!("read the link model {link} from {}", dir.display()));
    }
    let lock = raw.lock;
    let file = ModelFile { name: String::new(), desc: String::new(), data: raw, icon_png: Vec::new() };
    let mut model = LoadedModel::from_file_limited(file, &REMOTE_LIMITS).map_err(other)?;
    if !sheet::drawable(&model) || sheet::shrink_to_fit(&mut model, sheet::MAX_PART_PX) == 0 {
        return Err(Unloaded::Other("its textures are too big to draw".to_owned()));
    }
    Ok((model, lock))
}

/// The chat notice for a link model: whose it is, a link to its page (the game asks before it
/// opens it), and where to save the page.
fn link_notice(name: &str, link: &str, dir: &Path) -> Text {
    let (Some(url), Some(file)) = (links::url(link), links::file_name(link)) else {
        return Text::literal(format!("[CPM] {name}'s model is a link model ({link}) this mod can't use."));
    };
    let styled = |text: &str, click: mod_api::text::TextClick, hover: &str| {
        let mut style = mod_api::text::TextStyle::default();
        style.color = Some("aqua".to_owned());
        style.underlined = Some(true);
        style.click = Some(click);
        // Through a fn value: the Nightly fit scan reads `TextHover::Text(…)` as a literal of
        // the struct `Text`, which would keep the package off the next Nightlies.
        let hover_text: fn(Box<Text>) -> mod_api::text::TextHover = mod_api::text::TextHover::Text;
        style.hover = Some(hover_text(Box::new(Text::literal(hover))));
        Text::literal(text).with_style(style)
    };
    Text::literal(format!("[CPM] {name}'s model is stored on the web, and this mod can't download it. To see it: "))
        .append(styled("[open its page]", mod_api::text::TextClick::OpenUrl(url.clone()), &url))
        .append(Text::literal(", save it (Ctrl+S) into "))
        .append(styled("[the links folder]", mod_api::text::TextClick::CopyToClipboard(dir.display().to_string()), "Copy the folder's path"))
        .append(Text::literal(" as "))
        .append(styled(&file, mod_api::text::TextClick::CopyToClipboard(file.clone()), "Copy the file name"))
        .append(Text::literal(". It shows within a few seconds, and from then on."))
}

// ---- State -----------------------------------------------------------------------------------

impl State {
    fn say(&mut self, line: impl Into<String>) {
        self.chat.push(line.into());
    }

    fn own_data(&self) -> Option<Vec<u8>> {
        self.own.as_ref().and_then(|o| o.data.clone())
    }

    /// The first tick in a world: read the folder and the saved choice.
    fn start(&mut self, instance: &Path) {
        self.started = true;
        log(&format!("local player {}", uuid_text(self.me)));
        let dir = models_dir(instance);
        let _ = std::fs::create_dir_all(&dir);
        let chosen = std::fs::read_to_string(selection_file(instance)).ok().map(|s| s.trim().to_owned());
        if let Some(name) = chosen.filter(|n| !n.is_empty()) {
            match load_own(&dir, &name, self.me) {
                Ok(own) => {
                    if let Some(note) = &own.note {
                        self.say(format!("[CPM] Model: {} ({note})", own.name));
                    }
                    self.own = Some(own);
                    self.own_file = Some(name);
                }
                Err(e) => self.say(format!("[CPM] {e}")),
            }
        }
        self.dir = Some(dir);
        self.sheet.stale = true;
    }

    /// Left the world: forget the connection and the other players' models.
    fn stop(&mut self) {
        self.started = false;
        self.net.reset();
        self.remote.clear();
        self.show = false;
        self.announced = 0;
        self.ready = 0;
        self.registered = false;
        self.motion.clear();
        self.arms.clear();
        self.link_notes.clear();
        self.link_noted.clear();
        self.names.clear();
        self.lock_logged.clear();
        self.scales.clear();
        self.gesture_sent = None;
        self.menu_page = 0;
        self.swing = None;
        self.sheet.stale = true;
    }

    /// Gestures, each tick: the own model's one-shot gesture ends when it has played (CPM's
    /// auto-reset), its gesture data goes to the server when it changed (on a server that takes
    /// gestures), and the other players' gesture data, as the server relays it, plays on their
    /// models.
    fn sync_gestures(&mut self, own_id: i32) {
        let now = time_ms();
        if let Some(o) = self.own.as_mut() {
            o.model.engine.auto_reset_gesture(now);
            let data = o.model.engine.sync_data();
            let takes = self.net.cpm_server && self.net.caps.iter().any(|c| c == "gestures") && o.data.is_some();
            if takes && self.gesture_sent.as_ref() != Some(&data) && data.len() <= 256 {
                self.net.outbox.push(net::gesture(&data));
                self.gesture_sent = Some(data);
            }
        }
        for (id, data) in &self.net.gestures {
            if *id == own_id {
                continue;
            }
            if let Some(model) = self.remote.get_mut(id).and_then(|m| m.model.as_mut()) {
                model.engine.apply_sync_data(data, now);
            }
        }
    }

    /// The next model in the folder (after the last one: none).
    fn next_model(&mut self, instance: &Path) {
        let Some(dir) = self.dir.clone() else { return };
        let names = list_models(&dir);
        if names.is_empty() {
            self.say(format!("[CPM] No models: put .cpmmodel files in {}", dir.display()));
            return;
        }
        let mut at = match &self.own_file {
            Some(cur) => names.iter().position(|n| n == cur).map_or(0, |i| i + 1),
            None => 0,
        };
        // Skip models that do not load, but say why.
        loop {
            if at >= names.len() {
                self.own = None;
                self.own_file = None;
                self.say("[CPM] Model: none (vanilla)");
                break;
            }
            match load_own(&dir, &names[at], self.me) {
                Ok(own) => {
                    let line = match &own.note {
                        Some(note) => format!("[CPM] Model: {} ({note})", own.name),
                        None if own.data.is_none() => format!("[CPM] Model: {} (too big to send: only you see it)", own.name),
                        None => format!("[CPM] Model: {}", own.name),
                    };
                    self.own = Some(own);
                    self.own_file = Some(names[at].clone());
                    self.say(line);
                    break;
                }
                Err(e) => {
                    self.say(format!("[CPM] {e}"));
                    at += 1;
                }
            }
        }
        let path = selection_file(instance);
        if let Some(parent) = path.parent() {
            let _ = std::fs::create_dir_all(parent);
        }
        let _ = std::fs::write(path, self.own_file.clone().unwrap_or_default());
        let data = self.own_data();
        self.net.send_model(data.as_deref());
        self.gesture_sent = None;
        self.sheet.stale = true;
    }

    /// Loads models the server sent that are new or changed; drops ones it took back.
    fn sync_remote(&mut self, own_id: Option<i32>) {
        let mut changed = false;
        self.remote.retain(|id, _| {
            let keep = self_has(&self.net, *id);
            changed |= !keep;
            keep
        });
        // Link models waiting for their page: looked for again every few seconds.
        let waiting = self.remote.values().filter(|m| m.link.is_some()).count();
        let scan = waiting > 0 && self.link_scan.is_none_or(|t| t.elapsed() >= LINK_SCAN);
        if scan {
            self.link_scan = Some(Instant::now());
        }
        let models = self.dir.clone();
        for (id, r) in &self.net.models {
            if Some(*id) == own_id {
                continue;
            }
            if self.remote.get(id).is_some_and(|m| m.version == r.version && (m.link.is_none() || !scan)) {
                continue;
            }
            let was_waiting = self.remote.get(id).is_some_and(|m| m.version == r.version && m.link.is_some());
            let (model, lock, link) = match load_remote(&r.data, models.as_deref(), waiting <= 1) {
                Ok((m, lock)) => (Some(m), lock, None),
                Err(Unloaded::Link(link)) => {
                    if !was_waiting {
                        log(&format!("entity {id}'s model ({} bytes) is a link model ({link}): waiting for its page in the links folder", r.data.len()));
                        if self.link_noted.insert(link.clone()) {
                            self.link_notes.push((*id, link.clone()));
                        }
                    }
                    (None, None, Some(link))
                }
                Err(Unloaded::Other(why)) => {
                    log(&format!("entity {id}'s model ({} bytes) won't show: {why}", r.data.len()));
                    (None, format::uuid_lock(&r.data), None)
                }
            };
            if was_waiting && model.is_none() {
                continue;
            }
            self.remote.insert(*id, RemoteModel { version: r.version, model, lock, link });
            changed = true;
        }
        // A UUID-locked model shows only on the player it is locked to (or to that player).
        let allowed: usize = self.remote.iter().filter(|(id, m)| m.model.is_some() && self.allowed(**id)).count();
        if changed || allowed != self.ready {
            self.sheet.stale = true;
        }
        self.ready = allowed;
    }

    /// Whether entity `id`'s model may be drawn: it has no UUID lock, or the lock is that
    /// player's (or this player's own), as CPM's `ModelPartUUIDLockout.apply` decides.
    fn allowed(&self, id: i32) -> bool {
        match self.remote.get(&id).and_then(|m| m.lock) {
            None => true,
            Some(lock) => lock == self.me || self.wearers.get(&id) == Some(&lock),
        }
    }

    /// Makes the sheet again: the own model, and the others' when shown.
    fn layout(&mut self) {
        let mut parts: Vec<(Key, [u32; 2])> = Vec::new();
        if let Some(o) = &self.own {
            parts.push((Key::Own, sheet::model_composite(&o.model).size));
        }
        if self.show {
            for (id, m) in &self.remote {
                if let Some(model) = &m.model
                    && self.allowed(*id)
                {
                    parts.push((Key::Entity(*id), sheet::model_composite(model).size));
                }
            }
        }
        sheet::pack_order(&mut parts);
        let (placed, height) = sheet::pack(&parts);
        let mut rgba = vec![0u8; (SHEET_PX * height.max(1) * 4) as usize];
        let mut places = HashMap::new();
        for (key, at) in placed {
            let model = match key {
                Key::Own => self.own.as_ref().map(|o| &o.model),
                Key::Entity(id) => self.remote.get(&id).and_then(|m| m.model.as_ref()),
            };
            if let Some(model) = model
                && sheet::put_model(&mut rgba, height, model, at)
            {
                places.insert(key, at);
            }
        }
        self.sheet = Sheet { rgba, height: height.max(1), places, stale: false, upload: true };
    }

    /// Runs the animated textures; a model whose pixels changed is written into the sheet again.
    fn tick_textures(&mut self) {
        if !ANIMATE {
            return;
        }
        let now = Instant::now();
        if self.last_anim.is_some_and(|t| now.duration_since(t) < ANIM_STEP) {
            return;
        }
        self.last_anim = Some(now);
        let t = time_ms();
        let State { own, remote, sheet: s, .. } = self;
        let height = s.height;
        let mut changed = false;
        if let (Some(o), Some(at)) = (own.as_mut(), s.places.get(&Key::Own))
            && o.model.tick_textures(t)
        {
            changed |= sheet::put_model(&mut s.rgba, height, &o.model, *at);
        }
        for (id, m) in remote.iter_mut() {
            if let (Some(model), Some(at)) = (m.model.as_mut(), s.places.get(&Key::Entity(*id)))
                && model.tick_textures(t)
            {
                changed |= sheet::put_model(&mut s.rgba, height, model, *at);
            }
        }
        s.upload |= changed;
    }
}

fn self_has(net: &net::Client, id: i32) -> bool {
    net.models.contains_key(&id)
}

// ---- Drawing ---------------------------------------------------------------------------------

/// What a player wears and holds, as the model draws it.
struct Gear {
    equipment: Equipment,
    worn: Worn,
    /// Main hand, off hand, head.
    stacks: [Option<ItemStack>; 3],
}

/// A dyed item's colour (`minecraft:dyed_color`: an int, or `{rgb: int}`).
fn dyed_color(stack: &ItemStack) -> Option<u32> {
    let nbt = stack.components()?.as_nbt();
    let (_, tag) = nbt.iter().find(|(k, _)| k.to_string_lossy() == "minecraft:dyed_color")?;
    match tag {
        mod_api::Tag::Int(c) => Some(*c as u32),
        mod_api::Tag::Compound(c) => c.iter().find_map(|(k, v)| match v {
            mod_api::Tag::Int(c) if k.to_string_lossy() == "rgb" => Some(*c as u32),
            _ => None,
        }),
        _ => None,
    }
}

/// The player's worn armour, elytra and held items. With `layers` false (the game draws them)
/// nothing is read: the model draws as version 1 did.
fn gear(host: &dyn ClientHost, id: u32, layers: bool) -> Gear {
    let mut g = Gear { equipment: Equipment::default(), worn: Worn::default(), stacks: [None, None, None] };
    if !layers {
        return g;
    }
    let h: &dyn mod_api::Host = host;
    let Some(l) = host.entity(id).and_then(|e| host.living(e)) else { return g };
    let item = |slot| l.equipment(h, slot).filter(|s: &ItemStack| s.count() > 0);
    let id_of = |s: &ItemStack| s.item().id(h);
    for (slot, armor) in [
        (EquipmentSlot::Head, ArmorSlot::Helmet),
        (EquipmentSlot::Chest, ArmorSlot::Chestplate),
        (EquipmentSlot::Legs, ArmorSlot::Leggings),
        (EquipmentSlot::Feet, ArmorSlot::Boots),
    ] {
        let Some(stack) = item(slot) else { continue };
        let name = id_of(&stack);
        let layers = sheet::armor_layers(&name, armor, dyed_color(&stack));
        let on = !layers.is_empty();
        g.worn.armor[sheet::slot_index(armor)] = layers;
        match armor {
            ArmorSlot::Helmet => {
                g.equipment.head = on;
                g.equipment.skull = name.ends_with("_head") || name.ends_with("_skull");
                if !on {
                    g.stacks[2] = Some(stack);
                }
            }
            ArmorSlot::Chestplate => {
                g.equipment.chest = on;
                g.equipment.chest_humanoid = on;
                if name == "minecraft:elytra" {
                    g.equipment.elytra = true;
                    g.equipment.chest_has_wings = true;
                    g.worn.elytra = Some(sheet::ELYTRA_SPRITE.to_owned());
                }
            }
            ArmorSlot::Leggings => g.equipment.legs = on,
            ArmorSlot::Boots => g.equipment.feet = on,
        }
    }
    g.stacks[0] = item(EquipmentSlot::MainHand);
    g.stacks[1] = item(EquipmentSlot::OffHand);
    g
}

/// The pose input for the player being drawn: what it wears and holds, and (once animation is
/// on) its render state plus what the client knows of it (sneaking, gliding, sleeping, riding,
/// invisible).
fn pose_input(host: &dyn ClientHost, p: &mod_api::MobRender<'_>, local: bool, gear: &Gear) -> PoseInput {
    let worn = PoseInput {
        equipment: gear.equipment,
        holding: [gear.stacks[0].is_some(), gear.stacks[1].is_some()],
        ..Default::default()
    };
    if !ANIMATE {
        // Version 1: static models, in the default standing pose.
        return worn;
    }
    let mut input = PoseInput {
        time_ms: time_ms(),
        walk_position: p.walk_position,
        walk_speed: p.walk_speed,
        head_yaw: p.head_yaw,
        pitch: p.pitch,
        age: p.age,
        hurt: p.hurt_time > 0,
        on_ground: p.on_ground,
        dying: p.death_time > 0,
        ..worn
    };
    {
        let s = state();
        if let Some(arms) = s.arms.get(&p.id) {
            arms.apply(&mut input);
        }
        // The swing: only the local player's is known (the game tells mods of no one else's).
        if local
            && let Some(start) = s.swing
            && start.elapsed() < SWING
        {
            input.attack = Some((Hand::Main, start.elapsed().as_secs_f32() / SWING.as_secs_f32()));
        }
    }
    // What the client knows of another player is little: several reads (sprinting, pose, fire)
    // answer only on a server, so they are worked out from what it has.
    let h: &dyn mod_api::Host = host;
    if let Some(e) = host.entity(p.id) {
        input.sneaking = e.is_shift_key_down(h).unwrap_or(false);
        // `is_passenger` answers only on a server; `vehicle` reads the server's passenger
        // packets (or the local player's own ride) on a client too.
        input.riding = e.vehicle(h).is_some();
        input.invisible = e.is_invisible(h).unwrap_or(false);
        if let Some(at) = e.position(h) {
            let (horizontal, vertical) = state().motion(p.id, at);
            // A walk is 4.3 blocks a second, a sprint 5.6 (sprint-jumping more), sneaking 1.3.
            input.sprinting = horizontal > 5.0 && !input.sneaking;
            input.climbing = vertical.abs() > 1.0;
            // FALLING is a fall of over 4 blocks: by then one falls at about 15 blocks a second.
            input.falling = !p.on_ground && vertical < -12.0;
        }
        if let Some(l) = host.living(e) {
            input.fall_flying = l.is_gliding(h).unwrap_or(false);
            input.sleeping = l.is_sleeping(h).unwrap_or(false);
            input.on_ladder = l.is_climbing(h).unwrap_or(false);
            if let (Some(hp), Some(max)) = (l.health(h), l.max_health(h))
                && max > 0.0
            {
                input.health = Some((hp / max).clamp(0.0, 1.0));
            }
        }
    }
    input
}

/// The player's size: `minecraft:scale`, as the client knows it. Another player's comes from
/// the box the client keeps for them (0.6 blocks wide at scale 1, in every pose but sleeping
/// and dying): on a client the living reads (attributes, dimensions) answer only for the local
/// player, whose size comes from its standing dimensions. A sleeping or dying player's box is
/// fixed, so the size from before is kept.
fn player_scale(host: &dyn ClientHost, id: u32, local: bool, fixed_box: bool) -> f32 {
    let mut read = None;
    if !fixed_box && let Some(e) = host.entity(id) {
        let h: &dyn mod_api::Host = host;
        read = if local {
            host.living(e).and_then(|l| l.dimensions_for_pose(h, mod_api::Pose::Standing)).map(|d| d[1] / 1.8)
        } else {
            e.bounding_box(h).map(|[lo, hi]| (hi[0] - lo[0]) / 0.6)
        }
        .map(|v| v as f32)
        .filter(|v| v.is_finite() && *v > 0.0)
        .map(|v| v.clamp(1.0 / 16.0, 16.0));
    }
    let mut s = state();
    if let Some(v) = read {
        let old = s.scales.insert(id, v);
        if old.is_none_or(|o| (o - v).abs() > 0.01) {
            log(&format!("entity {id}{} is drawn at scale {v:.3}", if local { " (me)" } else { "" }));
        }
    }
    s.scales.get(&id).copied().unwrap_or(1.0)
}

/// The camera's position in the player's draw frame (feet origin, turned with the body: +z the
/// way it faces, +x its left), for sorting faces back to front.
fn eye_in_frame(host: &dyn ClientHost, p: &mod_api::MobRender<'_>) -> Option<[f32; 3]> {
    let cam = host.camera()?;
    let feet = host.entity(p.id)?.position(host as &dyn mod_api::Host)?;
    let d = [cam.position[0] - feet[0], cam.position[1] - feet[1], cam.position[2] - feet[2]];
    let yaw = (p.body_yaw as f64).to_radians();
    let (s, c) = yaw.sin_cos();
    // Facing (+z): (-sin, 0, cos); left (+x): (cos, 0, sin).
    let x = d[0] * c + d[2] * s;
    let z = -d[0] * s + d[2] * c;
    Some([x as f32, d[1] as f32, z as f32])
}

/// Draws `quads`; false when the game refused one of the extra sprites (armour, elytra).
fn draw_quads(draw: &mut dyn mod_api::BlockEntityDrawContext, quads: &[Quad], sprites: &[String]) -> bool {
    let light = draw.light();
    let mut all = true;
    for q in quads {
        if q.glow {
            draw.set_light(sheet::FULL_BRIGHT);
        }
        let drew = draw.quad(&sprites[q.sprite], q.corners, q.uv, q.tint);
        all &= drew || q.sprite == 0;
        if q.glow {
            draw.set_light(light);
        }
    }
    all
}

/// Applies `m` (rotation, scale and translation, as an item anchor is) to the draw's pose.
fn apply(draw: &mut dyn mod_api::BlockEntityDrawContext, m: Mat4) {
    let (scale, q, t) = m.to_scale_rotation_translation();
    draw.translate(t.to_array());
    let (w, v) = if q.w < 0.0 { (-q.w, [-q.x, -q.y, -q.z]) } else { (q.w, [q.x, q.y, q.z]) };
    let sin = (1.0 - w * w).max(0.0).sqrt();
    if sin > 1e-6 {
        let deg = (2.0 * w.clamp(-1.0, 1.0).acos()).to_degrees();
        draw.rotate_about([v[0] / sin, v[1] / sin, v[2] / sin], deg, [0.0; 3]);
    }
    draw.scale(scale.to_array());
}

const X: [f32; 3] = [1.0, 0.0, 0.0];
const Y: [f32; 3] = [0.0, 1.0, 0.0];

/// The held and head items at the model's anchors, placed after them as vanilla's
/// `ItemInHandLayer` and `CustomHeadLayer` place them.
fn draw_items(draw: &mut dyn mod_api::BlockEntityDrawContext, items: &[cpm_core::ItemAnchor], gear: &Gear) {
    for a in items {
        let (stack, display) = match a.slot {
            ItemSlot::MainHand | ItemSlot::OffHand => {
                // The anchor's own side says which arm; which stack is the hand's.
                let i = if a.slot == ItemSlot::MainHand { 0 } else { 1 };
                let display =
                    if a.left { ItemDisplayContext::ThirdPersonLeftHand } else { ItemDisplayContext::ThirdPersonRightHand };
                (&gear.stacks[i], display)
            }
            ItemSlot::Head => (&gear.stacks[2], ItemDisplayContext::Head),
        };
        let Some(stack) = stack else { continue };
        draw.push();
        apply(draw, a.transform);
        if a.slot == ItemSlot::Head {
            draw.translate([0.0, -0.25, 0.0]);
            draw.rotate_about(Y, 180.0, [0.0; 3]);
            draw.scale([0.625, -0.625, -0.625]);
        } else {
            draw.rotate_about(X, -90.0, [0.0; 3]);
            draw.rotate_about(Y, 180.0, [0.0; 3]);
            draw.translate([if a.left { -1.0 } else { 1.0 } / 16.0, 0.125, -0.625]);
        }
        draw.item(stack, display, None, 0);
        draw.pop();
    }
}

/// A name tag over the player, turned to the camera at `eye` (the draw frame), as vanilla
/// draws one: 0.5 blocks over its head, 0.025 blocks a font pixel. Within 64 blocks.
fn draw_name(draw: &mut dyn mod_api::BlockEntityDrawContext, name: &str, eye: [f32; 3], sneaking: bool, scale: f32) {
    // Vanilla's name tag attachment is at the top of the (scaled) box.
    let at = [0.0, if sneaking { 1.5 } else { 1.8 } * scale + 0.5, 0.0];
    let d = [eye[0] - at[0], eye[1] - at[1], eye[2] - at[2]];
    let flat = (d[0] * d[0] + d[2] * d[2]).sqrt();
    if flat * flat + d[1] * d[1] > 64.0 * 64.0 {
        return;
    }
    let text = Text::literal(name);
    let Ok(w) = draw.text_width(&text) else { return };
    draw.push();
    draw.translate(at);
    draw.rotate_about(Y, d[0].atan2(d[2]).to_degrees(), [0.0; 3]);
    draw.rotate_about(X, -d[1].atan2(flat).to_degrees(), [0.0; 3]);
    draw.scale([0.025, -0.025, 0.025]);
    let color = if sneaking { 0xA0A0A0 } else { 0xFFFFFF };
    let _ = draw.text(&text, [-w / 2.0, 0.0], color, false, None);
    draw.pop();
}

// ---- Network -----------------------------------------------------------------------------------

/// `minecraft:custom_payload`'s serverbound body: the channel as a VarInt-prefixed string, then
/// the bytes.
fn custom_payload(channel: &str, data: &[u8]) -> Vec<u8> {
    let mut body = Vec::with_capacity(channel.len() + data.len() + 5);
    let mut n = channel.len() as u32;
    loop {
        let byte = (n & 0x7F) as u8;
        n >>= 7;
        if n == 0 {
            body.push(byte);
            break;
        }
        body.push(byte | 0x80);
    }
    body.extend_from_slice(channel.as_bytes());
    body.extend_from_slice(data);
    body
}

/// The most a payload sent to the server may hold (`ServerboundCustomPayloadPacket`): Horizon
/// refuses a bigger one.
const SERVERBOUND_LIMIT: usize = 32_767;

fn send(host: &mut dyn ClientHost, channel: &str, data: &[u8]) -> Result<(), String> {
    let id = Identifier::parse("minecraft:custom_payload").map_err(|e| format!("{e:?}"))?;
    host.send_packet(ServerboundPlayPacket::new(id, custom_payload(channel, data))).map_err(|e| format!("{e:?}"))
}

/// The key bound to a mapping, for the notice: `key.keyboard.k` as `K`.
fn key_label(host: &dyn ClientHost, name: &str, default: &str) -> String {
    let key = host.mod_key(ID, name).map_or_else(|| default.to_owned(), |(k, _)| k);
    if key == "key.keyboard.unknown" {
        return "(unbound)".into();
    }
    key.rsplit('.').next().unwrap_or(&key).to_uppercase()
}

/// `text` drawn centred across `rect` at height `y`.
fn centred(draw: &mut dyn mod_api::DrawContext, rect: [f32; 4], y: f32, text: &str, argb: u32) {
    let w = draw.text_width(text);
    draw.text(text, [rect[0] + ((rect[2] - w) / 2.0).floor(), y], argb, true);
}

/// `text`, cut with "..." to fit `width` GUI pixels.
fn fit(draw: &dyn mod_api::DrawContext, text: &str, width: f32) -> String {
    if draw.text_width(text) <= width {
        return text.to_owned();
    }
    let mut t: String = text.to_owned();
    while !t.is_empty() && draw.text_width(&format!("{t}...")) > width {
        t.pop();
    }
    format!("{t}...")
}

/// A UUID as text, `8-4-4-4-12` hex digits.
fn uuid_text(u: u128) -> String {
    let h = format!("{u:032x}");
    format!("{}-{}-{}-{}-{}", &h[..8], &h[8..12], &h[12..16], &h[16..20], &h[20..])
}

fn log(line: &str) {
    use std::io::Write;
    let path = std::env::temp_dir().join("cpm_horizon.log");
    if let Ok(mut f) = std::fs::OpenOptions::new().create(true).append(true).open(path) {
        let _ = writeln!(f, "{} {line}", time_ms());
    }
}

// ---- Hooks -----------------------------------------------------------------------------------

#[derive(Default)]
struct Mod;

#[mod_api::horizon_mod]
impl mod_api::Hooks for Mod {
    /// The two keys, on Options > Controls.
    fn register(&self, r: &mut dyn Registrar, cx: &RegistrationContext) {
        let _ = cx;
        for (name, default) in [(KEY_SHOW, DEFAULT_SHOW), (KEY_NEXT, DEFAULT_NEXT), (KEY_MENU, DEFAULT_MENU)] {
            r.register_key_mapping(
                KeyRegistration::new(name, default)
                    .label(&format!("cpm_horizon.key.{name}"))
                    .category("cpm_horizon.category"),
            );
        }
        let auto = mod_api::SettingSpec::toggle(SETTING_AUTO_SHOW, "cpm_horizon.setting.auto_show", true)
            .tooltip("cpm_horizon.setting.auto_show.tooltip");
        if let Err(e) = r.register_setting(auto) {
            log(&format!("the auto-show setting was refused: {e}"));
        }
    }

    /// The auto-show setting, changed in Options > Mods: takes effect at once.
    fn setting_changed(&self, host: &mut dyn ClientHost, event: &mut mod_api::SettingChangedEvent<'_>) {
        if event.key != SETTING_AUTO_SHOW {
            return;
        }
        let auto = host.setting_bool(SETTING_AUTO_SHOW).unwrap_or(true);
        let mut s = state();
        if s.started && s.show != auto {
            s.show = auto;
            s.sheet.stale = true;
        }
    }

    /// The server's `cpm_net` payloads.
    fn client_packet(&self, host: &mut dyn ClientHost, event: &mut mod_api::ClientPacketEvent<'_>) {
        let _ = host;
        if let Some(p) = &event.packet.custom_payload
            && p.channel.starts_with("cpm_net:")
        {
            let mut s = state();
            let own = s.own_data();
            s.net.receive(&p.channel, &p.data, own.as_deref());
        }
    }

    /// Each tick: keys, the other players' models, what to send, the notice.
    fn client_tick_pre(&self, host: &mut dyn ClientHost, event: &mut ClientTickPreEvent) {
        let _ = event;
        let Some(me) = host.local_player() else {
            let mut s = state();
            if s.started {
                s.stop();
            }
            return;
        };
        let own_id = me.entity().id() as i32;
        let instance = host.instance_dir();
        let show_key = key_label(host, KEY_SHOW, DEFAULT_SHOW);
        let next = host.consume_click(ID, KEY_NEXT);
        let toggle = host.consume_click(ID, KEY_SHOW);
        // The gesture menu: opened by its key, closed by its Done button (Escape closes it too).
        if host.consume_click(ID, KEY_MENU) && host.mod_screen().is_none() {
            let has_model = state().own.is_some();
            if !host.mod_screen_open(ID) {
                log("the game would not open the gesture menu now");
            } else if !has_model {
                let next = key_label(host, KEY_NEXT, DEFAULT_NEXT);
                state().say(format!("[CPM] No model chosen: press {next} to pick one, then its gestures are here."));
            }
        }
        if std::mem::take(&mut state().menu_close) {
            host.mod_screen_close(ID);
        }
        let auto_show = host.setting_bool(SETTING_AUTO_SHOW).unwrap_or(true);
        // For each UUID-locked model: the entity id of the player it is locked to, when that
        // player is here.
        let locks: Vec<(i32, u128)> =
            state().remote.iter().filter_map(|(id, m)| m.lock.map(|l| (*id, l))).collect();
        // On a server, `host.player` finds only this player, so the others are matched by the
        // tab list (profile UUID to name) and the name each was drawn with.
        let mut wearers = HashMap::new();
        if !locks.is_empty() {
            let tab: HashMap<u128, String> = host
                .client_session()
                .client_tab_list()
                .map(|t| t.entries.into_iter().map(|e| (e.uuid, e.name)).collect())
                .unwrap_or_default();
            let names = state().names.clone();
            for (id, lock) in locks {
                let by_player = host.player(lock).is_some_and(|p| p.entity().id() as i32 == id);
                let by_tab = tab.get(&lock).is_some_and(|n| names.get(&(id as u32)) == Some(n));
                if by_player || by_tab {
                    wearers.insert(id, lock);
                } else if lock != me.uuid()
                    // Not drawn yet: its name isn't known, so it can't be matched yet.
                    && names.contains_key(&(id as u32))
                    && state().lock_logged.insert(id)
                {
                    log(&format!(
                        "entity {id} ({}) has a model locked to {}, {}: not shown",
                        names.get(&(id as u32)).map_or("not drawn yet", String::as_str),
                        uuid_text(lock),
                        tab.get(&lock).map_or_else(|| "who isn't in the tab list".to_owned(), |n| format!("which the tab list says is {n}"))
                    ));
                }
            }
        }
        let mut notices: Vec<Text> = Vec::new();
        let (outbox, chat, register) = {
            let mut s = state();
            s.me = me.uuid();
            s.wearers = wearers;
            if !s.started {
                s.start(&instance);
                s.show = auto_show;
            }
            if next {
                s.next_model(&instance);
            }
            s.sync_remote(Some(own_id));
            s.sync_gestures(own_id);
            if toggle {
                s.show = !s.show;
                s.sheet.stale = true;
                let line = if s.show {
                    format!("[CPM] Showing other players' models ({} loaded). Press {show_key} to hide them.", s.ready)
                } else {
                    format!("[CPM] Other players' models hidden. Press {show_key} to show them.")
                };
                s.say(line);
            }
            if !s.show && s.ready > s.announced {
                let n = s.ready;
                let who = if n == 1 { "1 player's model is".to_owned() } else { format!("{n} players' models are") };
                s.say(format!("[CPM] {who} ready to load. Press {show_key} to show them."));
            } else if s.show && !toggle && s.announced == 0 && s.ready > 0 {
                // Shown by the auto-show setting: said once a session, when the first loads.
                s.say(format!("[CPM] Showing other players' models. Press {show_key} to hide them."));
            }
            s.announced = s.announced.max(s.ready);
            // Link models: told once the player shows other players' models (they asked to).
            // Each waits until the player has been in view (so it can name them), and is dropped
            // if their model goes.
            if s.show && !s.link_notes.is_empty() {
                let dir = s.dir.as_deref().map(links::dir);
                let notes = std::mem::take(&mut s.link_notes);
                for (id, link) in notes {
                    if !s.remote.get(&id).is_some_and(|m| m.link.as_ref() == Some(&link)) {
                        continue;
                    }
                    match (s.names.get(&(id as u32)), &dir) {
                        (Some(name), Some(dir)) => {
                            let _ = std::fs::create_dir_all(dir);
                            notices.push(link_notice(name, &link, dir));
                        }
                        _ => s.link_notes.push((id, link)),
                    }
                }
            }
            for line in std::mem::take(&mut s.net.log) {
                log(&line);
            }
            let register = s.net.cpm_server && !s.registered;
            s.registered |= register;
            (std::mem::take(&mut s.net.outbox), std::mem::take(&mut s.chat), register)
        };
        if register && let Err(e) = send(host, "minecraft:register", &net::register_payload()) {
            log(&format!("could not register the CPM channels: {e}"));
        }
        for (channel, data) in outbox {
            let model = channel == "cpm_net:set_skin";
            match send(host, &channel, &data) {
                Ok(()) if model => log(&format!("sent my model ({} bytes)", data.len())),
                Ok(()) => {}
                Err(e) => {
                    log(&format!("Horizon would not send {channel} ({} bytes): {e}", data.len()));
                    if model {
                        let line = if data.len() > SERVERBOUND_LIMIT {
                            format!(
                                "[CPM] Your model is too big to send to the server ({} KB; the limit is 32 KB).                                  Others won't see it.",
                                data.len().div_ceil(1024)
                            )
                        } else {
                            "[CPM] Your model could not be sent to the server (see the log).".to_owned()
                        };
                        let _ = host.chat_line(Text::literal(&line));
                    }
                }
            }
        }
        for line in chat {
            let _ = host.chat_line(Text::literal(&line));
        }
        for notice in notices {
            let _ = host.chat_line(notice);
        }
    }

    /// Each frame: the sheet is made again when needed, animated textures run, and the pixels
    /// go to the game when they changed.
    fn render_frame_pre(&self, host: &mut dyn ClientHost, event: &mut RenderFramePreEvent) {
        let _ = event;
        let mut s = state();
        if !s.started {
            return;
        }
        if s.sheet.stale {
            s.layout();
        }
        s.tick_textures();
        if s.sheet.upload && !s.sheet.places.is_empty() {
            let h = s.sheet.height;
            if host.mod_image(SHEET_PX, h, &s.sheet.rgba) {
                s.sheet.upload = false;
            }
        }
    }

    /// Each tick, for each player (and humanoid mob) holding something: what its hands do. The
    /// pose is left to the game; the mod only notes the use, its time and the main arm.
    fn get_arm_pose(&self, host: &dyn ClientHost, event: &mut mod_api::GetArmPoseEvent<'_>) -> Option<mod_api::ArmPose> {
        let _ = host;
        if !ANIMATE {
            return None;
        }
        let hu = &event.humanoid;
        let main_left = hu.main_arm_left;
        let arms = Arms {
            at: Instant::now(),
            left_handed: main_left,
            using: hu.use_hand.and_then(|h| Some((hand(h), use_kind(hu.use_animation)?))),
            ticks: hu.ticks_using_item,
            crossbow_charged: [
                hu.main_arm_pose == mod_api::ArmPose::CrossbowHold,
                hu.off_arm_pose == mod_api::ArmPose::CrossbowHold,
            ],
        };
        let mut s = state();
        if s.arms.len() > 512 {
            s.arms.retain(|_, a| a.at.elapsed() < Duration::from_secs(10));
        }
        s.arms.insert(event.entity_id, arms);
        None
    }

    /// The attack key acted: the local player's arm swings (others' swings aren't told to mods).
    fn interaction_key_mapping_triggered(
        &self,
        host: &mut dyn ClientHost,
        event: &mut mod_api::InteractionKeyMappingTriggeredEvent,
    ) -> Flow {
        let _ = host;
        if ANIMATE && event.key == mod_api::InteractionKey::Attack && event.swing_hand {
            let mut s = state();
            let restart = event.attempt == mod_api::InteractionAttempt::Press
                || s.swing.is_none_or(|t| t.elapsed() >= SWING_RESTART);
            if restart {
                s.swing = Some(Instant::now());
            }
        }
        Flow::Continue
    }

    /// A resource reload rebuilds the atlas and drops the image: send it again.
    fn texture_atlas_stitched(&self, host: &mut dyn ClientHost, event: &mut TextureAtlasStitchedEvent) {
        let _ = (host, event);
        state().sheet.upload = true;
    }

    /// A player with a model. The model is drawn in the player's place, with its worn armour
    /// and elytra in the model's shape, its held and head items at the model's hands and head,
    /// and its name tag; the game's own drawing of the player is cancelled. If the game won't
    /// draw an armour sprite, it falls back to version 1 for the session: the vanilla body is
    /// hidden and the game draws the armour, items and name tag itself.
    fn render_player_pre(&self, host: &dyn ClientHost, event: &mut RenderPlayerPreEvent<'_>) -> Flow {
        let key = if event.who.local { Key::Own } else { Key::Entity(event.player.id as i32) };
        if !event.who.local {
            let mut s = state();
            if !s.names.contains_key(&event.player.id) {
                s.names.insert(event.player.id, event.who.name.to_owned());
            }
        }
        let h: &dyn mod_api::Host = host;
        let entity = host.entity(event.player.id);
        if entity.as_ref().is_some_and(|e| e.is_invisible(h).unwrap_or(false)) {
            // Invisible (a potion, spectating): the game draws what shows of it.
            return Flow::Continue;
        }
        let sneaking = entity.as_ref().is_some_and(|e| e.is_shift_key_down(h).unwrap_or(false));
        let layers = !state().vanilla_layers;
        let gear = gear(host, event.player.id, layers);
        let input = pose_input(host, event.player, event.who.local, &gear);
        let scale = player_scale(host, event.player.id, event.who.local, input.sleeping || input.dying);
        let eye = eye_in_frame(host, event.player);
        let (mut quads, items) = {
            let mut s = state();
            if s.sheet.upload || s.sheet.stale {
                // The image has not reached the game yet: vanilla this frame.
                return Flow::Continue;
            }
            let Some(&base) = s.sheet.places.get(&key) else { return Flow::Continue };
            let model = match key {
                Key::Own => s.own.as_mut().map(|o| &mut o.model),
                Key::Entity(id) => s.remote.get_mut(&id).and_then(|m| m.model.as_mut()),
            };
            let Some(model) = model else { return Flow::Continue };
            let posed = model.pose_with_items(&input);
            (sheet::quads(model, &posed.boxes, base, &gear.worn), posed.items)
        };
        if let Some(eye) = eye {
            // The quads are in the model's own (unscaled) frame.
            sheet::back_to_front(&mut quads.quads, eye.map(|v| v / scale));
        }
        // The player's size (`minecraft:scale`), as vanilla scales the model at its feet.
        event.draw.push();
        event.draw.scale([scale; 3]);
        let drew_all = draw_quads(event.draw, &quads.quads, &quads.sprites);
        if layers && drew_all {
            draw_items(event.draw, &items, &gear);
        }
        event.draw.pop();
        if layers && !drew_all {
            state().vanilla_layers = true;
            let missing: Vec<&str> = quads.sprites[1..].iter().map(String::as_str).collect();
            log(&format!("the game would not draw an armour sprite ({}): armour, items and name tags stay vanilla", missing.join(", ")));
        }
        if !layers || !drew_all {
            for part in [
                HumanoidPart::Head,
                HumanoidPart::Body,
                HumanoidPart::RightArm,
                HumanoidPart::LeftArm,
                HumanoidPart::RightLeg,
                HumanoidPart::LeftLeg,
            ] {
                event.hidden.hide(part);
            }
            return Flow::Continue;
        }
        if !event.who.local
            && let Some(eye) = eye
        {
            draw_name(event.draw, event.who.name, eye, sneaking, scale);
        }
        event.cancelled = true;
        Flow::Continue
    }

    /// The first-person arm (the empty main hand's, and both under a held map): the model's arm
    /// as CPM draws it (`pose_arm`: the arm bone's cubes at rest, the model's first-person hand
    /// transform), in vanilla's arm's place. A model that hides its arm draws none. Without a
    /// model, or before its texture reached the game, vanilla's arm.
    fn render_arm(&self, host: &dyn ClientHost, event: &mut mod_api::RenderArmEvent<'_>) -> Flow {
        let _ = host;
        let quads = {
            let s = state();
            if s.sheet.upload || s.sheet.stale {
                return Flow::Continue;
            }
            let (Some(own), Some(&base)) = (s.own.as_ref(), s.sheet.places.get(&Key::Own)) else {
                return Flow::Continue;
            };
            let boxes = own.model.pose_arm(event.left);
            sheet::quads(&own.model, &boxes, base, &Worn::default())
        };
        draw_quads(event.draw, &quads.quads, &quads.sprites);
        event.cancelled = true;
        Flow::Continue
    }

    /// The gesture menu, drawn over the world while it is this mod's screen.
    fn screen_render_post(&self, host: &dyn ClientHost, event: &mut mod_api::ScreenRenderPostEvent<'_>) {
        if host.mod_screen() != Some(ID) {
            return;
        }
        let rect = event.screen.rect;
        let mouse = event.screen.mouse;
        let draw = &mut *event.draw;
        draw.fill(rect, 0x9000_0000);
        let mut s = state();
        let page = s.menu_page;
        let Some(own) = s.own.as_ref() else {
            let next = key_label(host, KEY_NEXT, DEFAULT_NEXT);
            centred(draw, rect, rect[1] + rect[3] / 2.0 - 4.0, &format!("No model chosen: press {next} in game to pick one."), 0xFFFF_FFFF);
            return;
        };
        let engine = &own.model.engine;
        let buttons = engine.buttons();
        let shown = menu::shown(buttons);
        let l = menu::layout(rect, &shown, page);
        let title = if l.pages > 1 {
            format!("{} - gestures ({}/{})", own.name, l.page + 1, l.pages)
        } else {
            format!("{} - gestures", own.name)
        };
        centred(draw, rect, rect[1] + 12.0, &title, 0xFFFF_FFFF);
        if shown.is_empty() {
            centred(draw, rect, rect[1] + rect[3] / 2.0 - 4.0, "This model has no poses, gestures or toggles.", 0xFFAA_AAAA);
        }
        for (r, h) in &l.items {
            let hover = mouse[0] >= r[0] && mouse[0] < r[0] + r[2] && mouse[1] >= r[1] && mouse[1] < r[1] + r[3];
            let (text, fill, on) = match h {
                menu::Hit::AnimButton(i) => menu::label(&buttons[*i], engine.button_state(*i)),
                _ => (menu::action_label(*h).to_owned(), None, false),
            };
            let bg = match (on, hover) {
                (true, true) => 0xE04A_8A4A,
                (true, false) => 0xD030_6A30,
                (false, true) => 0xE060_6060,
                (false, false) => 0xD030_3030,
            };
            draw.fill(*r, 0xFF00_0000);
            draw.fill([r[0] + 1.0, r[1] + 1.0, r[2] - 2.0, r[3] - 2.0], bg);
            if let Some(f) = fill {
                draw.fill([r[0] + 1.0, r[1] + 1.0, (r[2] - 2.0) * f, r[3] - 2.0], 0xD035_5A8A);
            }
            let text = fit(draw, &text, r[2] - 8.0);
            let w = draw.text_width(&text);
            draw.text(&text, [r[0] + ((r[2] - w) / 2.0).floor(), r[1] + 6.0], 0xFFFF_FFFF, true);
        }
        s.menu_page = l.page;
    }

    /// A click on the gesture menu.
    fn screen_mouse_button_pressed_pre(
        &self,
        host: &dyn ClientHost,
        event: &mut mod_api::ScreenMouseButtonPressedPreEvent<'_>,
    ) -> Flow {
        if host.mod_screen() != Some(ID) || !(event.button == 0 || event.button == 1) {
            return Flow::Continue;
        }
        let at = event.screen.mouse;
        let mut s = state();
        let page = s.menu_page;
        let Some(own) = s.own.as_mut() else { return Flow::Continue };
        let engine = &mut own.model.engine;
        let shown = menu::shown(engine.buttons());
        let l = menu::layout(event.screen.rect, &shown, page);
        let Some((hit, rect)) = menu::hit(&l, at) else { return Flow::Continue };
        let now = time_ms();
        match hit {
            menu::Hit::AnimButton(i) => menu::press(engine, i, rect, at, event.button == 1, now),
            menu::Hit::ResetPose => engine.reset_pose(),
            menu::Hit::ResetGesture => engine.reset_gesture(),
            menu::Hit::Done => s.menu_close = true,
            menu::Hit::PrevPage => s.menu_page = l.page.saturating_sub(1),
            menu::Hit::NextPage => s.menu_page = (l.page + 1).min(l.pages - 1),
        }
        Flow::Cancel
    }

    /// The wheel on the gesture menu: a slider under the pointer moves, else the page turns.
    fn screen_mouse_scrolled_pre(&self, host: &dyn ClientHost, event: &mut mod_api::ScreenMouseScrolledPreEvent<'_>) -> Flow {
        if host.mod_screen() != Some(ID) || event.scroll[1] == 0.0 {
            return Flow::Continue;
        }
        let mut s = state();
        let page = s.menu_page;
        let Some(own) = s.own.as_mut() else { return Flow::Continue };
        let engine = &mut own.model.engine;
        let shown = menu::shown(engine.buttons());
        let l = menu::layout(event.screen.rect, &shown, page);
        if let Some(p) = menu::scroll(engine, &l, event.screen.mouse, event.scroll[1] > 0.0) {
            s.menu_page = p;
        }
        Flow::Cancel
    }

    /// The notice, top left, while other players' models are ready but not shown.
    fn render_gui_post(&self, host: &dyn ClientHost, event: &mut RenderGuiPostEvent<'_>) {
        let ready = {
            let s = state();
            if s.show || !s.started { 0 } else { s.ready }
        };
        if ready == 0 || !host.native_corner_shown(Corner::TopLeft) {
            return;
        }
        let key = key_label(host, KEY_SHOW, DEFAULT_SHOW);
        let text = format!("{ready} CPM model{} ready - press [{key}]", if ready == 1 { "" } else { "s" });
        let w = event.draw.text_width(&text) + 4.0;
        let (x, y) = event.corners.place(Corner::TopLeft, w, 12.0);
        event.draw.fill([x, y, w, 12.0], 0x9000_0000);
        event.draw.text(&text, [x + 2.0, y + 2.0], 0xFFFF_FF55, true);
    }
}
