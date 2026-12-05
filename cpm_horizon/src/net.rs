//! The CustomPlayerModels network protocol, client side: what the CPM server plugin (Bukkit /
//! Paper, `CustomPlayerModels-Bukkit`, and the Fabric/Forge mods' servers) and a client say on
//! the plugin channels `cpm_net:<name>`. From tom5454's CustomPlayerModels (MIT),
//! `com.tom.cpm.shared.network`: `NetHandler`, `NetworkUtil` and the packets, with the bytes as
//! `IOHelper` writes them (VarInts, Java `DataOutput` big-endian numbers, `writeUTF` strings, NBT
//! as a named root tag whose name is empty).
//!
//! The flow a client sees:
//! - join: the server sends `hello` (server capabilities, scaling); the client answers `hello`
//!   (one byte, 0) and from then on counts as having the mod;
//! - the server asks `get_skin` (one byte); the client sends `set_skin` with its model's data
//!   block (`{data: byte[]}`, empty compound for none);
//! - the server sends `set_skin` for every player near (itself included): their entity id and
//!   `{data: byte[], forced: byte}` (an empty compound when they have none);
//! - `rec_evt` (entity id + compound) carries gesture states and events; `gesture` (C2S) sends
//!   ours. The rest (`set_scl`, `rec_sfy`, `srv_anim`, `plugin`, `sub_evt`, `req_pl`) is read and
//!   left alone in this version.
//!
//! Pure code: no game types, so it is unit-tested on its own.

/// The plugin channel namespace (`MinecraftObjectHolder.NETWORK_ID`).
pub const NAMESPACE: &str = "cpm_net";

/// Every channel the client listens to and sends on, for `minecraft:register`.
pub const CHANNELS: [&str; 11] =
    ["hello", "set_skin", "get_skin", "set_scl", "rec_sfy", "sub_evt", "rec_evt", "gesture", "srv_anim", "plugin", "req_pl"];

/// The most bytes of one player's model data accepted from the server (CPM's own limit for a
/// model sent inline is far below this; links carry bigger ones).
pub const MAX_MODEL_BYTES: usize = 4 * 1024 * 1024;

/// `cpm_net:<name>`.
pub fn channel(name: &str) -> String {
    format!("{NAMESPACE}:{name}")
}

/// The body of `minecraft:register`: the channel names, each ended by a NUL byte (vanilla's
/// `DiscardedPayload` registration format).
pub fn register_payload() -> Vec<u8> {
    let mut out = Vec::new();
    for c in CHANNELS {
        out.extend_from_slice(channel(c).as_bytes());
        out.push(0);
    }
    out
}

// ---- Errors ------------------------------------------------------------------------------------

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NetError(pub String);

impl std::fmt::Display for NetError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.0)
    }
}

fn err<T>(what: &str) -> Result<T, NetError> {
    Err(NetError(what.to_owned()))
}

// ---- Reading and writing (IOHelper) ------------------------------------------------------------

pub struct In<'a> {
    data: &'a [u8],
    pos: usize,
}

impl<'a> In<'a> {
    pub fn new(data: &'a [u8]) -> Self {
        Self { data, pos: 0 }
    }
    fn take(&mut self, n: usize) -> Result<&'a [u8], NetError> {
        let Some(s) = self.data.get(self.pos..self.pos + n) else { return err("packet too short") };
        self.pos += n;
        Ok(s)
    }
    pub fn u8(&mut self) -> Result<u8, NetError> {
        Ok(self.take(1)?[0])
    }
    pub fn i16(&mut self) -> Result<i16, NetError> {
        let b = self.take(2)?;
        Ok(i16::from_be_bytes([b[0], b[1]]))
    }
    pub fn i32(&mut self) -> Result<i32, NetError> {
        let b = self.take(4)?;
        Ok(i32::from_be_bytes([b[0], b[1], b[2], b[3]]))
    }
    pub fn i64(&mut self) -> Result<i64, NetError> {
        let b = self.take(8)?;
        Ok(i64::from_be_bytes(b.try_into().unwrap_or([0; 8])))
    }
    /// `IOHelper.readVarInt`: at most 5 bytes.
    pub fn varint(&mut self) -> Result<i32, NetError> {
        let mut v: u32 = 0;
        for i in 0..5 {
            let b = self.u8()?;
            v |= ((b & 0x7F) as u32) << (7 * i);
            if b & 0x80 == 0 {
                return Ok(v as i32);
            }
        }
        err("VarInt too big")
    }
    /// `readByteArray`: a VarInt length, then the bytes.
    pub fn byte_array(&mut self) -> Result<Vec<u8>, NetError> {
        let n = self.varint()?;
        if n < 0 || n as usize > MAX_MODEL_BYTES {
            return err("byte array too long");
        }
        Ok(self.take(n as usize)?.to_vec())
    }
    /// Java `readUTF`: a u16 length, then modified UTF-8.
    pub fn utf(&mut self) -> Result<String, NetError> {
        let n = u16::from_be_bytes([self.u8()?, self.u8()?]) as usize;
        Ok(from_modified_utf8(self.take(n)?))
    }
    /// `IOHelper.readNBT`: the root tag, which must be a compound.
    pub fn nbt(&mut self) -> Result<Nbt, NetError> {
        let kind = self.u8()?;
        if kind == 0 {
            return Ok(Nbt::Compound(Vec::new()));
        }
        self.utf()?;
        let tag = Nbt::read(kind, self, 0)?;
        match tag {
            Nbt::Compound(_) => Ok(tag),
            _ => err("root tag is not a compound"),
        }
    }
    pub fn remaining(&self) -> usize {
        self.data.len() - self.pos
    }
}

#[derive(Default)]
pub struct Out(pub Vec<u8>);

impl Out {
    pub fn u8(&mut self, v: u8) {
        self.0.push(v);
    }
    pub fn i16(&mut self, v: i16) {
        self.0.extend_from_slice(&v.to_be_bytes());
    }
    pub fn i32(&mut self, v: i32) {
        self.0.extend_from_slice(&v.to_be_bytes());
    }
    pub fn i64(&mut self, v: i64) {
        self.0.extend_from_slice(&v.to_be_bytes());
    }
    pub fn varint(&mut self, v: i32) {
        let mut v = v as u32;
        while v & !0x7F != 0 {
            self.0.push((v & 0x7F) as u8 | 0x80);
            v >>= 7;
        }
        self.0.push(v as u8);
    }
    pub fn byte_array(&mut self, data: &[u8]) {
        self.varint(data.len() as i32);
        self.0.extend_from_slice(data);
    }
    pub fn utf(&mut self, s: &str) {
        let b = to_modified_utf8(s);
        self.0.extend_from_slice(&(b.len().min(u16::MAX as usize) as u16).to_be_bytes());
        self.0.extend_from_slice(&b[..b.len().min(u16::MAX as usize)]);
    }
    /// `IOHelper.writeNBT`: type byte, empty name, payload.
    pub fn nbt(&mut self, tag: &Nbt) {
        self.u8(tag.id());
        if tag.id() != 0 {
            self.utf("");
            tag.write(self);
        }
    }
}

/// Java's modified UTF-8 (`DataInput.readUTF`): NUL as two bytes, characters past the BMP as
/// surrogate pairs. Invalid sequences become U+FFFD.
fn from_modified_utf8(b: &[u8]) -> String {
    let mut units: Vec<u16> = Vec::with_capacity(b.len());
    let mut i = 0;
    while i < b.len() {
        let c = b[i];
        if c & 0x80 == 0 {
            units.push(c as u16);
            i += 1;
        } else if c & 0xE0 == 0xC0 && i + 1 < b.len() {
            units.push(((c as u16 & 0x1F) << 6) | (b[i + 1] as u16 & 0x3F));
            i += 2;
        } else if c & 0xF0 == 0xE0 && i + 2 < b.len() {
            units.push(((c as u16 & 0x0F) << 12) | ((b[i + 1] as u16 & 0x3F) << 6) | (b[i + 2] as u16 & 0x3F));
            i += 3;
        } else {
            units.push(0xFFFD);
            i += 1;
        }
    }
    String::from_utf16_lossy(&units)
}

fn to_modified_utf8(s: &str) -> Vec<u8> {
    let mut out = Vec::with_capacity(s.len());
    for u in s.encode_utf16() {
        match u {
            0x0001..=0x007F => out.push(u as u8),
            0x0000 | 0x0080..=0x07FF => {
                out.push(0xC0 | (u >> 6) as u8);
                out.push(0x80 | (u & 0x3F) as u8);
            }
            _ => {
                out.push(0xE0 | (u >> 12) as u8);
                out.push(0x80 | ((u >> 6) & 0x3F) as u8);
                out.push(0x80 | (u & 0x3F) as u8);
            }
        }
    }
    out
}

// ---- NBT ---------------------------------------------------------------------------------------

/// An NBT tag, as CPM's `NBTTag` classes write it.
#[derive(Debug, Clone, PartialEq)]
pub enum Nbt {
    Byte(i8),
    Short(i16),
    Int(i32),
    Long(i64),
    Float(f32),
    Double(f64),
    ByteArray(Vec<u8>),
    String(String),
    /// Element type, elements.
    List(u8, Vec<Nbt>),
    /// In write order.
    Compound(Vec<(String, Nbt)>),
    IntArray(Vec<i32>),
    LongArray(Vec<i64>),
}

/// The deepest nesting read (vanilla's `NbtAccounter` stops at 512).
const MAX_DEPTH: usize = 64;

impl Nbt {
    pub fn id(&self) -> u8 {
        match self {
            Nbt::Byte(_) => 1,
            Nbt::Short(_) => 2,
            Nbt::Int(_) => 3,
            Nbt::Long(_) => 4,
            Nbt::Float(_) => 5,
            Nbt::Double(_) => 6,
            Nbt::ByteArray(_) => 7,
            Nbt::String(_) => 8,
            Nbt::List(..) => 9,
            Nbt::Compound(_) => 10,
            Nbt::IntArray(_) => 11,
            Nbt::LongArray(_) => 12,
        }
    }

    fn read(kind: u8, r: &mut In<'_>, depth: usize) -> Result<Nbt, NetError> {
        if depth > MAX_DEPTH {
            return err("NBT nested too deep");
        }
        let count = |r: &mut In<'_>, each: usize| -> Result<usize, NetError> {
            let n = r.i32()?;
            if n < 0 || (n as usize).saturating_mul(each) > r.remaining() {
                return err("NBT array too long");
            }
            Ok(n as usize)
        };
        Ok(match kind {
            1 => Nbt::Byte(r.u8()? as i8),
            2 => Nbt::Short(r.i16()?),
            3 => Nbt::Int(r.i32()?),
            4 => Nbt::Long(r.i64()?),
            5 => Nbt::Float(f32::from_bits(r.i32()? as u32)),
            6 => Nbt::Double(f64::from_bits(r.i64()? as u64)),
            7 => {
                let n = count(r, 1)?;
                Nbt::ByteArray(r.take(n)?.to_vec())
            }
            8 => Nbt::String(r.utf()?),
            9 => {
                let t = r.u8()?;
                let n = count(r, 1)?;
                if t == 0 && n > 0 {
                    return err("NBT list without a type");
                }
                let mut v = Vec::with_capacity(n.min(4096));
                for _ in 0..n {
                    v.push(Nbt::read(t, r, depth + 1)?);
                }
                Nbt::List(t, v)
            }
            10 => {
                let mut v = Vec::new();
                loop {
                    let t = r.u8()?;
                    if t == 0 {
                        break;
                    }
                    let name = r.utf()?;
                    v.push((name, Nbt::read(t, r, depth + 1)?));
                }
                Nbt::Compound(v)
            }
            11 => {
                let n = count(r, 4)?;
                Nbt::IntArray((0..n).map(|_| r.i32()).collect::<Result<_, _>>()?)
            }
            12 => {
                let n = count(r, 8)?;
                Nbt::LongArray((0..n).map(|_| r.i64()).collect::<Result<_, _>>()?)
            }
            _ => return err("unknown NBT tag type"),
        })
    }

    fn write(&self, w: &mut Out) {
        match self {
            Nbt::Byte(v) => w.u8(*v as u8),
            Nbt::Short(v) => w.i16(*v),
            Nbt::Int(v) => w.i32(*v),
            Nbt::Long(v) => w.i64(*v),
            Nbt::Float(v) => w.i32(v.to_bits() as i32),
            Nbt::Double(v) => w.i64(v.to_bits() as i64),
            Nbt::ByteArray(v) => {
                w.i32(v.len() as i32);
                w.0.extend_from_slice(v);
            }
            Nbt::String(s) => w.utf(s),
            Nbt::List(t, v) => {
                w.u8(v.first().map_or(if v.is_empty() { 0 } else { *t }, Nbt::id));
                w.i32(v.len() as i32);
                for e in v {
                    e.write(w);
                }
            }
            Nbt::Compound(v) => {
                for (k, e) in v {
                    w.u8(e.id());
                    w.utf(k);
                    e.write(w);
                }
                w.u8(0);
            }
            Nbt::IntArray(v) => {
                w.i32(v.len() as i32);
                for x in v {
                    w.i32(*x);
                }
            }
            Nbt::LongArray(v) => {
                w.i32(v.len() as i32);
                for x in v {
                    w.i64(*x);
                }
            }
        }
    }

    /// A compound's entry.
    pub fn get(&self, key: &str) -> Option<&Nbt> {
        match self {
            Nbt::Compound(v) => v.iter().find(|(k, _)| k == key).map(|(_, e)| e),
            _ => None,
        }
    }

    /// `getBoolean`: a byte (or any number) other than 0.
    pub fn flag(&self, key: &str) -> bool {
        match self.get(key) {
            Some(Nbt::Byte(v)) => *v != 0,
            Some(Nbt::Short(v)) => *v != 0,
            Some(Nbt::Int(v)) => *v != 0,
            _ => false,
        }
    }

    pub fn bytes(&self, key: &str) -> Option<&[u8]> {
        match self.get(key) {
            Some(Nbt::ByteArray(v)) => Some(v),
            _ => None,
        }
    }
}

// ---- Packets -----------------------------------------------------------------------------------

/// What the server sent, decoded.
#[derive(Debug, Clone, PartialEq)]
pub enum S2C {
    /// `HelloS2C`: the server runs CPM. `caps` are the capability names it set
    /// (`model_event_subs`, `gestures`, ...).
    Hello { caps: Vec<String> },
    /// `GetSkinS2C`: send our model.
    GetSkin,
    /// `SetSkinS2C`: player `entity`'s model data block (`None`: no model), and whether the
    /// server forces it.
    SetSkin { entity: i32, data: Option<Vec<u8>>, forced: bool },
    /// `ReceiveEventS2C`: player `entity`'s gesture state (`gesture`) and events.
    Event { entity: i32, gesture: Option<Vec<u8>>, tag: Nbt },
    /// A packet this version reads and leaves alone.
    Other(String),
}

/// Decodes a payload on `channel` (`cpm_net:<name>`); `None` for a channel that isn't CPM's.
pub fn decode(channel: &str, data: &[u8]) -> Option<Result<S2C, NetError>> {
    let name = channel.strip_prefix(NAMESPACE)?.strip_prefix(':')?;
    let mut r = In::new(data);
    Some(match name {
        "hello" => r.nbt().map(|tag| {
            let caps = match tag.get("caps") {
                Some(Nbt::Compound(v)) => v
                    .iter()
                    .filter(|(_, e)| matches!(e, Nbt::Byte(b) if *b != 0))
                    .map(|(k, _)| k.clone())
                    .collect(),
                _ => Vec::new(),
            };
            S2C::Hello { caps }
        }),
        "get_skin" => Ok(S2C::GetSkin),
        "set_skin" => (|| {
            let entity = r.varint()?;
            let tag = r.nbt()?;
            let data = tag.bytes("data").map(<[u8]>::to_vec).filter(|d| !d.is_empty());
            Ok(S2C::SetSkin { entity, data, forced: tag.flag("forced") })
        })(),
        "rec_evt" => (|| {
            let entity = r.varint()?;
            let tag = r.nbt()?;
            let gesture = tag.bytes("gesture").map(<[u8]>::to_vec);
            Ok(S2C::Event { entity, gesture, tag })
        })(),
        other => Ok(S2C::Other(other.to_owned())),
    })
}

/// `HelloC2S(0)`.
pub fn hello() -> (String, Vec<u8>) {
    (channel("hello"), vec![0])
}

/// `SetSkinC2S`: our model's data block, or none (an empty compound).
pub fn set_skin(data: Option<&[u8]>) -> (String, Vec<u8>) {
    let tag = match data {
        Some(d) => Nbt::Compound(vec![("data".to_owned(), Nbt::ByteArray(d.to_vec()))]),
        None => Nbt::Compound(Vec::new()),
    };
    let mut w = Out::default();
    w.nbt(&tag);
    (channel("set_skin"), w.0)
}

/// `GestureC2S`: our gesture state bytes (at most 256, as the server accepts).
pub fn gesture(state: &[u8]) -> (String, Vec<u8>) {
    let mut w = Out::default();
    w.byte_array(&state[..state.len().min(256)]);
    (channel("gesture"), w.0)
}

// ---- The client's state ------------------------------------------------------------------------

/// A player's model as the server last sent it.
#[derive(Debug, Clone, PartialEq)]
pub struct Remote {
    pub data: Vec<u8>,
    pub forced: bool,
    /// Bumped each time the data changes, so the loader knows to load it again.
    pub version: u64,
}

/// The protocol state for one connection.
#[derive(Debug, Default)]
pub struct Client {
    /// The server said hello: it runs CPM.
    pub cpm_server: bool,
    pub caps: Vec<String>,
    /// Models by entity id.
    pub models: std::collections::HashMap<i32, Remote>,
    /// Gesture states by entity id.
    pub gestures: std::collections::HashMap<i32, Vec<u8>>,
    /// Payloads to send: (channel, bytes).
    pub outbox: Vec<(String, Vec<u8>)>,
    /// The server asked for our model and it hasn't been sent yet.
    pub skin_requested: bool,
    next_version: u64,
    /// Lines for the log.
    pub log: Vec<String>,
}

impl Client {
    /// A payload from the server. `own_model` is our model's data block (if one is chosen).
    pub fn receive(&mut self, channel: &str, data: &[u8], own_model: Option<&[u8]>) {
        let Some(packet) = decode(channel, data) else { return };
        match packet {
            Ok(S2C::Hello { caps }) => {
                self.log.push(format!("server runs CPM (caps: {})", caps.join(", ")));
                self.cpm_server = true;
                self.caps = caps;
                self.models.clear();
                self.gestures.clear();
                self.outbox.push(hello());
            }
            Ok(S2C::GetSkin) => {
                self.log.push("server asked for my model".into());
                self.skin_requested = true;
                self.send_model(own_model);
            }
            Ok(S2C::SetSkin { entity, data, forced }) => match data {
                Some(d) => {
                    if self.models.get(&entity).is_none_or(|m| m.data != d) {
                        self.next_version += 1;
                        self.log.push(format!("model for entity {entity}: {} bytes", d.len()));
                        self.models.insert(entity, Remote { data: d, forced, version: self.next_version });
                    }
                }
                None => {
                    if self.models.remove(&entity).is_some() {
                        self.log.push(format!("entity {entity} has no model now"));
                    }
                }
            },
            Ok(S2C::Event { entity, gesture, .. }) => {
                if let Some(g) = gesture {
                    self.gestures.insert(entity, g);
                }
            }
            Ok(S2C::Other(_)) => {}
            Err(e) => self.log.push(format!("bad packet on {channel}: {e}")),
        }
    }

    /// Sends our model (after `get_skin`, or when the choice changes while on a CPM server).
    pub fn send_model(&mut self, own_model: Option<&[u8]>) {
        if self.cpm_server {
            match own_model {
                Some(d) => self.log.push(format!("sending my model ({} bytes)", d.len())),
                None => self.log.push("sending no model (none chosen)".into()),
            }
            self.outbox.push(set_skin(own_model));
            self.skin_requested = false;
        }
    }

    /// Left the server.
    pub fn reset(&mut self) {
        *self = Client::default();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn hello_s2c() -> Vec<u8> {
        // {caps: {gestures: 1b, plugin_messages: 1b}, scaling: {}, kickTime: 0}
        let tag = Nbt::Compound(vec![
            ("caps".into(), Nbt::Compound(vec![("gestures".into(), Nbt::Byte(1)), ("plugin_messages".into(), Nbt::Byte(1))])),
            ("scaling".into(), Nbt::Compound(vec![])),
            ("kickTime".into(), Nbt::Int(0)),
        ]);
        let mut w = Out::default();
        w.nbt(&tag);
        w.0
    }

    #[test]
    fn nbt_bytes_are_javas() {
        let mut w = Out::default();
        w.nbt(&Nbt::Compound(vec![("data".into(), Nbt::ByteArray(vec![1, 2]))]));
        // 10, name "" (00 00), entry: 7, "data", len 2, 1 2, end 0
        assert_eq!(w.0, vec![10, 0, 0, 7, 0, 4, b'd', b'a', b't', b'a', 0, 0, 0, 2, 1, 2, 0]);
        let mut r = In::new(&w.0);
        assert_eq!(r.nbt().unwrap().bytes("data"), Some(&[1u8, 2][..]));
    }

    #[test]
    fn varints() {
        for v in [0, 1, 127, 128, 300, 2_097_151, i32::MAX, -1] {
            let mut w = Out::default();
            w.varint(v);
            assert_eq!(In::new(&w.0).varint().unwrap(), v);
        }
        let mut w = Out::default();
        w.varint(300);
        assert_eq!(w.0, vec![0xAC, 0x02]);
    }

    #[test]
    fn handshake() {
        let mut c = Client::default();
        c.receive("cpm_net:hello", &hello_s2c(), None);
        assert!(c.cpm_server);
        assert_eq!(c.caps, vec!["gestures", "plugin_messages"]);
        assert_eq!(c.outbox, vec![("cpm_net:hello".to_owned(), vec![0])]);
        c.outbox.clear();
        c.receive("cpm_net:get_skin", &[0], Some(&[0x53, 9, 9]));
        let (ch, body) = &c.outbox[0];
        assert_eq!(ch, "cpm_net:set_skin");
        assert!(c.log.iter().any(|l| l == "server asked for my model"));
        assert!(c.log.iter().any(|l| l == "sending my model (3 bytes)"));
        let tag = In::new(body).nbt().unwrap();
        assert_eq!(tag.bytes("data"), Some(&[0x53u8, 9, 9][..]));
    }

    #[test]
    fn no_model_is_an_empty_compound() {
        assert_eq!(set_skin(None).1, vec![10, 0, 0, 0]);
    }

    #[test]
    fn remote_models() {
        let mut c = Client::default();
        c.receive("cpm_net:hello", &hello_s2c(), None);
        let mut w = Out::default();
        w.varint(42);
        w.nbt(&Nbt::Compound(vec![("forced".into(), Nbt::Byte(0)), ("data".into(), Nbt::ByteArray(vec![0x53, 1]))]));
        c.receive("cpm_net:set_skin", &w.0, None);
        assert_eq!(c.models[&42].data, vec![0x53, 1]);
        let v = c.models[&42].version;
        c.receive("cpm_net:set_skin", &w.0, None);
        assert_eq!(c.models[&42].version, v, "the same data again is not a new model");
        let mut w = Out::default();
        w.varint(42);
        w.nbt(&Nbt::Compound(vec![]));
        c.receive("cpm_net:set_skin", &w.0, None);
        assert!(c.models.is_empty());
    }

    #[test]
    fn gestures_and_junk() {
        let mut c = Client::default();
        let mut w = Out::default();
        w.varint(7);
        w.nbt(&Nbt::Compound(vec![("gesture".into(), Nbt::ByteArray(vec![3, 4]))]));
        c.receive("cpm_net:rec_evt", &w.0, None);
        assert_eq!(c.gestures[&7], vec![3, 4]);
        c.log.clear();
        c.receive("cpm_net:set_skin", &[0xFF], None);
        assert_eq!(c.log.len(), 1, "a bad packet is logged, not fatal");
        c.receive("other:thing", &[1, 2, 3], None);
        assert_eq!(gesture(&[1, 2]).1, vec![2, 1, 2]);
    }

    #[test]
    fn modified_utf8() {
        let s = "a\u{0}é😀";
        assert_eq!(from_modified_utf8(&to_modified_utf8(s)), s);
        assert_eq!(to_modified_utf8("\u{0}"), vec![0xC0, 0x80]);
    }

    #[test]
    fn register_lists_every_channel() {
        let p = register_payload();
        assert_eq!(p.iter().filter(|&&b| b == 0).count(), CHANNELS.len());
        assert!(p.starts_with(b"cpm_net:hello\0"));
    }
}
