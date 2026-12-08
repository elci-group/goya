//! VATICAN-0 GVI witness for `docs/vatican/probe/button.c`.
//!
//! The StateModel below is written by hand from the clang AST of
//! `draw_button`. No extractor produced it. The witness answers one question:
//! can the GVI that exists today hold that function's visual states exactly?
//!
//! `state` is a C `int`. The switch covers 0, 1 and 2 and has no `default`,
//! so every other value draws nothing. The honest finite domain is
//! therefore four classes, {0, 1, 2, other}, not three.
//!
//! Units: 1 raylib pixel = 1 pt = 1000 mp. The drawing's extent is the
//! union of all states' bounds (110 x 44). The parent scales that extent
//! to its own, so lengths stay parent-relative.

use goya_graphics_ir::reference::{render, RenderLimits};
use goya_graphics_ir::{Affine, Drawing, Fill, FillRule, Item, Path, Point, Rgba8, Segment, Style};
use goya_gva::GvaLimits;
use goya_gvi::{
    compile, Budget, Dimension, Effect, GviLimits, Inventory, Reachability, Selector, StateModel,
    Value,
};
use sha2::{Digest, Sha256};
use std::error::Error;
use std::sync::Arc;

type Res<T> = Result<T, Box<dyn Error>>;
const MP: i32 = 1000;

fn rect(w: i32, h: i32) -> Res<Path> {
    let (w, h) = (w * MP, h * MP);
    Ok(Path::new(vec![
        Segment::MoveTo(Point::new(0, 0)),
        Segment::LineTo(Point::new(w, 0)),
        Segment::LineTo(Point::new(w, h)),
        Segment::LineTo(Point::new(0, h)),
        Segment::Close,
    ])?)
}

fn fill(r: u8, g: u8, b: u8, a: u8) -> Style {
    Style { fill: Some(Fill { colour: Rgba8::new(r, g, b, a), rule: FillRule::NonZero }), stroke: None }
}

/// What raylib draws for `state`, as a GIR drawing: (w, h, colour) per case.
/// Colours are raylib's BLUE, GREEN and RED, as clang expanded them.
const CASES: [(i32, i32, (u8, u8, u8, u8)); 3] =
    [(100, 40, (0, 121, 241, 255)), (110, 44, (0, 228, 48, 255)), (95, 38, (230, 41, 55, 255))];
const EXTENT: (u32, u32) = (110_000, 44_000);

fn direct(case: Option<usize>) -> Res<Drawing> {
    let items = match case {
        None => vec![],
        Some(i) => {
            let (w, h, (r, g, b, a)) = CASES[i];
            vec![Item { path: Arc::new(rect(w, h)?), style: fill(r, g, b, a), transform: Affine::IDENTITY, opacity: 255 }]
        }
    };
    Ok(Drawing { width: EXTENT.0, height: EXTENT.1, items })
}

fn main() -> Res<()> {
    let source = direct(Some(0))?;
    let to = |i: usize| -> Res<Value> {
        let (w, h, (r, g, b, a)) = CASES[i];
        // Morph at t = 65536 lands exactly on the target. A scale transform
        // would not: 1.1 has no exact Q16 form.
        Ok(Value::new(&i.to_string())
            .with(Effect::Morph(Selector::All, Arc::new(rect(w, h)?), 65_536))
            .with(Effect::Restyle(Selector::All, fill(r, g, b, a))))
    };
    let model = StateModel {
        parent: "vatican-probe://button.c/draw_button".into(),
        dimensions: vec![Dimension::discrete(
            "state",
            vec![Value::new("0"), to(1)?, to(2)?, Value::new("other").with(Effect::Hide(Selector::All))],
        )],
        reachability: Reachability::Product { exclusions: vec![] },
    };
    let (budget, gl) = (Budget::default(), GvaLimits::default());

    let a = goya_gvi::assess(&model, &budget);
    println!("assess: {a:?}");
    let bytes = compile(&source, &model, &budget, &gl)?;
    let again = compile(&source, &model, &budget, &gl)?;
    println!("inventory: {} bytes, sha256 {:x}, deterministic: {}", bytes.len(), Sha256::digest(&bytes), bytes == again);

    let binding = model.binding(source.items.len() as u32, &budget)?;
    let inv = Inventory::open(&bytes, &binding, &GviLimits::default())?;
    let paths = inv.decode_geometry()?;
    println!("states: {}, projections: {}", inv.state_count(), inv.projection_count());

    let limits = RenderLimits::default();
    let mut all = true;
    for (label, case) in [("0", Some(0)), ("1", Some(1)), ("2", Some(2)), ("other", None)] {
        let state = inv.state(&[("state", label)])?;
        let via_gvi = inv.resolve(&state)?.drawing(&paths);
        let want = direct(case)?;
        let same_drawing = via_gvi == want;
        let (gi, wi) = (render(&via_gvi, 1.0, &limits)?, render(&want, 1.0, &limits)?);
        let same_pixels = gi == wi;
        all &= same_drawing && same_pixels;
        println!("state {label:>5}: drawing equal {same_drawing}, pixels equal {same_pixels} ({}x{})", gi.width, gi.height);
    }
    println!("RESULT: {}", if all { "PASS" } else { "FAIL" });
    if !all { std::process::exit(1) }
    Ok(())
}
