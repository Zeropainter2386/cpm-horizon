//! CPM "link models": a model whose data the server sends is only an address (`loader:path`),
//! and CPM downloads the model from it. The mod API can't download anything, so the player
//! does: the mod names the page (a chat link the game asks about before opening it), the
//! player saves it into `player_models/links/`, and the mod reads it from there, from then on
//! too (the file is the cache).
//!
//! Only CPM's own loaders are known (`ModelDefinitionLoader.LOADERS`), each with its one host:
//! a link to anywhere else is not offered.

use std::path::{Path, PathBuf};

/// A saved file bigger than this is not read (CPM's own cap on a link is far smaller).
pub const MAX_FILE: u64 = 1 << 20;

/// CPM's loaders: the prefix, and where the data is (`HttpResourceLoader.createURL`).
const LOADERS: [(&str, &str, &str); 5] = [
    ("git", "https://gist.githubusercontent.com/", "/raw"),
    ("gh", "https://raw.githubusercontent.com/", ""),
    ("p", "https://paste.tom5454.com/raw/", ""),
    ("pb", "https://pastebin.com/raw/", ""),
    ("ms", "https://cdn-cpmmodels.tom5454.com/content/", ""),
];

/// `link` split into its loader and path, if the loader is one of CPM's and the path is plain
/// (letters, digits, `-`, `_`, `.`, `/`; no `..`, nothing that could change the host).
fn parts(link: &str) -> Option<(usize, &str)> {
    let (loader, path) = link.split_once(':')?;
    let i = LOADERS.iter().position(|(l, _, _)| *l == loader)?;
    let plain = !path.is_empty()
        && path.len() <= 200
        && !path.starts_with('/')
        && !path.contains("..")
        && path.bytes().all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_' | b'.' | b'/'));
    plain.then_some((i, path))
}

/// The web address of `link`'s data, for one of CPM's loaders.
pub fn url(link: &str) -> Option<String> {
    let (i, path) = parts(link)?;
    let (_, before, after) = LOADERS[i];
    Some(format!("{before}{path}{after}"))
}

/// The name the saved page has in the links folder: the link, with `:` and `/` as `_`.
pub fn file_name(link: &str) -> Option<String> {
    parts(link)?;
    Some(format!("{}.txt", link.replace([':', '/'], "_")))
}

pub fn dir(models: &Path) -> PathBuf {
    models.join("links")
}

/// A saved page as the linked part's data: base64 text, as CPM's hosts serve it (whitespace a
/// browser adds is dropped), or the data itself (it starts `0x53`).
pub fn decode(bytes: &[u8]) -> Option<Vec<u8>> {
    if bytes.first() == Some(&0x53) {
        return Some(bytes.to_vec());
    }
    let text: Vec<u8> = bytes.iter().copied().filter(|b| !b.is_ascii_whitespace()).collect();
    let data = cpm_core::base64::STANDARD.decode(&text).ok()?;
    (data.first() == Some(&0x53)).then_some(data)
}

fn read(path: &Path) -> Option<Vec<u8>> {
    let meta = std::fs::metadata(path).ok()?;
    if !meta.is_file() || meta.len() > MAX_FILE {
        return None;
    }
    decode(&std::fs::read(path).ok()?)
}

/// `link`'s data from the links folder `dir`: the file named for it ([`file_name`]). Else,
/// when `only` (it is the one link waiting), a file saved under another name that isn't any
/// known link's and whose data `fits` (it makes the model, checksum and all) is taken, and
/// renamed for the link so it's found from then on.
pub fn find(dir: &Path, link: &str, only: bool, fits: &dyn Fn(&[u8]) -> bool) -> Option<Vec<u8>> {
    let name = file_name(link)?;
    let path = dir.join(&name);
    if let Some(data) = read(&path) {
        return fits(&data).then_some(data);
    }
    if !only {
        return None;
    }
    let mut others: Vec<PathBuf> = std::fs::read_dir(dir)
        .ok()?
        .flatten()
        .map(|e| e.path())
        .filter(|p| !p.file_name().and_then(|n| n.to_str()).is_some_and(is_link_file))
        .collect();
    others.sort();
    for other in others {
        if let Some(data) = read(&other)
            && fits(&data)
        {
            let _ = std::fs::rename(&other, &path);
            return Some(data);
        }
    }
    None
}

/// A file already named for some link ([`file_name`]).
fn is_link_file(name: &str) -> bool {
    LOADERS.iter().any(|(l, _, _)| name.starts_with(&format!("{l}_"))) && name.ends_with(".txt")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn urls_only_for_cpm_hosts() {
        assert_eq!(url("git:someone/abc123").as_deref(), Some("https://gist.githubusercontent.com/someone/abc123/raw"));
        assert_eq!(url("gh:a/b/main/m.txt").as_deref(), Some("https://raw.githubusercontent.com/a/b/main/m.txt"));
        assert_eq!(url("p:Xy12").as_deref(), Some("https://paste.tom5454.com/raw/Xy12"));
        assert_eq!(url("pb:Xy12").as_deref(), Some("https://pastebin.com/raw/Xy12"));
        assert_eq!(url("ms:a/b").as_deref(), Some("https://cdn-cpmmodels.tom5454.com/content/a/b"));
        for bad in ["local:x", "http:evil.example/x", "p:../x", "p:/x", "p:a?b", "p:a@evil.example", "p:", "nolink"] {
            assert_eq!(url(bad), None, "{bad}");
        }
        assert_eq!(file_name("gh:a/b/main/m.txt").as_deref(), Some("gh_a_b_main_m.txt.txt"));
    }

    #[test]
    fn decodes_what_the_hosts_serve() {
        let data = vec![0x53, 1, 2, 3];
        let text = cpm_core::base64::STANDARD.encode(&data);
        assert_eq!(decode(text.as_bytes()), Some(data.clone()));
        assert_eq!(decode(format!("{text}\r\n").as_bytes()), Some(data.clone()));
        assert_eq!(decode(&data), Some(data));
        assert_eq!(decode(b"<html>not a model</html>"), None);
    }
}
