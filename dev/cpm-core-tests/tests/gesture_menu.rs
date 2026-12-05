//! The gesture menu's layout and clicks (`cpm_horizon/src/menu.rs`).

#[allow(dead_code)]
#[path = "../../../cpm_horizon/src/menu.rs"]
mod menu;

use cpm_core::anim::{AnimSet, ButtonKind, ButtonState, Clip, Cond, Gesture, GestureKind, Interp, Pose, Target, CHANNELS};
use cpm_core::Engine;

fn clip() -> Clip {
    let mut ch: [Vec<f32>; CHANNELS] = std::array::from_fn(|_| vec![0.0]);
    ch[3] = vec![10.0];
    Clip {
        components: vec![10],
        targets: vec![Target::Cube(0)],
        frames: 1,
        duration_ms: 1000,
        priority: 0,
        additive: false,
        must_finish: false,
        interp: Interp::NoInterpolate,
        dynamic: false,
        channels: vec![ch],
        show: vec![vec![true]],
        present: vec![[false, true, false, false, false]],
    }
}

fn engine() -> Engine {
    let wave = Gesture {
        name: "wave".into(),
        kind: GestureKind::Gesture,
        looping: true,
        clips: vec![clip()],
        cond: Some(Cond::Gesture(4)),
        ..Default::default()
    };
    let set = AnimSet {
        poses: vec![(Pose::Custom("sit".into()), clip())],
        gestures: vec![wave],
        pose_ids: vec![("sit".into(), 2)],
        ..Default::default()
    };
    Engine::new(set)
}

#[test]
fn buttons_fit_the_screen_and_pages_turn() {
    // A small GUI (a 854x480 window at GUI scale 2): 3 columns, 7 rows.
    let shown: Vec<usize> = (0..30).collect();
    let l = menu::layout([0.0, 0.0, 427.0, 240.0], &shown, 0);
    let buttons: Vec<_> = l.items.iter().filter(|(_, h)| matches!(h, menu::Hit::Button(_))).collect();
    assert_eq!(buttons.len(), 21);
    assert_eq!(l.pages, 2);
    for (r, _) in &l.items {
        assert!(r[0] >= 0.0 && r[0] + r[2] <= 427.0 && r[1] >= 0.0 && r[1] + r[3] <= 240.0, "{r:?}");
    }
    let l2 = menu::layout([0.0, 0.0, 427.0, 240.0], &shown, 5);
    assert_eq!(l2.page, 1);
    assert!(l2.items.iter().any(|(_, h)| *h == menu::Hit::Button(29)));
}

#[test]
fn clicks_play_poses_and_gestures() {
    let mut e = engine();
    let shown = menu::shown(e.buttons());
    assert_eq!(shown.len(), 2);
    let l = menu::layout([0.0, 0.0, 427.0, 240.0], &shown, 0);
    for (r, h) in &l.items {
        if let menu::Hit::Button(i) = h {
            let at = [r[0] + 5.0, r[1] + 5.0];
            assert_eq!(menu::hit(&l, at).map(|x| x.0), Some(*h));
            menu::press(&mut e, *i, *r, at, false, 0);
            assert_eq!(e.button_state(*i), ButtonState::Active(true));
            let kind = &e.buttons()[*i].kind;
            assert!(matches!(kind, ButtonKind::CustomPose | ButtonKind::Gesture));
        }
    }
    assert_eq!(&e.sync_data()[..2], &[2, 4]);
}
