//! Draw switches → `@graphic` (VATICAN-0 §11).
//!
//! A [`DrawSwitch`] is a function whose picture depends on one `int`
//! parameter alone. It becomes a `@graphic` with one dimension, named after
//! the parameter, and one value per case plus `other` (the `default` case,
//! or nothing). Every draw call of every case is one shape, in source order.
//! Each value hides the shapes of every other case, so each state draws
//! exactly its case's shapes in source order. This is the hide-union
//! pattern Pairs uses, and it needs no scaling or morphing, so no state is
//! approximate.
//!
//! Units: 1 raylib pixel is 1 canvas point. The canvas runs from the origin
//! to the far edge of the largest shape; the cell that draws the graphic
//! places that canvas in the window with `position_p`/`extent_p`.

use goya_disparate_c::body::{Draw, DrawSwitch};
use goya_fair::SemanticsValue;
use std::fmt::Write as _;

/// The limits of `goya_lang::graphic`.
const MAX_SHAPES: usize = 255;
const MAX_VALUES: usize = 64;
const MAX_CANVAS: i64 = 4096;

/// One reconstructed graphic.
pub struct Graphic {
    pub name: String,
    /// The dimension (the switched parameter).
    pub dimension: String,
    /// Its position in the function's parameter list.
    pub index: usize,
    /// Canvas size in points.
    pub canvas: (i64, i64),
    /// Case labels → value name, in source order.
    pub values: Vec<(Vec<i64>, String)>,
    /// The `@graphic` block, indented for the ontology body.
    pub source: String,
}

/// The value a `@draw` rule names when the argument is `label`.
impl Graphic {
    pub fn value_for(&self, label: i64) -> &str {
        self.values
            .iter()
            .find(|(labels, _)| labels.contains(&label))
            .map_or("other", |(_, v)| v.as_str())
    }
}

fn value_name(label: i64) -> String {
    if label < 0 {
        format!("vm{}", label.unsigned_abs())
    } else {
        format!("v{label}")
    }
}

fn integer(v: &SemanticsValue) -> Option<i64> {
    match v {
        SemanticsValue::Int(i) => Some(*i),
        _ => None,
    }
}

/// Validate before adding extents: even hostile literal geometry must not
/// overflow an i64 or lose precision when converted to canvas coordinates.
fn coordinate(d: &Draw, index: usize) -> Result<i64, String> {
    d.args
        .get(index)
        .and_then(integer)
        .filter(|v| (0..=MAX_CANVAS).contains(v))
        .ok_or_else(|| {
            format!(
                "{} coordinate {index} is not an integer in 0..={MAX_CANVAS}",
                d.callee
            )
        })
}

fn colour(d: &Draw, index: usize) -> Result<String, String> {
    let Some(SemanticsValue::List(c)) = d.args.get(index) else {
        return Err(format!("{} colour is not four bytes", d.callee));
    };
    let rgba: Vec<i64> = c
        .iter()
        .map(|v| integer(v).filter(|x| (0..=255).contains(x)))
        .collect::<Option<_>>()
        .filter(|v: &Vec<i64>| v.len() == 4)
        .ok_or_else(|| format!("{} colour is not four bytes", d.callee))?;
    if rgba[3] != 255 {
        return Err(format!("{} colour is translucent", d.callee));
    }
    Ok(format!("#{:02x}{:02x}{:02x}", rgba[0], rgba[1], rgba[2]))
}

/// Shape body and its far edge. Lines use the scene's round one-point
/// stroke; circles use its cubic ellipse. These are vector translations,
/// not claims about raylib's tessellation or rasterization.
fn shape(d: &Draw) -> Result<(String, i64, i64), String> {
    let x = coordinate(d, 0)?;
    let y = coordinate(d, 1)?;
    match d.callee.as_str() {
        "DrawRectangle" if d.args.len() == 5 => {
            let w = coordinate(d, 2)?;
            let h = coordinate(d, 3)?;
            if w == 0 || h == 0 {
                return Err("DrawRectangle has an empty size".into());
            }
            let fill = colour(d, 4)?;
            Ok((
                format!("rect: ({x}, {y}, {w}, {h}); fill: {fill};"),
                x + w,
                y + h,
            ))
        }
        "DrawCircle" if d.args.len() == 4 => {
            // Clang records floating literals as numeric strings. Casts
            // from integer literals arrive as Int instead.
            // The raylib parameter is float even when the source literal
            // is double. Apply that conversion before lowering to points.
            let radius = match &d.args[2] {
                SemanticsValue::Int(i) => Some(f64::from(*i as f32)),
                SemanticsValue::Str(s) => s.parse::<f64>().ok().map(|v| f64::from(v as f32)),
                _ => None,
            }
            .filter(|r| r.is_finite() && (0.001..=MAX_CANVAS as f64).contains(r))
            .ok_or_else(|| "DrawCircle radius is not finite in 0.001..=4096".to_string())?;
            if (x as f64) < radius || (y as f64) < radius {
                return Err("DrawCircle extends before the canvas origin".into());
            }
            let fill = colour(d, 3)?;
            Ok((
                format!("ellipse: ({x}, {y}, {radius}, {radius}); fill: {fill};"),
                (x as f64 + radius).ceil() as i64,
                (y as f64 + radius).ceil() as i64,
            ))
        }
        "DrawLine" if d.args.len() == 5 => {
            let end_x = coordinate(d, 2)?;
            let end_y = coordinate(d, 3)?;
            // Round caps extend half a point beyond each endpoint.
            if x == 0 || y == 0 || end_x == 0 || end_y == 0 || (x, y) == (end_x, end_y) {
                return Err(
                    "DrawLine is empty or its stroke extends before the canvas origin".into(),
                );
            }
            let stroke = colour(d, 4)?;
            Ok((
                format!(
                    "path: \"M {x} {y} L {end_x} {end_y}\"; stroke: {stroke}; stroke-width: 1;"
                ),
                x.max(end_x) + 1,
                y.max(end_y) + 1,
            ))
        }
        _ => Err(format!(
            "{} has no shape rule or has the wrong argument count",
            d.callee
        )),
    }
}

/// Builds the `@graphic` for `sw`.
pub fn graphic(name: &str, sw: &DrawSwitch) -> Result<Graphic, String> {
    // Groups in order: the cases, then `other`.
    let mut groups: Vec<(String, Vec<i64>, &[Draw])> = sw
        .cases
        .iter()
        .map(|(labels, draws)| (value_name(labels[0]), labels.clone(), draws.as_slice()))
        .collect();
    groups.push((
        "other".into(),
        Vec::new(),
        sw.default.as_deref().unwrap_or(&[]),
    ));
    if groups.len() > MAX_VALUES {
        return Err(format!(
            "{} states exceed the graphic limit of {MAX_VALUES}",
            groups.len()
        ));
    }
    let mut shapes = Vec::new(); // (shape name, group index, declaration)
    let (mut cw, mut ch) = (0, 0);
    for (gi, (_, _, draws)) in groups.iter().enumerate() {
        for d in *draws {
            let (body, far_x, far_y) = shape(d)?;
            cw = cw.max(far_x);
            ch = ch.max(far_y);
            let shape = format!("s{}", shapes.len() + 1);
            let line = format!("@shape {shape} {{ {body} }}");
            shapes.push((shape, gi, line));
        }
    }
    if shapes.is_empty() {
        return Err("no case draws anything".into());
    }
    if shapes.len() > MAX_SHAPES {
        return Err(format!(
            "{} shapes exceed the graphic limit of {MAX_SHAPES}",
            shapes.len()
        ));
    }
    if cw > MAX_CANVAS || ch > MAX_CANVAS {
        return Err(format!("canvas {cw}x{ch} exceeds {MAX_CANVAS} points"));
    }
    let mut s = String::new();
    let _ = writeln!(s, "  @graphic {name} {{");
    let _ = writeln!(s, "    id: \"graphic.{name}\";");
    let _ = writeln!(s, "    canvas: ({cw}, {ch});");
    for (_, _, line) in &shapes {
        let _ = writeln!(s, "    {line}");
    }
    let _ = writeln!(s, "    @dimension {} {{", sw.param);
    for (gi, (value, _, _)) in groups.iter().enumerate() {
        let others: Vec<&str> = shapes
            .iter()
            .filter(|(_, g, _)| *g != gi)
            .map(|(n, _, _)| n.as_str())
            .collect();
        let effect = if others.len() == shapes.len() {
            " hide: all;".to_string()
        } else if others.is_empty() {
            String::new()
        } else {
            format!(" hide: {};", others.join(", "))
        };
        let _ = writeln!(s, "      @value {value} {{{effect} }}");
    }
    let _ = writeln!(s, "    }}\n  }}");
    Ok(Graphic {
        name: name.to_string(),
        dimension: sw.param.clone(),
        index: sw.index,
        canvas: (cw, ch),
        values: groups[..groups.len() - 1]
            .iter()
            .map(|(v, labels, _)| (labels.clone(), v.clone()))
            .collect(),
        source: s,
    })
}

/// The `@draw` rules for a call whose argument is scene state `key`.
pub fn rules_for_state(g: &Graphic, key: &str) -> String {
    let mut rules: Vec<String> = Vec::new();
    for (labels, value) in &g.values {
        for l in labels {
            rules.push(format!(
                "{}: \"{value}\" when state.{key} is {l};",
                g.dimension
            ));
        }
    }
    rules.push(format!("{}: \"other\";", g.dimension));
    rules.join(" ")
}

/// The `@draw` rule for a call whose argument is the constant `label`.
pub fn rules_for_constant(g: &Graphic, label: i64) -> String {
    format!("{}: \"{}\";", g.dimension, g.value_for(label))
}
