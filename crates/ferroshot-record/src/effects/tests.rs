use super::*;
use crate::{Modifiers, MouseButton, Point};
use ferroshot_core::settings::recording::{Anchor, KeyFilter, KeyStyle};

const MS: Duration = Duration::from_millis(1);

fn renderer(cursor: CursorEffects, keys: KeyOverlay) -> Renderer {
    Renderer::new(cursor, keys, Rect::new(0, 0, 800, 600), 1.0)
}

fn shown(anchor: Anchor) -> KeyOverlay {
    KeyOverlay {
        show: true,
        anchor,
        ..KeyOverlay::default()
    }
}

fn event(at: Duration, kind: InputKind) -> InputEvent {
    InputEvent { at, kind }
}

fn key(label: &str, ctrl: bool, pressed: bool) -> InputKind {
    InputKind::Key {
        label: label.into(),
        modifiers: Modifiers {
            ctrl,
            ..Modifiers::default()
        },
        pressed,
    }
}

fn click(at: Duration) -> InputEvent {
    let kind = InputKind::Button {
        button: MouseButton::Left,
        pressed: true,
        at: Point { x: 100, y: 100 },
    };
    event(at, kind)
}

#[test]
fn shortcuts_only_hides_text_keys() {
    let allowed = |kind: &InputKind| visible_key(KeyFilter::ShortcutsOnly, kind);
    assert!(!allowed(&key("A", false, true)));
    assert!(!allowed(&key("Space", false, true)));
    assert!(!allowed(&key("F", false, true)));
    assert!(!allowed(&key("F25", false, true)));
    assert!(allowed(&key("C", true, true)));
    for label in ["Escape", "Enter", "Left", "Page Up", "F1", "F12"] {
        assert!(allowed(&key(label, false, true)), "{label}");
    }
    let shifted = InputKind::Key {
        label: "A".into(),
        modifiers: Modifiers {
            shift: true,
            ..Modifiers::default()
        },
        pressed: true,
    };
    assert!(!allowed(&shifted));
    assert!(visible_key(KeyFilter::All, &shifted));
    assert!(!visible_key(KeyFilter::All, &click(MS).kind));
}

#[test]
fn halo_follows_the_pointer_and_keeps_its_image() {
    let mut r = renderer(CursorEffects::default(), KeyOverlay::default());
    assert!(r.sprites(MS).is_empty());
    r.handle(&event(MS, InputKind::PointerMoved(Point { x: 100, y: 50 })));
    let first = r.sprites(MS);
    let second = r.sprites(2 * MS);
    let half = first[0].image.width() as i32 / 2;
    assert_eq!((first[0].x, first[0].y), (100 - half, 50 - half));
    assert!(Arc::ptr_eq(&first[0].image, &second[0].image));
}

#[test]
fn disabled_effects_draw_nothing() {
    let off = CursorEffects {
        highlight: false,
        click_animation: false,
        ..CursorEffects::default()
    };
    let mut r = renderer(off, KeyOverlay::default());
    r.handle(&click(MS));
    r.handle(&event(MS, key("C", true, true)));
    assert!(r.sprites(MS).is_empty());
}

#[test]
fn ripple_expands_fades_ends_and_is_cached() {
    let mut r = renderer(CursorEffects::default(), KeyOverlay::default());
    r.handle(&click(Duration::ZERO));
    let early = r.sprites(20 * MS)[1].image.clone();
    let late = r.sprites(300 * MS)[1].image.clone();
    assert!(late.width() > early.width());
    assert_eq!(r.sprites(500 * MS).len(), 1);
    r.handle(&click(1000 * MS));
    assert!(Arc::ptr_eq(&early, &r.sprites(1020 * MS)[1].image));
}

#[test]
fn keys_fade_out_after_the_display_time() {
    let mut r = renderer(CursorEffects::default(), shown(Anchor::BottomCentre));
    r.handle(&event(Duration::ZERO, key("C", true, true)));
    let full = r.sprites(100 * MS)[0].image.clone();
    assert!(Arc::ptr_eq(&full, &r.sprites(1000 * MS)[0].image));
    let fading = r.sprites(1600 * MS)[0].image.clone();
    let alpha = |p: &Pixmap| p.pixels().iter().map(|c| u64::from(c.alpha())).sum::<u64>();
    assert!(alpha(&fading) < alpha(&full));
    assert!(r.sprites(2000 * MS).is_empty());
}

#[test]
fn anchors_respect_margin_and_scale() {
    for (anchor, left, top) in [
        (Anchor::TopLeft, true, true),
        (Anchor::BottomRight, false, false),
    ] {
        let mut r = Renderer::new(
            CursorEffects::default(),
            shown(anchor),
            Rect::new(0, 0, 800, 600),
            2.0,
        );
        r.handle(&event(MS, key("Enter", false, true)));
        let sprite = &r.sprites(MS)[0];
        let (w, h) = (sprite.image.width() as i32, sprite.image.height() as i32);
        assert_eq!(h, 80);
        assert_eq!(sprite.x, if left { 64 } else { 800 - 64 - w });
        assert_eq!(sprite.y, if top { 64 } else { 600 - 64 - h });
    }
}

#[test]
fn repeats_and_lone_modifiers_do_not_pile_up() {
    let mut r = renderer(CursorEffects::default(), shown(Anchor::TopCentre));
    r.handle(&event(MS, key("Ctrl", true, true)));
    r.handle(&event(2 * MS, key("Z", true, true)));
    r.handle(&event(3 * MS, key("Z", true, true)));
    assert_eq!(r.sprites(3 * MS).len(), 1);
    r.handle(&event(4 * MS, key("Z", true, false)));
    r.handle(&event(5 * MS, key("Z", true, true)));
    assert_eq!(r.sprites(5 * MS).len(), 2);
}

#[test]
fn hiding_keys_drops_them_and_ignores_new_ones() {
    let mut r = renderer(CursorEffects::default(), shown(Anchor::TopCentre));
    r.handle(&event(MS, key("C", true, true)));
    r.set_keys_visible(false);
    r.handle(&event(2 * MS, key("V", true, true)));
    assert!(r.sprites(2 * MS).is_empty());
    r.set_keys_visible(true);
    assert!(r.sprites(3 * MS).is_empty());
}

#[test]
fn every_style_draws_and_rows_fit_the_frame() {
    for style in [KeyStyle::Dark, KeyStyle::Light, KeyStyle::Outline] {
        let keys = KeyOverlay {
            style,
            size: 100,
            ..shown(Anchor::BottomLeft)
        };
        let mut r = renderer(CursorEffects::default(), keys);
        for (index, label) in ["A", "B", "C", "D", "E"].into_iter().enumerate() {
            r.handle(&event(index as u32 * MS, key(label, true, true)));
        }
        let sprites = r.sprites(10 * MS);
        assert!(!sprites.is_empty() && sprites.len() < 5);
        assert!(sprites.iter().all(|s| s.x + s.image.width() as i32 <= 800));
    }
}

#[test]
fn pointer_image_is_premultiplied_and_placed_at_its_hotspot() {
    let mut r = renderer(CursorEffects::default(), KeyOverlay::default());
    let image = Arc::new(PointerImage {
        width: 1,
        height: 1,
        hotspot: Point { x: 1, y: 2 },
        rgba: vec![255, 255, 255, 128],
    });
    r.set_pointer_image(Some(image));
    r.handle(&event(MS, InputKind::PointerMoved(Point { x: 10, y: 10 })));
    let sprites = r.sprites(MS);
    assert_eq!((sprites[1].x, sprites[1].y), (9, 8));
    assert_eq!(sprites[1].image.data(), [128, 128, 128, 128]);
    r.set_pointer_image(None);
    assert_eq!(r.sprites(MS).len(), 1);
}
