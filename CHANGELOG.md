# Changelog

All versions are on the mod API alone (no mixins). 0.4.0 and later are built for Horizon Nightly
2026-12-04 (8c40222); 0.3.2 and earlier for Nightly 2026-11-22 (f1bb66f), both mod API 0.2.

## 0.4.1
- Riding: models now sit in boats, minecarts and on mounts, for you and for other players, and a
  model's own riding animation plays. 0.4.0 asked the game whether a player is a passenger, which
  only a server answers, so on a client everyone stood up in their boat. 0.4.1 reads the player's
  vehicle, which the client knows.

## 0.4.0
- Built for **Horizon Nightly 2026-12-04** (`8c40222`). The launcher refuses earlier versions on 12-04 ("made by an older tool"); this one is pinned to 12-04 and carries `uses.json` (made by Horizon's `cargo horizon-mod build`), so later Nightlies can build it without a rebuild while the API items it uses stay unchanged.
- Players still on Nightly 2026-11-22 keep 0.3.2.
- Internal renames (`Reader` → `ByteReader`, `Button` → `AnimButton`/`ExportButton`, `Corners` → `CubeCorners`, `Effect::Item` → `Effect::HeldItem`) and the vector maths written out instead of a macro, so the launcher's API scan doesn't take the mod's own types for the API's. No behaviour change.
- Compiled and unit-tested against the 12-04 SDK; not yet tested in game on 12-04.

## 0.3.2
- First person: with an empty main hand, or under a held map, your model's arm replaces the
  vanilla arm, as Java CPM draws it. With no model, the vanilla arm shows.

## 0.3.1
- Other players' models now really follow the player's size (`minecraft:scale`). 0.2.7 read a
  size the client only knows for the local player; 0.3.1 reads it from the player's box.
- The log names each player's scale when it is read or changes.
- A UUID-lock log line no longer appears before the player's name is known.

## 0.3.0
- **G** opens the gesture menu: your model's poses, gestures, toggles, sliders and dropdowns.
- On a server with the CPM plugin, what you pick there is sent as CPM's own gesture data, so
  other players (Java CPM too) see it, and you see theirs.

## 0.2.8
- New setting in Options > Mods: **Show other players' models automatically** (on by default).
  K still hides and shows them.

## 0.2.7
- Models, their held and head items and the name tag follow the player's size.

## 0.2.6
- Other players' UUID-locked models show (the lock is matched through the tab list).

## 0.2.5
- Link models: a model stored on the web is read from `player_models/links/` once the player
  has saved its page there. Chat offers the page (CPM's own hosts only) and the file name.

## 0.2.4
- A model sent to others keeps its full texture when it can (textures are packed again as
  indexed PNGs); halving is the last resort.
- A model with a cape part but no cape texture no longer shows CPM's "CAPE" placeholder to Java
  players.

## 0.2.3
- Item use poses: bow, crossbow, eating and drinking, shield, spyglass, goat horn, trident,
  brush, spear; attack swing.

## 0.2.2
- A model over Horizon's 32 KB packet limit is sent with its texture made smaller until it fits.
  You still see your own model in full.

## 0.2.0
- Animation: walking, head look, sneaking, gliding, sleeping, climbing, falling, the model's own
  animations and animated textures.

## 0.1.1
- Armour, the elytra, held items and head items are drawn on the model; name tags float over it.

## 0.1.0
- First version: static models from `.cpmmodel` files (J), other players' models from servers
  with the CPM plugin (K).
