# cpm_horizon port notes

API only (no mixins). Built for Nightly 2026-11-22 (f1bb66f, mods API 0.2).

- `src/cpm-core/`: Scrapper1824's cpm-core (8ba0d94, MIT), vendored with no dependencies. glam,
  png and base64 are replaced by `glam.rs`, `png.rs` and `base64.rs`, and the `.cpmproject`
  reader and the skin codec sit behind features that are off. `format::data_block` was added:
  it gives the bytes the server is sent. The full test suite (295 tests, with the original
  crates as dev-dependencies) is in `dev/cpm-core-tests`.
- `src/net.rs`: CPM's `cpm_net` protocol (hello, get_skin, set_skin, rec_evt), with NBT and
  modified UTF-8.
- `src/sheet.rs`: packs every model's texture into the `mod_image` slot (1024x1024) and turns
  posed boxes into `quad`s on `horizon/modimage`.
- `src/lib.rs`: the hooks.
  - `client_packet`: receives models.
  - `client_tick_pre`: J, K and G keys, loading, sending, gesture sync, chat notice.
  - `render_frame_pre`: uploads the sheet.
  - `render_player_pre`: hides the six vanilla parts and draws the model.
  - `render_gui_post`: the "N CPM models ready - press [K]" box.
  - `render_arm`: the model's arm in first person.
  - `screen_render_post` and the screen mouse hooks: the gesture menu.
- `src/menu.rs`: the gesture menu's layout and clicks (G).
- `src/links.rs`: link models saved into `player_models/links/`.
- `src/send.rs`: makes a model fit the 32 KB packet limit.

Known limits of 0.3.2:
- No models that use the player's own skin: the mod API doesn't give mods the skin's pixels.
- Link models are not downloaded: the mod API has no web access, so the player saves the page
  into `player_models/links/` once (see README.md).
- A model sent to the server must fit Horizon's 32,767-byte packet limit: textures are packed
  again, then halved only if that is still too big (`src/send.rs`).
- In first person the model's arm shows only with an empty main hand or a map, as vanilla.
- It shares the one `mod_image` slot with World Map and Atlas.
