//! S03: lower an admitted static scene to a `POLLO-SCENE/1` bundle.
//!
//! The canonical desktop runtime (goya-scene-runtime) lays the scene out and
//! produces its display list on the host. Paella records that list, rasterizes
//! only what the list itself calls sprites (text, strokes and focus rings),
//! derives the focus graph by running the runtime's own navigation, and then
//! checks that playing the bundle back reproduces the runtime's reference
//! composite. Nothing about the scene is re-implemented here.

use crate::bundle::{Bundle, Button, Op, Sprite, NONE};
use goya_scene_runtime::{DrawOp, Scene, SceneSpec, SpriteKey, SpriteKind};
use std::collections::HashMap;

pub const WIDTH: u32 = 1920;
pub const HEIGHT: u32 = 1080;

/// Parity gate between the bundle's playback and the reference composite.
/// Differences come only from antialiasing arithmetic at fractional edges.
pub const PARITY_MAX_CHANNEL_DIFF: u8 = 24;
pub const PARITY_MAX_DIFF_FRACTION: f64 = 0.002;

#[derive(Debug, Clone, serde::Serialize)]
pub struct Parity {
    pub focus: Option<String>,
    pub max_channel_diff: u8,
    pub pixels_over_2: usize,
    pub fraction_over_2: f64,
    pub pass: bool,
}

pub struct Lowered {
    pub bundle: Bundle,
    pub bytes: Vec<u8>,
    pub parity: Vec<Parity>,
    pub visible_focus: Vec<bool>,
    /// Reference composite at initial focus, as PNG.
    pub reference_png: Vec<u8>,
    /// Bundle playback at initial focus, as PNG.
    pub playback_png: Vec<u8>,
}

fn sprite_pixels(s: &goya_scene_runtime::Sprite) -> Option<Sprite> {
    let (w, h) = (s.pixmap.width(), s.pixmap.height());
    let data = s.pixmap.data();
    // Crop to the non-transparent bounding box: transparent premultiplied
    // pixels contribute nothing to source-over.
    let (mut x0, mut y0, mut x1, mut y1) = (w, h, 0u32, 0u32);
    for y in 0..h {
        for x in 0..w {
            if data[((y * w + x) * 4 + 3) as usize] != 0 {
                x0 = x0.min(x);
                y0 = y0.min(y);
                x1 = x1.max(x + 1);
                y1 = y1.max(y + 1);
            }
        }
    }
    if x0 >= x1 || y0 >= y1 {
        return None;
    }
    let mut pixels = Vec::with_capacity(((x1 - x0) * (y1 - y0) * 4) as usize);
    for y in y0..y1 {
        let row = ((y * w + x0) * 4) as usize;
        pixels.extend_from_slice(&data[row..row + ((x1 - x0) * 4) as usize]);
    }
    Some(Sprite {
        x: s.x + x0 as i32,
        y: s.y + y0 as i32,
        w: x1 - x0,
        h: y1 - y0,
        pixels,
    })
}

fn png(rgba_premul: &[u8], w: u32, h: u32) -> Vec<u8> {
    let mut pm = tiny_skia::Pixmap::new(w, h).expect("frame");
    pm.data_mut().copy_from_slice(rgba_premul);
    pm.encode_png().unwrap_or_default()
}

fn compare(a: &[u8], b: &[u8]) -> (u8, usize) {
    let mut max = 0u8;
    let mut over = 0usize;
    for (pa, pb) in a.chunks(4).zip(b.chunks(4)) {
        let d = pa
            .iter()
            .zip(pb)
            .map(|(x, y)| x.abs_diff(*y))
            .max()
            .unwrap_or(0);
        max = max.max(d);
        if d > 2 {
            over += 1;
        }
    }
    (max, over)
}

/// Lower `admitted` with `font` (bytes of the pinned font).
pub fn lower(admitted: &crate::frontend::Admitted, font: &[u8]) -> Result<Lowered, String> {
    let font: &'static [u8] = Box::leak(font.to_vec().into_boxed_slice());
    let title: &'static str = Box::leak(admitted.parsed.scene.name.clone().into_boxed_str());
    let spec = SceneSpec {
        source: "",
        title,
        graphics: &[],
        durable: false,
        font,
    };
    let mut scene = Scene::from_parsed(admitted.parsed.clone(), &spec, WIDTH, HEIGHT)?;
    let frame = goya_lang::layout(&admitted.parsed.scene, f64::from(WIDTH), f64::from(HEIGHT));

    // Buttons in document order, with their pixel rects.
    let mut cells = Vec::new();
    fn pre<'a>(c: &'a goya_lang::SceneCell, out: &mut Vec<&'a goya_lang::SceneCell>) {
        out.push(c);
        for ch in &c.children {
            pre(ch, out);
        }
    }
    pre(&admitted.parsed.scene.root, &mut cells);
    if cells.len() != frame.nodes.len() {
        return Err(format!(
            "layout produced {} nodes for {} cells",
            frame.nodes.len(),
            cells.len()
        ));
    }
    let buttons: Vec<usize> = (0..frame.nodes.len())
        .filter(|&i| frame.nodes[i].is_button)
        .collect();
    let center = |i: usize| {
        let r = frame.nodes[i].rect;
        (
            (r.x + r.width / 2) as f64 / 1000.0,
            (r.y + r.height / 2) as f64 / 1000.0,
        )
    };
    let initial = scene.focused_button().map(str::to_string);
    let focus_to = |scene: &mut Scene, i: usize| -> Result<(), String> {
        let (x, y) = center(i);
        scene.pointer(x, y);
        match scene.focused_button() {
            Some(n) if n == frame.nodes[i].name => Ok(()),
            other => Err(format!("button `{}` cannot take focus at its centre (got {other:?}); overlapping buttons are outside pollo-static/1", frame.nodes[i].name)),
        }
    };

    // The base list is the display list with the focus ring removed; it must
    // not depend on which button has focus.
    let split = |ops: Vec<DrawOp>| -> (Vec<DrawOp>, Option<(usize, SpriteKey)>) {
        let mut base = Vec::new();
        let mut ring = None;
        for op in ops {
            match &op {
                DrawOp::Sprite { key, .. } if key.kind == SpriteKind::Focus => {
                    ring = Some((base.len(), key.clone()))
                }
                _ => base.push(op),
            }
        }
        (base, ring)
    };
    let (base, _) = split(scene.display_list(false));
    let mut rings = Vec::new();
    for &b in &buttons {
        focus_to(&mut scene, b)?;
        let (b_base, ring) = split(scene.display_list(false));
        if b_base != base {
            return Err(format!("focusing `{}` changes more than the focus ring; focus-dependent appearance is outside pollo-static/1", frame.nodes[b].name));
        }
        rings.push(ring);
    }
    // Navigation from each button, using the runtime's own rule.
    let index_of = |name: &str| buttons.iter().position(|&b| frame.nodes[b].name == name);
    let mut navs = Vec::new();
    for &b in &buttons {
        let mut nav = [NONE; 4];
        for (k, (dx, dy)) in [(0, -1), (0, 1), (-1, 0), (1, 0)].into_iter().enumerate() {
            focus_to(&mut scene, b)?;
            scene.move_focus(dx, dy);
            if let Some(n) = scene.focused_button().and_then(index_of) {
                if buttons[n] != b {
                    nav[k] = n as u32;
                }
            }
        }
        navs.push(nav);
    }

    // Sprites, deduplicated by key.
    let mut sprite_index: HashMap<SpriteKey, u32> = HashMap::new();
    let mut sprites = Vec::new();
    let mut add_sprite = |scene: &Scene, key: &SpriteKey| -> Option<u32> {
        if let Some(i) = sprite_index.get(key) {
            return Some(*i);
        }
        let s = scene.sprite(key).as_ref().and_then(sprite_pixels)?;
        let i = sprites.len() as u32;
        sprites.push(s);
        sprite_index.insert(key.clone(), i);
        Some(i)
    };
    let mut ops = Vec::new();
    // Map from base op index to bundle op index (sprites that rasterize to
    // nothing are dropped, so later indices shift).
    let mut op_map = Vec::with_capacity(base.len() + 1);
    for op in &base {
        op_map.push(ops.len() as u32);
        match op {
            DrawOp::Rect { rect, rgba } => ops.push(Op::Rect {
                rect: *rect,
                rgba: *rgba,
            }),
            DrawOp::Sprite { key, alpha } => {
                if let Some(i) = add_sprite(&scene, key) {
                    ops.push(Op::Sprite {
                        index: i,
                        alpha: *alpha,
                    });
                }
            }
        }
    }
    op_map.push(ops.len() as u32);
    let mut out_buttons = Vec::new();
    for (k, &b) in buttons.iter().enumerate() {
        let n = &frame.nodes[b];
        let r = n.rect;
        let (focus_sprite, focus_insert) = match &rings[k] {
            Some((at, key)) => (add_sprite(&scene, key).unwrap_or(NONE), op_map[*at]),
            None => (NONE, ops.len() as u32),
        };
        let iden = cells[b].iden.as_ref().map(|i| match &i.hint {
            Some(h) => format!("{} — {h}", i.label),
            None => i.label.clone(),
        });
        out_buttons.push(Button {
            name: n.name.clone(),
            iden,
            rect: [
                (r.x / 1000) as i32,
                (r.y / 1000) as i32,
                ((r.x + r.width) / 1000) as i32,
                ((r.y + r.height) / 1000) as i32,
            ],
            focus_sprite,
            focus_insert,
            nav: navs[k],
        });
    }
    let initial_focus = initial
        .as_deref()
        .and_then(index_of)
        .map_or(NONE, |i| i as u32);
    let bundle = Bundle {
        width: WIDTH,
        height: HEIGHT,
        ops,
        sprites,
        buttons: out_buttons,
        initial_focus,
    };
    let bytes = bundle.encode()?;
    let reread = Bundle::decode(&bytes)?;
    if reread != bundle {
        return Err("bundle does not survive an encode/decode round trip".into());
    }

    // Parity: playback vs the runtime's reference composite, for no focus
    // and for every button's focus.
    let mut parity = Vec::new();
    let mut visible_focus = Vec::with_capacity(buttons.len());
    let mut unfocused = Vec::new();
    let mut reference_png = Vec::new();
    let mut playback_png = Vec::new();
    let states: Vec<Option<usize>> = std::iter::once(None)
        .chain((0..buttons.len()).map(Some))
        .collect();
    for st in states {
        let full: Vec<DrawOp> = match st {
            None => base.clone(),
            Some(k) => {
                focus_to(&mut scene, buttons[k])?;
                scene.display_list(false)
            }
        };
        let reference = scene.compose(&full);
        let ours = bundle.compose(st);
        if st.is_some() {
            visible_focus.push(ours != unfocused);
        } else {
            unfocused.clone_from(&ours);
        }
        let (max, over) = compare(reference.data(), &ours);
        let fraction = over as f64 / f64::from(WIDTH * HEIGHT);
        let pass = max <= PARITY_MAX_CHANNEL_DIFF && fraction <= PARITY_MAX_DIFF_FRACTION;
        if st.map(|k| k as u32) == Some(initial_focus) || (st.is_none() && initial_focus == NONE) {
            reference_png = reference.encode_png().unwrap_or_default();
            playback_png = png(&ours, WIDTH, HEIGHT);
        }
        parity.push(Parity {
            focus: st.map(|k| frame.nodes[buttons[k]].name.clone()),
            max_channel_diff: max,
            pixels_over_2: over,
            fraction_over_2: fraction,
            pass,
        });
    }
    Ok(Lowered {
        bundle,
        bytes,
        parity,
        visible_focus,
        reference_png,
        playback_png,
    })
}
