# Customizable Player Models for Horizon (unofficial)

Custom player models from Customizable Player Models (CPM) `.cpmmodel` files, on Horizon's mod
API. Players with the Java CPM mod see your model, and you see theirs, on a server with the CPM
plugin.

## Your model

1. Put `.cpmmodel` files in `player_models` in your game folder
   (`%APPDATA%\horizon\player_models`).
2. Press **J** in game to go through them, then back to none (vanilla).

You see it in third person (F5), and its arm in first person. Other players see it too. A model over 32 KB is sent to others
packed smaller, with its texture halved only if it still doesn't fit. You always see it in full.

## Other players' models

Other players' models show as soon as they load. Press **K** to hide them, and again to show
them, until you leave the server.

To have them hidden until you press K instead, turn off **Show other players' models
automatically** on this mod's page in Options > Mods. A notice then says "N CPM models ready -
press [K]" when some are ready.

## Gestures, poses and toggles

Press **G** to open the gesture menu for your own model. It lists what the model's creator put in
CPM's gesture menu:

- **Poses** (such as sitting): click to take the pose, and again to leave it.
- **Gestures** (such as waving): click to play. A one-shot gesture stops when it has played, and
  a looping one stops when you click it again.
- **Toggles** (on/off parts, such as an outfit): click to switch.
- **Sliders**: click where you want the value, or use the mouse wheel over one.
- **Dropdowns**: left-click for the next option, right-click for the one before.

**Reset pose** and **Reset gesture** clear them. **Done** or Escape closes the menu. On a server
with the CPM plugin, other players see your poses, gestures and toggles (Java CPM players too).
You see theirs on their models. The choices last until you leave the server or change models.

## Link models (models stored on the web)

Some Java players keep their model on the web: a GitHub Gist or repository, Pastebin, CPM's
paste site, or the CPM model store. The server then sends only its address. This mod can't
download anything (Horizon doesn't let mods), so you download it yourself, once:

1. With other players' models shown, chat says "*Name*'s model is stored on the web …".
2. Click **[open its page]**. The game asks before opening your browser. Only CPM's own sites
   are offered.
3. In the browser, save the page with **Ctrl+S** into the links folder
   (`%APPDATA%\horizon\player_models\links`). Click **[the links folder]** in chat to copy
   its path. Keep the file name shown in chat (click it to copy it).
4. Within a few seconds the model shows. The saved file stays there, so the model shows by
   itself from then on.

The mod only uses a saved file that really is that player's model data: anything else, such as
an error page, is ignored. If only one link model is waiting, a page saved under another name
is accepted too, and the mod renames it. A creator's UUID lock is still followed.

## Keys

- **J**: next model of your own.
- **K**: hide or show other players' models (until you leave).
- **G**: the gesture menu (your model's poses, gestures and toggles).

Both can be changed in Options > Controls.

## Credits

Customizable Player Models by tom5454 (MIT). Rust model reader by Scrapper1824 (MIT). Horizon mod
API port by Zeropainter2386.
