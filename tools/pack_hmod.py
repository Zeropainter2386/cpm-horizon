"""Packs a new-format mod folder into a .hmod: the flat layout of docs/modding (horizon-mod.toml,
Cargo.toml, Cargo.lock, src/ with the local engine crate in src/engine/, assets/), file entries
only, deflate, `/` separators. Build outputs and the SDK copy (target/, .horizon/) are left out,
and anything else a package refuses (code outside src/) stops it.

Usage: python -I pack_hmod.py FOLDER OUT.hmod
"""
import os, sys, zipfile

folder, out = sys.argv[1], sys.argv[2]
skip_dirs = {"target", ".horizon", ".git"}
skip_files = {"PORT-NOTES.md"}  # notes for the authors, kept beside the package
need = ["horizon-mod.toml", "Cargo.toml", "Cargo.lock", "src/lib.rs"]
missing = [n for n in need if not os.path.isfile(os.path.join(folder, n))]
if missing:
    sys.exit("missing: " + ", ".join(missing))
entries = []
for dirpath, dirs, files in os.walk(folder):
    dirs[:] = [d for d in dirs if d not in skip_dirs]
    for name in files:
        if name in skip_files:
            continue
        path = os.path.join(dirpath, name)
        entries.append((os.path.relpath(path, folder).replace(os.sep, "/"), path))
entries.sort()
root_docs = ("README", "LICENSE", "LICENCE", "COPYING", "NOTICE")
allowed = lambda n: (n in ("horizon-mod.toml", "Cargo.toml", "Cargo.lock", "icon.png")
                     or ("/" not in n and n.startswith(root_docs))
                     or n.startswith(("assets/", "data/"))
                     or (n.startswith("src/") and n.endswith((".rs", ".toml"))))
refused = [n for n, _ in entries if not allowed(n)]
if refused:
    sys.exit("not allowed in a .hmod: " + ", ".join(refused))
with zipfile.ZipFile(out, "w", zipfile.ZIP_DEFLATED) as z:
    for rel, path in entries:
        z.write(path, rel)
print(out, len(entries), "files")
