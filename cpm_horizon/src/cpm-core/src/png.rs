//! A small PNG reader (and a stored-block writer for tests), so the mod needs no registry crates.
//! Reads every standard PNG: colour types 0, 2, 3, 4 and 6; bit depths 1 to 16; `tRNS`
//! transparency; Adam7 interlacing. Output is always RGBA8, as cpm-core took it from the `png`
//! crate with `EXPAND | STRIP_16`. CRCs are not checked (the `png` crate's default skips nothing,
//! but a model's texture is already covered by the model file's own checksum).

/// Why an image could not be read.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PngError(pub String);

impl std::fmt::Display for PngError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.0)
    }
}

fn bad<T>(what: &str) -> Result<T, PngError> {
    Err(PngError(what.to_owned()))
}

const SIGNATURE: [u8; 8] = [0x89, b'P', b'N', b'G', 0x0D, 0x0A, 0x1A, 0x0A];

/// The image header.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Header {
    pub width: u32,
    pub height: u32,
    pub depth: u8,
    pub color: u8,
    pub interlace: bool,
}

fn be32(b: &[u8]) -> u32 {
    u32::from_be_bytes([b[0], b[1], b[2], b[3]])
}

/// The header alone (to check the size before decoding).
pub fn header(bytes: &[u8]) -> Result<Header, PngError> {
    if bytes.len() < 33 || bytes[..8] != SIGNATURE {
        return bad("not a PNG");
    }
    if &bytes[12..16] != b"IHDR" || be32(&bytes[8..12]) != 13 {
        return bad("no IHDR");
    }
    let d = &bytes[16..29];
    let h = Header { width: be32(&d[0..4]), height: be32(&d[4..8]), depth: d[8], color: d[9], interlace: d[12] == 1 };
    let ok_depth = match h.color {
        0 => matches!(h.depth, 1 | 2 | 4 | 8 | 16),
        3 => matches!(h.depth, 1 | 2 | 4 | 8),
        2 | 4 | 6 => matches!(h.depth, 8 | 16),
        _ => false,
    };
    if !ok_depth || d[10] != 0 || d[11] != 0 || d[12] > 1 {
        return bad("unsupported PNG format");
    }
    if h.width == 0 || h.height == 0 {
        return bad("empty image");
    }
    Ok(h)
}

/// Decodes `bytes` into RGBA8. `max_pixels` bounds the image before anything is allocated.
pub fn decode(bytes: &[u8], max_pixels: u64) -> Result<(Header, Vec<u8>), PngError> {
    let h = header(bytes)?;
    if h.width as u64 * h.height as u64 > max_pixels {
        return bad("image too large");
    }
    let mut at = 8;
    let mut idat = Vec::new();
    let mut palette: Vec<[u8; 4]> = Vec::new();
    let mut trns: Option<Vec<u8>> = None;
    let mut ended = false;
    while at + 12 <= bytes.len() {
        let len = be32(&bytes[at..]) as usize;
        let kind = &bytes[at + 4..at + 8];
        let Some(data) = bytes.get(at + 8..at + 8 + len) else { return bad("truncated chunk") };
        match kind {
            b"IDAT" => idat.extend_from_slice(data),
            b"PLTE" => palette = data.chunks_exact(3).map(|c| [c[0], c[1], c[2], 255]).collect(),
            b"tRNS" => trns = Some(data.to_vec()),
            b"IEND" => {
                ended = true;
                break;
            }
            _ => {}
        }
        at += 12 + len;
    }
    if !ended && idat.is_empty() {
        return bad("no image data");
    }
    if let (3, Some(t)) = (h.color, &trns) {
        for (p, a) in palette.iter_mut().zip(t) {
            p[3] = *a;
        }
    }
    if h.color == 3 && palette.is_empty() {
        return bad("no palette");
    }
    let channels = match h.color {
        0 | 3 => 1,
        2 => 3,
        4 => 2,
        _ => 4,
    };
    let bpp_bits = channels * h.depth as usize;
    let raw_len = raw_size(&h, bpp_bits);
    let raw = zlib_decompress(&idat, raw_len)?;
    if raw.len() < raw_len {
        return bad("image data too short");
    }
    let (w, ht) = (h.width as usize, h.height as usize);
    let mut out = vec![0u8; w * ht * 4];
    let mut sample = Sampler { h: &h, palette: &palette, trns: trns.as_deref() };
    if h.interlace {
        const PASSES: [(usize, usize, usize, usize); 7] =
            [(0, 0, 8, 8), (4, 0, 8, 8), (0, 4, 4, 8), (2, 0, 4, 4), (0, 2, 2, 4), (1, 0, 2, 2), (0, 1, 1, 2)];
        let mut pos = 0;
        for (x0, y0, dx, dy) in PASSES {
            if x0 >= w || y0 >= ht {
                continue;
            }
            let pw = (w - x0).div_ceil(dx);
            let ph = (ht - y0).div_ceil(dy);
            let row = (pw * bpp_bits).div_ceil(8);
            let rows = unfilter(&raw[pos..], pw, ph, bpp_bits)?;
            pos += (row + 1) * ph;
            for py in 0..ph {
                for px in 0..pw {
                    let (x, y) = (x0 + px * dx, y0 + py * dy);
                    let c = sample.pixel(&rows[py * row..(py + 1) * row], px);
                    out[(y * w + x) * 4..][..4].copy_from_slice(&c);
                }
            }
        }
    } else {
        let row = (w * bpp_bits).div_ceil(8);
        let rows = unfilter(&raw, w, ht, bpp_bits)?;
        for y in 0..ht {
            let line = &rows[y * row..(y + 1) * row];
            for x in 0..w {
                let c = sample.pixel(line, x);
                out[(y * w + x) * 4..][..4].copy_from_slice(&c);
            }
        }
    }
    let _ = &mut sample;
    Ok((h, out))
}

fn raw_size(h: &Header, bpp_bits: usize) -> usize {
    let (w, ht) = (h.width as usize, h.height as usize);
    if !h.interlace {
        return ((w * bpp_bits).div_ceil(8) + 1) * ht;
    }
    let mut n = 0;
    for (x0, y0, dx, dy) in [(0, 0, 8, 8), (4, 0, 8, 8), (0, 4, 4, 8), (2, 0, 4, 4), (0, 2, 2, 4), (1, 0, 2, 2), (0, 1, 1, 2)] {
        if x0 >= w || y0 >= ht {
            continue;
        }
        let pw = (w - x0).div_ceil(dx);
        let ph = (ht - y0).div_ceil(dy);
        n += ((pw * bpp_bits).div_ceil(8) + 1) * ph;
    }
    n
}

/// Undoes the per-row filters of `height` rows of `width` pixels; the filter bytes are dropped.
fn unfilter(data: &[u8], width: usize, height: usize, bpp_bits: usize) -> Result<Vec<u8>, PngError> {
    let row = (width * bpp_bits).div_ceil(8);
    let bpp = bpp_bits.div_ceil(8).max(1);
    let mut out = vec![0u8; row * height];
    for y in 0..height {
        let Some(src) = data.get(y * (row + 1)..(y + 1) * (row + 1)) else { return bad("image data too short") };
        let (filter, src) = (src[0], &src[1..]);
        let (done, cur) = out.split_at_mut(y * row);
        let cur = &mut cur[..row];
        let prev: &[u8] = if y == 0 { &[] } else { &done[(y - 1) * row..] };
        let up = |i: usize| if y == 0 { 0 } else { prev[i] };
        for i in 0..row {
            let a = if i >= bpp { cur[i - bpp] } else { 0 };
            let b = up(i);
            let c = if i >= bpp && y > 0 { prev[i - bpp] } else { 0 };
            cur[i] = match filter {
                0 => src[i],
                1 => src[i].wrapping_add(a),
                2 => src[i].wrapping_add(b),
                3 => src[i].wrapping_add(((a as u16 + b as u16) / 2) as u8),
                4 => {
                    let p = a as i16 + b as i16 - c as i16;
                    let (pa, pb, pc) = ((p - a as i16).abs(), (p - b as i16).abs(), (p - c as i16).abs());
                    let pred = if pa <= pb && pa <= pc { a } else if pb <= pc { b } else { c };
                    src[i].wrapping_add(pred)
                }
                _ => return bad("bad row filter"),
            };
        }
    }
    Ok(out)
}

struct Sampler<'a> {
    h: &'a Header,
    palette: &'a [[u8; 4]],
    trns: Option<&'a [u8]>,
}

impl Sampler<'_> {
    /// Sample `i` (in units of `depth` bits) of `line`, as a value of `depth` bits.
    fn bits(&self, line: &[u8], i: usize) -> u16 {
        match self.h.depth {
            16 => u16::from_be_bytes([line[i * 2], line[i * 2 + 1]]),
            8 => line[i] as u16,
            d => {
                let d = d as usize;
                let bit = i * d;
                let byte = line[bit / 8];
                let shift = 8 - d - (bit % 8);
                ((byte >> shift) & ((1u16 << d) - 1) as u8) as u16
            }
        }
    }

    /// A sample scaled to 8 bits (16-bit: the high byte, as `STRIP_16`; low depths: replicated).
    fn to8(&self, v: u16) -> u8 {
        match self.h.depth {
            16 => (v >> 8) as u8,
            8 => v as u8,
            4 => (v * 17) as u8,
            2 => (v * 85) as u8,
            _ => (v * 255) as u8,
        }
    }

    fn trns16(&self, i: usize) -> Option<u16> {
        let t = self.trns?;
        t.get(i * 2..i * 2 + 2).map(|b| u16::from_be_bytes([b[0], b[1]]))
    }

    fn pixel(&mut self, line: &[u8], x: usize) -> [u8; 4] {
        match self.h.color {
            0 => {
                let v = self.bits(line, x);
                let g = self.to8(v);
                let a = if self.trns16(0) == Some(v) { 0 } else { 255 };
                [g, g, g, a]
            }
            2 => {
                let (r, g, b) = (self.bits(line, x * 3), self.bits(line, x * 3 + 1), self.bits(line, x * 3 + 2));
                let a = if self.trns16(0) == Some(r) && self.trns16(1) == Some(g) && self.trns16(2) == Some(b) { 0 } else { 255 };
                [self.to8(r), self.to8(g), self.to8(b), a]
            }
            3 => {
                let i = self.bits(line, x) as usize;
                self.palette.get(i).copied().unwrap_or([0, 0, 0, 255])
            }
            4 => {
                let (g, a) = (self.to8(self.bits(line, x * 2)), self.to8(self.bits(line, x * 2 + 1)));
                [g, g, g, a]
            }
            _ => {
                let c = |k| self.to8(self.bits(line, x * 4 + k));
                [c(0), c(1), c(2), c(3)]
            }
        }
    }
}

// ---- zlib / inflate ----------------------------------------------------------------------------

/// Decompresses a zlib stream; stops at `limit` bytes of output (more is an error).
pub fn zlib_decompress(data: &[u8], limit: usize) -> Result<Vec<u8>, PngError> {
    if data.len() < 2 || data[0] & 0x0F != 8 || (u16::from(data[0]) << 8 | u16::from(data[1])) % 31 != 0 {
        return bad("bad zlib header");
    }
    if data[1] & 0x20 != 0 {
        return bad("zlib preset dictionary");
    }
    inflate(&data[2..], limit)
}

struct Bits<'a> {
    data: &'a [u8],
    pos: usize,
    bit: u32,
    nbits: u32,
}

impl Bits<'_> {
    fn need(&mut self, n: u32) -> Result<(), PngError> {
        while self.nbits < n {
            let Some(&b) = self.data.get(self.pos) else { return bad("deflate data too short") };
            self.pos += 1;
            self.bit |= (b as u32) << self.nbits;
            self.nbits += 8;
        }
        Ok(())
    }
    fn take(&mut self, n: u32) -> Result<u32, PngError> {
        if n == 0 {
            return Ok(0);
        }
        self.need(n)?;
        let v = self.bit & ((1u32 << n) - 1);
        self.bit >>= n;
        self.nbits -= n;
        Ok(v)
    }
    fn align(&mut self) {
        self.bit = 0;
        self.nbits = 0;
    }
}

/// Canonical Huffman decoding table: counts per length and symbols in code order.
struct Huffman {
    counts: [u16; 16],
    symbols: Vec<u16>,
}

impl Huffman {
    fn new(lengths: &[u8]) -> Result<Self, PngError> {
        let mut counts = [0u16; 16];
        for &l in lengths {
            counts[l as usize] += 1;
        }
        counts[0] = 0;
        let mut left: i32 = 1;
        for &c in &counts[1..] {
            left = left * 2 - c as i32;
            if left < 0 {
                return bad("over-subscribed Huffman code");
            }
        }
        let mut offs = [0u16; 16];
        for i in 1..15 {
            offs[i + 1] = offs[i] + counts[i];
        }
        let mut symbols = vec![0u16; lengths.len()];
        for (s, &l) in lengths.iter().enumerate() {
            if l != 0 {
                symbols[offs[l as usize] as usize] = s as u16;
                offs[l as usize] += 1;
            }
        }
        Ok(Self { counts, symbols })
    }

    fn decode(&self, b: &mut Bits<'_>) -> Result<u16, PngError> {
        let (mut code, mut first, mut index) = (0i32, 0i32, 0i32);
        for len in 1..16 {
            code |= b.take(1)? as i32;
            let count = self.counts[len] as i32;
            if code - count < first {
                return Ok(self.symbols[(index + (code - first)) as usize]);
            }
            index += count;
            first += count;
            first <<= 1;
            code <<= 1;
        }
        bad("bad Huffman code")
    }
}

const LEN_BASE: [u16; 29] = [3, 4, 5, 6, 7, 8, 9, 10, 11, 13, 15, 17, 19, 23, 27, 31, 35, 43, 51, 59, 67, 83, 99, 115, 131, 163, 195, 227, 258];
const LEN_EXTRA: [u8; 29] = [0, 0, 0, 0, 0, 0, 0, 0, 1, 1, 1, 1, 2, 2, 2, 2, 3, 3, 3, 3, 4, 4, 4, 4, 5, 5, 5, 5, 0];
const DIST_BASE: [u16; 30] =
    [1, 2, 3, 4, 5, 7, 9, 13, 17, 25, 33, 49, 65, 97, 129, 193, 257, 385, 513, 769, 1025, 1537, 2049, 3073, 4097, 6145, 8193, 12289, 16385, 24577];
const DIST_EXTRA: [u8; 30] = [0, 0, 0, 0, 1, 1, 2, 2, 3, 3, 4, 4, 5, 5, 6, 6, 7, 7, 8, 8, 9, 9, 10, 10, 11, 11, 12, 12, 13, 13];

/// Raw deflate (RFC 1951), output capped at `limit` bytes.
pub fn inflate(data: &[u8], limit: usize) -> Result<Vec<u8>, PngError> {
    let mut out: Vec<u8> = Vec::with_capacity(limit.min(1 << 24));
    let mut b = Bits { data, pos: 0, bit: 0, nbits: 0 };
    loop {
        let last = b.take(1)? == 1;
        match b.take(2)? {
            0 => {
                b.align();
                let Some(h) = data.get(b.pos..b.pos + 4) else { return bad("deflate data too short") };
                let len = u16::from_le_bytes([h[0], h[1]]) as usize;
                if len != !u16::from_le_bytes([h[2], h[3]]) as usize {
                    return bad("bad stored block");
                }
                b.pos += 4;
                let Some(chunk) = data.get(b.pos..b.pos + len) else { return bad("deflate data too short") };
                if out.len() + len > limit {
                    return bad("image data too long");
                }
                out.extend_from_slice(chunk);
                b.pos += len;
            }
            1 => {
                let mut l = [0u8; 288];
                l[..144].fill(8);
                l[144..256].fill(9);
                l[256..280].fill(7);
                l[280..].fill(8);
                let lit = Huffman::new(&l)?;
                let dist = Huffman::new(&[5u8; 30])?;
                block(&mut b, &mut out, &lit, &dist, limit)?;
            }
            2 => {
                let hlit = b.take(5)? as usize + 257;
                let hdist = b.take(5)? as usize + 1;
                let hclen = b.take(4)? as usize + 4;
                const ORDER: [usize; 19] = [16, 17, 18, 0, 8, 7, 9, 6, 10, 5, 11, 4, 12, 3, 13, 2, 14, 1, 15];
                let mut cl = [0u8; 19];
                for &i in &ORDER[..hclen] {
                    cl[i] = b.take(3)? as u8;
                }
                let clh = Huffman::new(&cl)?;
                let mut lengths = vec![0u8; hlit + hdist];
                let mut i = 0;
                while i < hlit + hdist {
                    let sym = clh.decode(&mut b)?;
                    let (val, rep) = match sym {
                        0..=15 => (sym as u8, 1),
                        16 => {
                            if i == 0 {
                                return bad("repeat with no length");
                            }
                            (lengths[i - 1], 3 + b.take(2)? as usize)
                        }
                        17 => (0, 3 + b.take(3)? as usize),
                        _ => (0, 11 + b.take(7)? as usize),
                    };
                    if i + rep > lengths.len() {
                        return bad("too many code lengths");
                    }
                    lengths[i..i + rep].fill(val);
                    i += rep;
                }
                let lit = Huffman::new(&lengths[..hlit])?;
                let dist = Huffman::new(&lengths[hlit..])?;
                block(&mut b, &mut out, &lit, &dist, limit)?;
            }
            _ => return bad("bad deflate block type"),
        }
        if last {
            return Ok(out);
        }
    }
}

fn block(b: &mut Bits<'_>, out: &mut Vec<u8>, lit: &Huffman, dist: &Huffman, limit: usize) -> Result<(), PngError> {
    loop {
        let sym = lit.decode(b)? as usize;
        if sym < 256 {
            if out.len() >= limit {
                return bad("image data too long");
            }
            out.push(sym as u8);
        } else if sym == 256 {
            return Ok(());
        } else {
            let s = sym - 257;
            if s >= 29 {
                return bad("bad length code");
            }
            let len = LEN_BASE[s] as usize + b.take(LEN_EXTRA[s] as u32)? as usize;
            let d = dist.decode(b)? as usize;
            if d >= 30 {
                return bad("bad distance code");
            }
            let back = DIST_BASE[d] as usize + b.take(DIST_EXTRA[d] as u32)? as usize;
            if back > out.len() {
                return bad("distance too far back");
            }
            if out.len() + len > limit {
                return bad("image data too long");
            }
            let start = out.len() - back;
            for k in 0..len {
                let v = out[start + k];
                out.push(v);
            }
        }
    }
}

// ---- writing (stored deflate blocks) -----------------------------------------------------------

fn crc32(parts: &[&[u8]]) -> u32 {
    let mut c = 0xFFFF_FFFFu32;
    for p in parts {
        for &byte in *p {
            c ^= byte as u32;
            for _ in 0..8 {
                c = if c & 1 != 0 { 0xEDB8_8320 ^ (c >> 1) } else { c >> 1 };
            }
        }
    }
    !c
}

fn adler32(data: &[u8]) -> u32 {
    let (mut a, mut b) = (1u32, 0u32);
    for &x in data {
        a = (a + x as u32) % 65521;
        b = (b + a) % 65521;
    }
    b << 16 | a
}

fn chunk(out: &mut Vec<u8>, kind: &[u8; 4], data: &[u8]) {
    out.extend_from_slice(&(data.len() as u32).to_be_bytes());
    out.extend_from_slice(kind);
    out.extend_from_slice(data);
    out.extend_from_slice(&crc32(&[kind, data]).to_be_bytes());
}

/// An RGBA8 PNG, uncompressed (stored deflate blocks). Valid for any reader; only for tools and
/// tests, where size does not matter.
pub fn encode_rgba(width: u32, height: u32, rgba: &[u8]) -> Vec<u8> {
    let row = width as usize * 4;
    let mut raw = Vec::with_capacity((row + 1) * height as usize);
    for y in 0..height as usize {
        raw.push(0);
        raw.extend_from_slice(&rgba[y * row..(y + 1) * row]);
    }
    let mut z = vec![0x78, 0x01];
    let blocks: Vec<&[u8]> = raw.chunks(65_535).collect();
    if blocks.is_empty() {
        z.extend_from_slice(&[1, 0, 0, 0xFF, 0xFF]);
    }
    for (i, blk) in blocks.iter().enumerate() {
        z.push(u8::from(i + 1 == blocks.len()));
        let len = blk.len() as u16;
        z.extend_from_slice(&len.to_le_bytes());
        z.extend_from_slice(&(!len).to_le_bytes());
        z.extend_from_slice(blk);
    }
    z.extend_from_slice(&adler32(&raw).to_be_bytes());
    let mut out = SIGNATURE.to_vec();
    let mut ihdr = Vec::with_capacity(13);
    ihdr.extend_from_slice(&width.to_be_bytes());
    ihdr.extend_from_slice(&height.to_be_bytes());
    ihdr.extend_from_slice(&[8, 6, 0, 0, 0]);
    chunk(&mut out, b"IHDR", &ihdr);
    chunk(&mut out, b"IDAT", &z);
    chunk(&mut out, b"IEND", &[]);
    out
}

// ---- writing (compressed) ------------------------------------------------------------------------

/// The PNG filter a row is written with (`0` none .. `4` Paeth): the one whose bytes, read as
/// signed, sum smallest (the usual heuristic).
fn filter_rows(rgba: &[u8], width: usize, height: usize) -> Vec<u8> {
    let row = width * 4;
    let mut raw = Vec::with_capacity((row + 1) * height);
    let zero = vec![0u8; row];
    let mut cand = vec![0u8; row];
    let mut best = vec![0u8; row];
    for y in 0..height {
        let cur = &rgba[y * row..(y + 1) * row];
        let up = if y == 0 { &zero[..] } else { &rgba[(y - 1) * row..y * row] };
        let mut best_kind = 0u8;
        let mut best_cost = u64::MAX;
        for kind in 0..5u8 {
            for i in 0..row {
                let a = if i >= 4 { cur[i - 4] } else { 0 };
                let b = up[i];
                let c = if i >= 4 { up[i - 4] } else { 0 };
                let pred = match kind {
                    0 => 0,
                    1 => a,
                    2 => b,
                    3 => ((a as u16 + b as u16) / 2) as u8,
                    _ => {
                        let p = a as i16 + b as i16 - c as i16;
                        let (pa, pb, pc) = ((p - a as i16).abs(), (p - b as i16).abs(), (p - c as i16).abs());
                        if pa <= pb && pa <= pc { a } else if pb <= pc { b } else { c }
                    }
                };
                cand[i] = cur[i].wrapping_sub(pred);
            }
            let cost: u64 = cand.iter().map(|&v| (v as i8).unsigned_abs() as u64).sum();
            if cost < best_cost {
                best_cost = cost;
                best_kind = kind;
                best.copy_from_slice(&cand);
            }
        }
        raw.push(best_kind);
        raw.extend_from_slice(&best);
    }
    raw
}

/// Bits out, least significant first, as deflate packs them.
struct BitOut {
    out: Vec<u8>,
    acc: u64,
    n: u32,
}

impl BitOut {
    fn put(&mut self, value: u32, bits: u32) {
        self.acc |= (value as u64) << self.n;
        self.n += bits;
        while self.n >= 8 {
            self.out.push(self.acc as u8);
            self.acc >>= 8;
            self.n -= 8;
        }
    }
    /// A Huffman code (sent most significant bit first).
    fn code(&mut self, code: u32, bits: u32) {
        let mut rev = 0;
        for i in 0..bits {
            rev |= ((code >> i) & 1) << (bits - 1 - i);
        }
        self.put(rev, bits);
    }
    fn finish(mut self) -> Vec<u8> {
        if self.n > 0 {
            self.out.push(self.acc as u8);
        }
        self.out
    }
}

/// A literal/length symbol in the fixed Huffman code.
fn fixed_lit(b: &mut BitOut, sym: u32) {
    match sym {
        0..=143 => b.code(0x30 + sym, 8),
        144..=255 => b.code(0x190 + sym - 144, 9),
        256..=279 => b.code(sym - 256, 7),
        _ => b.code(0xC0 + sym - 280, 8),
    }
}

/// `data` as one deflate block with the fixed Huffman codes, LZ77 over a 32 KiB window (hash
/// chains, a lazy match). Plain, but it packs flat-coloured pixel art well.
pub fn deflate_fixed(data: &[u8]) -> Vec<u8> {
    const WINDOW: usize = 32 * 1024;
    const HASH: usize = 1 << 15;
    const CHAIN: usize = 128;
    let mut b = BitOut { out: Vec::with_capacity(data.len() / 4), acc: 0, n: 0 };
    b.put(1, 1); // final block
    b.put(1, 2); // fixed codes
    let hash = |i: usize| -> usize {
        ((data[i] as usize) << 10 ^ (data[i + 1] as usize) << 5 ^ data[i + 2] as usize) & (HASH - 1)
    };
    let mut head = vec![usize::MAX; HASH];
    let mut prev = vec![usize::MAX; WINDOW];
    let insert = |head: &mut Vec<usize>, prev: &mut Vec<usize>, i: usize| {
        if i + 2 < data.len() {
            let h = hash(i);
            prev[i % WINDOW] = head[h];
            head[h] = i;
        }
    };
    let longest = |head: &Vec<usize>, prev: &Vec<usize>, i: usize| -> (usize, usize) {
        if i + 2 >= data.len() {
            return (0, 0);
        }
        let max = (data.len() - i).min(258);
        let (mut best_len, mut best_dist) = (0, 0);
        let mut cand = head[hash(i)];
        let mut steps = 0;
        while cand != usize::MAX && i - cand <= WINDOW && steps < CHAIN {
            if cand < i {
                let mut l = 0;
                while l < max && data[cand + l] == data[i + l] {
                    l += 1;
                }
                if l > best_len {
                    best_len = l;
                    best_dist = i - cand;
                    if l == max {
                        break;
                    }
                }
            }
            let next = prev[cand % WINDOW];
            if next == usize::MAX || next >= cand {
                break;
            }
            cand = next;
            steps += 1;
        }
        (best_len, best_dist)
    };
    let mut i = 0;
    while i < data.len() {
        let (len, dist) = longest(&head, &prev, i);
        if len >= 3 {
            // Lazy: a longer match one byte on is worth a literal first.
            insert(&mut head, &mut prev, i);
            let (next_len, _) = longest(&head, &prev, i + 1);
            if next_len > len + 1 {
                fixed_lit(&mut b, data[i] as u32);
                i += 1;
                continue;
            }
            let li = LEN_BASE.iter().rposition(|&base| base as usize <= len).unwrap();
            fixed_lit(&mut b, 257 + li as u32);
            b.put((len - LEN_BASE[li] as usize) as u32, LEN_EXTRA[li] as u32);
            let di = DIST_BASE.iter().rposition(|&base| base as usize <= dist).unwrap();
            b.code(di as u32, 5);
            b.put((dist - DIST_BASE[di] as usize) as u32, DIST_EXTRA[di] as u32);
            for k in 1..len {
                insert(&mut head, &mut prev, i + k);
            }
            i += len;
        } else {
            insert(&mut head, &mut prev, i);
            fixed_lit(&mut b, data[i] as u32);
            i += 1;
        }
    }
    fixed_lit(&mut b, 256);
    b.finish()
}

/// An RGBA8 PNG, filtered and compressed ([`deflate_fixed`]): what a model's texture is written
/// as when the mod shrinks it to send.
pub fn encode_rgba_compressed(width: u32, height: u32, rgba: &[u8]) -> Vec<u8> {
    let raw = filter_rows(rgba, width as usize, height as usize);
    let mut z = vec![0x78, 0x01];
    z.extend_from_slice(&deflate_fixed(&raw));
    z.extend_from_slice(&adler32(&raw).to_be_bytes());
    let mut out = SIGNATURE.to_vec();
    let mut ihdr = Vec::with_capacity(13);
    ihdr.extend_from_slice(&width.to_be_bytes());
    ihdr.extend_from_slice(&height.to_be_bytes());
    ihdr.extend_from_slice(&[8, 6, 0, 0, 0]);
    chunk(&mut out, b"IHDR", &ihdr);
    chunk(&mut out, b"IDAT", &z);
    chunk(&mut out, b"IEND", &[]);
    out
}

/// The smallest PNG this writer makes of an RGBA8 image: with 256 colours or fewer, an indexed
/// one (`PLTE`, and a `tRNS` for every entry so readers give 4 channels), each row unfiltered;
/// else [`encode_rgba_compressed`]. Pixel art often has a few dozen colours, and an index a
/// pixel packs several times smaller than four bytes.
pub fn encode_rgba_best(width: u32, height: u32, rgba: &[u8]) -> Vec<u8> {
    let mut palette: Vec<[u8; 4]> = Vec::new();
    let mut index = std::collections::HashMap::new();
    let mut indices = Vec::with_capacity(rgba.len() / 4);
    for px in rgba.chunks_exact(4) {
        let c = [px[0], px[1], px[2], px[3]];
        let i = *index.entry(c).or_insert_with(|| {
            palette.push(c);
            palette.len() - 1
        });
        if i > 255 {
            return encode_rgba_compressed(width, height, rgba);
        }
        indices.push(i as u8);
    }
    let w = width as usize;
    let mut raw = Vec::with_capacity((w + 1) * height as usize);
    for row in indices.chunks(w.max(1)) {
        raw.push(0);
        raw.extend_from_slice(row);
    }
    let mut z = vec![0x78, 0x01];
    z.extend_from_slice(&deflate_fixed(&raw));
    z.extend_from_slice(&adler32(&raw).to_be_bytes());
    let mut out = SIGNATURE.to_vec();
    let mut ihdr = Vec::with_capacity(13);
    ihdr.extend_from_slice(&width.to_be_bytes());
    ihdr.extend_from_slice(&height.to_be_bytes());
    ihdr.extend_from_slice(&[8, 3, 0, 0, 0]);
    chunk(&mut out, b"IHDR", &ihdr);
    let plte: Vec<u8> = palette.iter().flat_map(|c| [c[0], c[1], c[2]]).collect();
    let trns: Vec<u8> = palette.iter().map(|c| c[3]).collect();
    chunk(&mut out, b"PLTE", &plte);
    chunk(&mut out, b"tRNS", &trns);
    chunk(&mut out, b"IDAT", &z);
    chunk(&mut out, b"IEND", &[]);
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn round_trip() {
        let px: Vec<u8> = (0..5 * 3 * 4).map(|i| (i * 7) as u8).collect();
        let png = encode_rgba(5, 3, &px);
        let (h, back) = decode(&png, 1 << 20).unwrap();
        assert_eq!((h.width, h.height), (5, 3));
        assert_eq!(back, px);
    }

    #[test]
    fn indexed_round_trip() {
        // A few colours, one see-through: written indexed, read back the same.
        let (w, h) = (23u32, 11u32);
        let colours = [[0, 0, 0, 0], [255, 118, 102, 255], [255, 255, 255, 255], [20, 30, 40, 128]];
        let px: Vec<u8> = (0..w * h).flat_map(|i| colours[(i * 7 / 5 % 4) as usize]).collect();
        let png = encode_rgba_best(w, h, &px);
        assert_eq!(png[25], 3, "colour type: indexed");
        let (hd, back) = decode(&png, 1 << 20).unwrap();
        assert_eq!((hd.width, hd.height), (w, h));
        assert_eq!(back, px);
        // Over 256 colours: RGBA.
        let many: Vec<u8> = (0..300u32).flat_map(|i| [i as u8, (i >> 8) as u8, 7, 255]).collect();
        let png = encode_rgba_best(300, 1, &many);
        assert_eq!(png[25], 6);
        assert_eq!(decode(&png, 1 << 20).unwrap().1, many);
    }

    #[test]
    fn compressed_round_trip() {
        // Flat areas, a gradient and noise: every filter and both literals and matches.
        let (w, h) = (37u32, 29u32);
        let mut px = Vec::new();
        let mut seed = 12345u32;
        for y in 0..h {
            for x in 0..w {
                seed = seed.wrapping_mul(1_103_515_245).wrapping_add(12345);
                let noise = (seed >> 16) as u8;
                let v = if x < 12 { [200, 30, 30, 255] } else if y < 10 { [x as u8 * 6, y as u8 * 8, 99, 255] } else { [noise, noise / 2, 7, noise] };
                px.extend_from_slice(&v);
            }
        }
        let png = encode_rgba_compressed(w, h, &px);
        let (hd, back) = decode(&png, 1 << 20).unwrap();
        assert_eq!((hd.width, hd.height), (w, h));
        assert_eq!(back, px);
        assert!(png.len() < encode_rgba(w, h, &px).len());
        // Long runs (matches up to 258, distances far back).
        let flat = vec![7u8; 300 * 300 * 4];
        let png = encode_rgba_compressed(300, 300, &flat);
        assert_eq!(decode(&png, 1 << 20).unwrap().1, flat);
        assert!(png.len() < 5000, "{}", png.len());
        assert_eq!(inflate(&deflate_fixed(&[]), 10).unwrap(), Vec::<u8>::new());
    }
}
