# Customizable Player Models for Horizon (unofficial)

A Horizon client mod that shows custom player models from
[Customizable Player Models](https://github.com/tom5454/CustomPlayerModels) (CPM) `.cpmmodel`
files. On a server with the CPM plugin, players with the Java CPM mod see your model, and you see
theirs: poses, gestures and toggles included.

It uses Horizon's mod API only (no mixins). Built for **Horizon Nightly 2026-12-04**
(8c40222, mod API 0.2). For Nightly 2026-11-22 use version 0.3.2.

Unofficial: not made or supported by tom5454 or the Horizon team.

## Screenshots

| Front | Back |
| --- | --- |
| ![A custom CPM model in third person, from the front](docs/screenshots/model-front.jpg) | ![The same model from behind, with its tail](docs/screenshots/model-back.jpg) |

![The gesture menu (G): the model's poses, toggles and sliders](docs/screenshots/gesture-menu.jpg)

The model shown is [Mantled Beast](https://cpmmodels.tom5454.com/project/mantledbeast)
(Padparadscha variant), edited and retextured by
[VelocidromePlays](https://cpmmodels.tom5454.com/user/VelocidromePlays), based on the original
CPM model [Synth](https://cpmmodels.tom5454.com/project/synth) by Azrann-AVANA. The species (Va'ji)
was created by Honeymoss. The model itself is not included in this repository: its author does
not allow redistribution, and the mod ships no models.

## Install

1. Download `cpm_horizon-<version>.hmod` from [Releases](../../releases).
2. Put it in `%APPDATA%\horizon\horizon-native-mods\` (remove any older `cpm_horizon-*.hmod`).
3. Enable it: add the line `mod.cpm_horizon:true` to `%APPDATA%\horizon\horizon-mods.txt` (or
   turn it on in the launcher's Mods list).
4. In the launcher, **Mods > Build**, then play.

## Your model

1. Put `.cpmmodel` files (exported from the CPM editor) in `%APPDATA%\horizon\player_models`.
2. Press **J** in game to go through them, then back to none (vanilla). The choice is remembered.

You see it in third person (F5), and its arm in first person (with an empty hand or a map).
Other players see it too. A model over 32 KB is sent to others packed smaller, with its texture
halved only if it still doesn't fit; you always see it in full.

## Other players' models

They show as soon as they load. Press **K** to hide them, and again to show them, until you
leave the server. To keep them hidden until you press K, turn off **Show other players' models
automatically** on this mod's page in Options > Mods.

A creator's UUID lock is followed: a locked model shows only on the player it is locked to.

## Gestures, poses and toggles

Press **G** for your model's gesture menu (what its creator put in CPM's gesture menu):

- **Poses** (such as sitting): click to take the pose, again to leave it.
- **Gestures** (such as waving): click to play.
- **Toggles** (on/off parts): click to switch.
- **Sliders**: click where you want the value, or scroll over one.
- **Dropdowns**: left-click for the next option, right-click for the one before.

**Reset pose** and **Reset gesture** clear them; **Done** or Escape closes the menu. On a server
with the CPM plugin, other players see your choices (Java CPM players too), and you see theirs.

## Link models (models stored on the web)

Some players keep their model on the web (GitHub Gist or repository, Pastebin, CPM's paste site
or model store), and the server sends only its address. Horizon doesn't let mods download
anything, so you save it yourself, once:

1. Chat says "*Name*'s model is stored on the web …".
2. Click **[open its page]** (only CPM's own hosts are offered; the game asks first).
3. Save the page with **Ctrl+S** into `%APPDATA%\horizon\player_models\links`, keeping the file
   name chat shows (click it to copy it).
4. Within a few seconds the model shows, and from then on by itself.

Only a file that really is that player's model data is used; anything else is ignored.

## Keys

| Key | Does |
| --- | --- |
| J | Next model of your own |
| K | Hide or show other players' models |
| G | Gesture menu |

All can be changed in Options > Controls.

## Limits

- Models that use the player's own skin as their texture are not supported (the mod API doesn't
  give mods the skin's pixels).
- Link models need the one manual save above.
- Holding an item in first person shows only the item, as in vanilla.
- The mod uses Horizon's one shared mod image slot, so it can conflict with other mods that draw
  with it.

## Building from source

The mod is in [`cpm_horizon/`](cpm_horizon): a Horizon mod folder (`horizon-mod.toml`,
`Cargo.toml`, `Cargo.lock`, `src/`, `assets/`). The model reader is a dependency-free copy of
Scrapper1824's cpm-core in `cpm_horizon/src/cpm-core`.

- Pack it into a `.hmod`: `python tools/pack_hmod.py cpm_horizon out/cpm_horizon.hmod`. The
  launcher compiles it on **Mods > Build**.
- Tests: `cd dev/cpm-core-tests && cargo test` runs cpm-core's suite and the mod's own
  sheet, send, link and menu tests. Tests that need sample models skip themselves unless you
  put your own in `dev/cpm-core-tests/tests/samples` (see the README there). Never commit
  other people's models.

[`cpm_horizon/PORT-NOTES.md`](cpm_horizon/PORT-NOTES.md) says where each part lives, and
[`CHANGELOG.md`](CHANGELOG.md) what each version changed.

## Credits and license

- **Customizable Player Models** by tom5454 (MIT): the `.cpmmodel` format and the `cpm_net`
  protocol.
- **cpm-core** by Scrapper1824 (MIT): the Rust model reader and posing.
- **Horizon port** by Zeropainter2386.

MIT: see [LICENSE](LICENSE) and [NOTICE](NOTICE).
