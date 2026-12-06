//! The gesture menu (CPM's `GestureGui`): the player's own model's buttons (custom poses,
//! gestures, toggles, sliders and dropdowns) on a screen of this mod's own
//! (`host.mod_screen_open`). A click acts on the model's animation engine at once; what it
//! changes reaches the server (and so the other players) on the next tick, as CPM's own
//! `GestureC2S` data.

use cpm_core::anim::{AnimButton, ButtonKind, ButtonState};
use cpm_core::Engine;

/// A button's size and the gap between buttons, in GUI pixels.
const W: f32 = 132.0;
const H: f32 = 20.0;
const GAP: f32 = 4.0;
/// The space over the grid (title) and under it (the bottom row).
const TOP: f32 = 34.0;
const BOTTOM: f32 = 34.0;

/// What a place on the menu does.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Hit {
    /// The engine's button `i`.
    AnimButton(usize),
    ResetPose,
    ResetGesture,
    Done,
    PrevPage,
    NextPage,
}

/// The menu laid out on a GUI `rect` (`[x, y, w, h]`): each place with what it does.
pub struct Layout {
    pub items: Vec<([f32; 4], Hit)>,
    /// The page shown (clamped) and how many there are.
    pub page: usize,
    pub pages: usize,
}

/// The buttons the menu lists: the model's visible ones, in its order (`GestureGui` leaves out
/// hidden, command-controlled and property buttons).
pub fn shown(buttons: &[AnimButton]) -> Vec<usize> {
    (0..buttons.len()).filter(|&i| !buttons[i].hidden).collect()
}

pub fn layout(rect: [f32; 4], shown: &[usize], page: usize) -> Layout {
    let [x0, y0, w, h] = rect;
    let cols = (((w - 20.0 + GAP) / (W + GAP)).floor() as usize).clamp(1, 4);
    let rows = (((h - TOP - BOTTOM + GAP) / (H + GAP)).floor() as usize).max(1);
    let per_page = cols * rows;
    let pages = shown.len().div_ceil(per_page).max(1);
    let page = page.min(pages - 1);
    let grid_w = cols as f32 * (W + GAP) - GAP;
    let left = x0 + ((w - grid_w) / 2.0).floor();
    let mut items = Vec::new();
    for (n, &i) in shown.iter().skip(page * per_page).take(per_page).enumerate() {
        let (c, r) = (n % cols, n / cols);
        items.push(([left + c as f32 * (W + GAP), y0 + TOP + r as f32 * (H + GAP), W, H], Hit::AnimButton(i)));
    }
    // The bottom row: page arrows (when there is more than one page) around the three actions.
    let y = y0 + h - BOTTOM + 7.0;
    let bw = 96.0;
    let row_w = 3.0 * bw + 2.0 * GAP;
    let mut x = x0 + ((w - row_w) / 2.0).floor();
    if pages > 1 {
        items.push(([x - GAP - H, y, H, H], Hit::PrevPage));
        items.push(([x + row_w + GAP, y, H, H], Hit::NextPage));
    }
    for hit in [Hit::ResetPose, Hit::ResetGesture, Hit::Done] {
        items.push(([x, y, bw, H], hit));
        x += bw + GAP;
    }
    Layout { items, page, pages }
}

/// What is at `at` on the layout.
pub fn hit(l: &Layout, at: [f32; 2]) -> Option<(Hit, [f32; 4])> {
    l.items.iter().find(|(r, _)| inside(*r, at)).map(|(r, h)| (*h, *r))
}

fn inside(r: [f32; 4], p: [f32; 2]) -> bool {
    p[0] >= r[0] && p[0] < r[0] + r[2] && p[1] >= r[1] && p[1] < r[1] + r[3]
}

/// A click on button `i` of `engine`: `at` is where in its `rect` (a slider takes the value
/// there), `back` a right click (a dropdown goes to the option before).
pub fn press(engine: &mut Engine, i: usize, rect: [f32; 4], at: [f32; 2], back: bool, now_ms: u64) {
    let Some(b) = engine.buttons().get(i).cloned() else { return };
    match &b.kind {
        ButtonKind::Slider { max } => {
            let f = ((at[0] - rect[0] - 2.0) / (rect[2] - 4.0)).clamp(0.0, 1.0);
            engine.set_value(i, (f * *max as f32).round() as u8);
        }
        ButtonKind::Dropdown { options } => {
            let n = options.len().max(1);
            let cur = match engine.button_state(i) {
                ButtonState::Selected(s) => s,
                _ => 0,
            };
            engine.select(i, if back { (cur + n - 1) % n } else { (cur + 1) % n });
        }
        _ => engine.press(i, now_ms),
    }
}

/// The scroll wheel over the menu: a slider under the pointer moves a step, else the page turns.
pub fn scroll(engine: &mut Engine, l: &Layout, at: [f32; 2], up: bool) -> Option<usize> {
    if let Some((Hit::AnimButton(i), _)) = hit(l, at)
        && let Some(ButtonKind::Slider { max }) = engine.buttons().get(i).map(|b| b.kind.clone())
    {
        let v = match engine.button_state(i) {
            ButtonState::Value(v) => v,
            _ => 0,
        };
        let step = (max / 20).max(1);
        engine.set_value(i, if up { v.saturating_add(step).min(max) } else { v.saturating_sub(step) });
        return None;
    }
    Some(if up { l.page.saturating_sub(1) } else { (l.page + 1).min(l.pages - 1) })
}

/// A button's label and how full it is drawn (a slider's value; 1 for an active pose, gesture
/// or toggle), as the menu shows it.
pub fn label(b: &AnimButton, state: ButtonState) -> (String, Option<f32>, bool) {
    match (&b.kind, state) {
        (ButtonKind::Slider { max }, ButtonState::Value(v)) => {
            let pct = if *max == 0 { 0 } else { (v as u32 * 100 / *max as u32) as u8 };
            (format!("{}: {pct}%", b.name), Some(if *max == 0 { 0.0 } else { v as f32 / *max as f32 }), false)
        }
        (ButtonKind::Dropdown { options }, ButtonState::Selected(s)) => {
            let opt = options.get(s).map(String::as_str).filter(|o| !o.is_empty()).unwrap_or("none");
            (format!("{}: {opt}", b.name), None, false)
        }
        (ButtonKind::Toggle, ButtonState::Active(on)) => {
            (format!("{}: {}", b.name, if on { "on" } else { "off" }), None, on)
        }
        (_, ButtonState::Active(on)) => (b.name.clone(), None, on),
        _ => (b.name.clone(), None, false),
    }
}

/// The bottom row's labels.
pub fn action_label(h: Hit) -> &'static str {
    match h {
        Hit::ResetPose => "Reset pose",
        Hit::ResetGesture => "Reset gesture",
        Hit::Done => "Done",
        Hit::PrevPage => "<",
        Hit::NextPage => ">",
        Hit::AnimButton(_) => "",
    }
}
