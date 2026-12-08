//! Vatican reconstruction (VATICAN-0 §10): a raylib + raygui C program →
//! a GSSH/7-live `.gscene` and its scoped C units.
//!
//! The input is a [`goya_disparate_c::Extraction`]: the FAIR/2 document
//! plus the function bodies inside the scoped subset. Nothing is executed
//! and nothing is guessed: every construct either becomes scene source,
//! or is listed in [`Reconstruction::notes`] with the element it came
//! from.
//!
//! Each interaction gets one or two logic sets (decision D21):
//!
//! * a **pure** set of D1 `set` statements, when the handler's body is
//!   D1-shaped (`body: d1`), so every target can run it;
//! * a **scoped C** unit always, so targets that compile C can link it.
//!   When there is no pure set the block says `pure: absent` and a target
//!   without C refuses the interaction (`GY-E1028`).
//!
//! C `int` is widened to the scene's 64-bit integer (decision D20).

pub mod graphics;
pub mod scoped;

use goya_disparate_c::body::{self, BinOp, Body, Expr, Place, Stmt, Ty};
use goya_disparate_c::Extraction;
use goya_fair::{ElementKind, FairElement, SemanticsValue};
use scoped::ParamSource;
use sha2::{Digest, Sha256};
use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Write as _;

/// The reconstructor's name and version, recorded in every output.
pub const RECONSTRUCTOR: &str = concat!("goya-vatican ", env!("CARGO_PKG_VERSION"));

/// The profile emitted scenes are written for.
pub const PROFILE: &str = "GSSH/7-live";

/// Directory of the scoped units, relative to the scene.
pub const UNIT_DIR: &str = "scoped";

/// The output of one reconstruction.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Reconstruction {
    /// The `.gscene` source.
    pub scene: String,
    /// Scoped C units: path relative to the scene → source.
    pub units: BTreeMap<String, String>,
    /// What was not carried into the scene, or was approximated.
    pub notes: Vec<Note>,
}

/// One thing the reconstruction did not carry, or approximated.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub struct Note {
    /// The FAIR element it concerns.
    pub element: String,
    pub what: String,
}

/// Why no scene could be made at all.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Refusal {
    /// Clang failed to parse at least one translation unit. Extraction may
    /// retain its diagnostics, but partial facts cannot reconstruct an app.
    ParseFailed { diagnostics: Vec<String> },
    /// The generated source did not pass its advertised scene profile.
    InvalidScene { code: String, name: String },
    /// An `InitWindow` whose width, height or title is not a literal: there
    /// is no extent to make lengths parent-relative to. A program with no
    /// `InitWindow` at all is reconstructed with nothing placed.
    NoWindow,
    /// More than one `InitWindow`.
    SeveralWindows,
}

impl std::fmt::Display for Refusal {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::ParseFailed { diagnostics } => write!(
                f,
                "source parsing failed; no reconstruction: {}",
                diagnostics.join("; ")
            ),
            Self::InvalidScene { code, name } => write!(
                f,
                "generated scene failed {PROFILE} admission: {code} {name}"
            ),
            Self::NoWindow => write!(
                f,
                "InitWindow without literal width, height and title: lengths cannot be made parent-relative"
            ),
            Self::SeveralWindows => write!(f, "more than one InitWindow"),
        }
    }
}

impl std::error::Error for Refusal {}

fn str_sem<'e>(e: &'e FairElement, key: &str) -> Option<&'e str> {
    match e.semantics.get(key) {
        Some(SemanticsValue::Str(s)) => Some(s),
        _ => None,
    }
}

fn args(e: &FairElement) -> Vec<(Option<&str>, Option<&SemanticsValue>)> {
    let Some(SemanticsValue::List(list)) = e.semantics.get("arguments") else {
        return Vec::new();
    };
    list.iter()
        .map(|a| match a {
            SemanticsValue::Map(m) => (
                match m.get("text") {
                    Some(SemanticsValue::Str(s)) => Some(s.as_str()),
                    _ => None,
                },
                m.get("value"),
            ),
            _ => (None, None),
        })
        .collect()
}

fn int(v: Option<&SemanticsValue>) -> Option<i64> {
    match v {
        Some(SemanticsValue::Int(i)) => Some(*i),
        _ => None,
    }
}

fn rect(v: Option<&SemanticsValue>) -> Option<[i64; 4]> {
    match v {
        Some(SemanticsValue::List(l)) if l.len() == 4 => {
            let mut r = [0; 4];
            for (slot, x) in r.iter_mut().zip(l) {
                *slot = int(Some(x))?;
            }
            Some(r)
        }
        _ => None,
    }
}

/// A C string literal's contents, when it has no escapes.
fn c_string(v: Option<&SemanticsValue>) -> Option<String> {
    let SemanticsValue::Str(s) = v? else {
        return None;
    };
    let inner = s.strip_prefix('"')?.strip_suffix('"')?;
    (!inner.contains('\\')).then(|| inner.to_string())
}

/// A Goya string literal.
fn quote(s: &str) -> String {
    format!("\"{}\"", s.replace('\\', "\\\\").replace('"', "\\\""))
}

/// An identifier from free text: lowercase ASCII letters, digits and `_`.
fn slug(s: &str) -> String {
    let mut out = String::new();
    for c in s.chars() {
        if c.is_ascii_alphanumeric() {
            out.push(c.to_ascii_lowercase());
        } else if !out.ends_with('_') && !out.is_empty() {
            out.push('_');
        }
    }
    let out = out.trim_end_matches('_').to_string();
    match out.chars().next() {
        None => "item".into(),
        Some(c) if c.is_ascii_digit() => format!("n_{out}"),
        Some(_) => out,
    }
}

/// Scene state keys are also members of generated C structs. Lowercasing
/// a valid source identifier such as `INT` must not produce a C keyword.
fn state_slug(s: &str) -> String {
    let name = slug(s);
    if matches!(
        name.as_str(),
        "alignas"
            | "alignof"
            | "asm"
            | "auto"
            | "bool"
            | "break"
            | "case"
            | "char"
            | "const"
            | "constexpr"
            | "continue"
            | "default"
            | "do"
            | "double"
            | "else"
            | "enum"
            | "extern"
            | "false"
            | "float"
            | "for"
            | "goto"
            | "if"
            | "inline"
            | "int"
            | "long"
            | "nullptr"
            | "register"
            | "restrict"
            | "return"
            | "short"
            | "signed"
            | "sizeof"
            | "static"
            | "static_assert"
            | "struct"
            | "switch"
            | "thread_local"
            | "true"
            | "typedef"
            | "typeof"
            | "typeof_unqual"
            | "union"
            | "unsigned"
            | "void"
            | "volatile"
            | "while"
    ) {
        format!("state_{name}")
    } else {
        name
    }
}

/// Reserves a unique name in `taken`.
fn unique(taken: &mut BTreeSet<String>, base: String) -> String {
    if taken.insert(base.clone()) {
        return base;
    }
    (2..)
        .map(|n| format!("{base}_{n}"))
        .find(|c| taken.insert(c.clone()))
        .unwrap_or(base)
}

/// The key the extractor gives a function or variable element.
fn element_key(e: &FairElement) -> Option<String> {
    let name = str_sem(e, "name")?;
    let file = &e.provenance.file;
    Some(match (str_sem(e, "storage"), str_sem(e, "scope")) {
        (_, Some(scope)) => format!(
            "{file}:{}:{name}",
            scope.strip_prefix("function ").unwrap_or(scope)
        ),
        (Some("static"), None) => format!("{file}:{name}"),
        _ => name.to_string(),
    })
}

/// `{ a b }`, or `{ }` when empty.
fn block(items: &[String]) -> String {
    if items.is_empty() {
        "{ }".into()
    } else {
        format!("{{ {} }}", items.join(" "))
    }
}

/// A proportional coordinate, in the shortest decimal form.
fn frac(n: i64, d: i64) -> String {
    let v = n as f64 / d as f64;
    let s = format!("{v}");
    if s.contains('.') {
        s
    } else {
        format!("{s}.0")
    }
}

struct Widget {
    element: String,
    node: String,
    id: String,
    kind: &'static str,
    label: String,
    rect: [i64; 4],
    /// For a value box: the caller's local whose address it edits.
    bound: Option<(String, String)>,
    /// For a value box: that local's literal initial value.
    initial: Option<i64>,
}

struct Interaction {
    name: String,
    id: String,
    trigger: String,
    reads: BTreeSet<String>,
    writes: BTreeSet<String>,
    inputs: BTreeMap<String, (Ty, String)>,
    sets: Option<Vec<String>>,
    unit: String,
    entry: String,
    sha256: String,
}

/// Reconstructs `extraction` as a scene named `name`.
pub fn reconstruct(extraction: &Extraction, name: &str) -> Result<Reconstruction, Refusal> {
    let doc = &extraction.document;
    let diagnostics: Vec<String> = doc
        .elements
        .iter()
        .filter(|e| e.representability.reason.as_deref() == Some("PARSE_FAILED"))
        .map(|e| {
            format!(
                "{}: {}",
                e.id,
                str_sem(e, "diagnostic").unwrap_or("clang could not parse the translation unit")
            )
        })
        .collect();
    if !diagnostics.is_empty() {
        return Err(Refusal::ParseFailed { diagnostics });
    }
    let mut notes = BTreeSet::new();
    let mut note = |element: &str, what: String| {
        notes.insert(Note {
            element: element.to_string(),
            what,
        });
    };
    let placement_limit = |e: &FairElement| {
        e.provenance.span_start.and_then(|start| {
            extraction
                .reconstruction_limits
                .get(&(e.provenance.file.clone(), start))
        })
    };
    // A source call must have an eligible execution context before it can
    // create persistent scene UI. Facts inside picture functions are kept
    // for @graphic declarations, but never placed directly from those calls.
    for e in &doc.elements {
        if let Some(reason) = placement_limit(e) {
            let picture = str_sem(e, "caller").is_some_and(|caller| {
                extraction.draw_switches.contains_key(caller)
                    || extraction
                        .draw_switches
                        .contains_key(&format!("{}:{caller}", e.provenance.file))
            });
            if !picture {
                note(&e.id, format!("call is not placed in the scene: {reason}"));
            }
        }
    }

    // The window: the extent every length is a fraction of.
    let windows: Vec<&FairElement> = doc
        .elements
        .iter()
        .filter(|e| {
            e.kind == ElementKind::WindowLifecycle
                && str_sem(e, "callee") == Some("InitWindow")
                && placement_limit(e).is_none()
        })
        .collect();
    // Without a window nothing can be placed, but graphics can still be
    // declared (VAT-B02 is a drawing function alone).
    let (has_window, width, height, title) = match windows.as_slice() {
        [w] => {
            let wa = args(w);
            let (Some(width), Some(height), Some(title)) = (
                int(wa.first().and_then(|a| a.1)).filter(|w| *w > 0),
                int(wa.get(1).and_then(|a| a.1)).filter(|h| *h > 0),
                c_string(wa.get(2).and_then(|a| a.1)),
            ) else {
                return Err(Refusal::NoWindow);
            };
            (true, width, height, Some(title))
        }
        [] => (false, 1, 1, None),
        _ => return Err(Refusal::SeveralWindows),
    };
    for e in doc.elements.iter().filter(|e| {
        e.kind == ElementKind::WindowLifecycle
            && str_sem(e, "callee") != Some("InitWindow")
            && placement_limit(e).is_none()
    }) {
        note(
            &e.id,
            format!(
                "{} dissolves into the retained scene runtime",
                str_sem(e, "callee").unwrap_or("window call")
            ),
        );
    }

    // Widgets.
    let mut names = BTreeSet::new();
    let mut widgets: Vec<Widget> = Vec::new();
    for e in doc
        .elements
        .iter()
        .filter(|e| e.kind == ElementKind::Component && placement_limit(e).is_none())
    {
        if !has_window {
            note(&e.id, "no InitWindow: a widget cannot be placed".into());
            continue;
        }
        let a = args(e);
        let kind = match str_sem(e, "widget") {
            Some("Button") => "button",
            Some("ValueBox") => "input",
            other => {
                note(
                    &e.id,
                    format!(
                        "raygui widget {} has no reconstruction rule",
                        other.unwrap_or("?")
                    ),
                );
                continue;
            }
        };
        let (Some(r), Some(label)) = (
            rect(a.first().and_then(|x| x.1)),
            c_string(a.get(1).and_then(|x| x.1)),
        ) else {
            note(&e.id, "widget rectangle or label is not a literal".into());
            continue;
        };
        let bound = if kind == "input" {
            match a.get(2).and_then(|x| x.0).and_then(|t| t.strip_prefix('&')) {
                Some(var) if var.chars().all(|c| c.is_ascii_alphanumeric() || c == '_') => Some((
                    str_sem(e, "caller").unwrap_or("").to_string(),
                    var.to_string(),
                )),
                _ => {
                    note(&e.id, "value box does not edit a named local".into());
                    None
                }
            }
        } else {
            None
        };
        let base = match &bound {
            Some((_, var)) => slug(var),
            None => slug(&label),
        };
        let node = unique(&mut names, base);
        let initial = bound.as_ref().and_then(|(caller, var)| {
            [caller.clone(), format!("{}:{caller}", e.provenance.file)]
                .iter()
                .find_map(|k| extraction.constant_locals.get(k))
                .and_then(|locals| locals.get(var))
                .copied()
        });
        if kind == "input" {
            note(
                &e.id,
                match initial {
                    Some(_) => "the value box's min/max bounds are not carried".to_string(),
                    None => "the value box's variable has no literal initial value that stays unassigned; the input starts empty and its min/max bounds are not carried".to_string(),
                },
            );
        }
        widgets.push(Widget {
            initial,
            element: e.id.clone(),
            id: format!("window.{node}"),
            node,
            kind,
            label,
            rect: r,
            bound,
        });
    }

    // State: project variables with static storage and a literal or no
    // initialiser, of type int or bool.
    let mut state: BTreeMap<String, (String, Ty, String)> = BTreeMap::new();
    let mut state_names = BTreeSet::new();
    for e in doc
        .elements
        .iter()
        .filter(|e| e.kind == ElementKind::StateStore)
    {
        let Some(key) = element_key(e) else { continue };
        let ty = match str_sem(e, "type") {
            Some("int") => Ty::Int,
            Some("bool" | "_Bool") => Ty::Bool,
            other => {
                note(
                    &e.id,
                    format!("state of type {} is not carried", other.unwrap_or("?")),
                );
                continue;
            }
        };
        let init = match (str_sem(e, "initialiser"), ty) {
            (None, Ty::Int) => "0".to_string(),
            (None, Ty::Bool) => "false".to_string(),
            (Some(t), Ty::Int) if t.parse::<i32>().is_ok() => t.to_string(),
            (Some("true" | "1"), Ty::Bool) => "true".into(),
            (Some("false" | "0"), Ty::Bool) => "false".into(),
            (Some(t), _) => {
                note(
                    &e.id,
                    format!("initialiser `{t}` is not a literal; state not carried"),
                );
                continue;
            }
        };
        let scene_name = unique(
            &mut state_names,
            state_slug(str_sem(e, "name").unwrap_or("state")),
        );
        state.insert(key, (scene_name, ty, init));
    }

    // Text: DrawText of a literal, or of TextFormat("%d", <int state>).
    let mut texts: Vec<(String, String, [i64; 4])> = Vec::new(); // (node, text line, rect)
    let mut background: Option<String> = None;
    // Graphics: functions whose picture depends on one int parameter.
    let mut graphic_list: Vec<(String, graphics::Graphic)> = Vec::new(); // (function key, graphic)
    let mut graphic_names = BTreeSet::new();
    for (key, sw) in &extraction.draw_switches {
        let fn_name = key.rsplit(':').next().unwrap_or(key);
        let element = doc
            .elements
            .iter()
            .find(|e| {
                e.kind == ElementKind::LogicUnit && element_key(e).as_deref() == Some(key.as_str())
            })
            .map_or_else(|| key.clone(), |e| e.id.clone());
        let name = unique(&mut graphic_names, slug(fn_name));
        match graphics::graphic(&name, sw) {
            Ok(g) => {
                for draw in sw
                    .cases
                    .iter()
                    .flat_map(|(_, draws)| draws)
                    .chain(sw.default.iter().flatten())
                {
                    let choice = match draw.callee.as_str() {
                        "DrawCircle" => Some("DrawCircle uses Goya's four-cubic ellipse; raylib tessellation and pixel parity are not established"),
                        "DrawLine" => Some("DrawLine uses Goya's one-point round stroke; raylib rasterization and pixel parity are not established"),
                        _ => None,
                    };
                    if let Some(choice) = choice {
                        note(&element, choice.to_string());
                    }
                }
                note(
                    &element,
                    format!(
                        "function {fn_name} becomes @graphic {name}: one state per case of `{}`",
                        sw.param
                    ),
                );
                graphic_list.push((key.clone(), g));
            }
            Err(why) => note(
                &element,
                format!("function {fn_name} is a draw switch but no graphic: {why}"),
            ),
        }
    }
    let graphic_keys: BTreeMap<String, String> = graphic_list
        .iter()
        .map(|(k, g)| (k.clone(), g.name.clone()))
        .collect();
    let graphic_of = |caller: &str, file: &str| -> Option<String> {
        graphic_keys
            .get(caller)
            .or_else(|| graphic_keys.get(&format!("{file}:{caller}")))
            .cloned()
    };
    let state_by_c_name: BTreeMap<&str, &str> = state
        .iter()
        .filter(|(_, (_, ty, _))| *ty == Ty::Int)
        .map(|(key, (scene, _, _))| (key.rsplit(':').next().unwrap_or(key), scene.as_str()))
        .collect();
    for e in doc
        .elements
        .iter()
        .filter(|e| str_sem(e, "observed") == Some("raylib_draw_call"))
    {
        let callee = str_sem(e, "callee").unwrap_or("");
        if placement_limit(e).is_some()
            && str_sem(e, "caller")
                .is_none_or(|caller| graphic_of(caller, &e.provenance.file).is_none())
        {
            continue;
        }
        if callee == "ClearBackground" {
            let colour = match args(e).first().and_then(|a| a.1) {
                Some(SemanticsValue::List(c)) if c.len() == 4 => c
                    .iter()
                    .map(|v| int(Some(v)).filter(|x| (0..=255).contains(x)))
                    .collect::<Option<Vec<i64>>>(),
                _ => None,
            };
            match (colour, &background) {
                (Some(c), None) if c[3] == 255 => {
                    background = Some(format!("#{:02x}{:02x}{:02x}", c[0], c[1], c[2]));
                    note(&e.id, "the per-frame clear becomes the root's fill".into());
                }
                (Some(_), None) => {
                    note(&e.id, "a translucent clear has no scene equivalent".into())
                }
                (_, Some(_)) => note(
                    &e.id,
                    "only the first ClearBackground becomes the root's fill".into(),
                ),
                (None, None) => note(&e.id, "the clear colour is not a literal".into()),
            }
            continue;
        }
        if let Some(g) = str_sem(e, "caller").and_then(|c| graphic_of(c, &e.provenance.file)) {
            note(&e.id, format!("a shape of @graphic {g}"));
            continue;
        }
        if !has_window {
            note(&e.id, "no InitWindow: drawing cannot be placed".into());
            continue;
        }
        if callee != "DrawText" {
            note(
                &e.id,
                format!("{callee} is immediate-mode drawing; GVI reconstruction is not done yet"),
            );
            continue;
        }
        let a = args(e);
        let (Some(x), Some(y), Some(size)) = (
            int(a.get(1).and_then(|v| v.1)),
            int(a.get(2).and_then(|v| v.1)),
            int(a.get(3).and_then(|v| v.1)),
        ) else {
            note(&e.id, "DrawText position or size is not a literal".into());
            continue;
        };
        let r = [x, y, width - x, size];
        note(
            &e.id,
            "text colour has no scene property; the target's default is used".into(),
        );
        let first = a.first().copied().unwrap_or((None, None));
        if let Some(text) = c_string(first.1) {
            let node = unique(&mut names, slug(&text));
            texts.push((node, format!("text: {};", quote(&text)), r));
        } else if let Some(var) = first
            .0
            .and_then(|t| t.strip_prefix("TextFormat(\"%d\", "))
            .and_then(|t| t.strip_suffix(')'))
            .and_then(|v| state_by_c_name.get(v.trim()))
        {
            let node = unique(&mut names, format!("{var}_text"));
            texts.push((node, format!("text-from: state.{var};"), r));
            note(
                &e.id,
                "text width is not known from the source; the cell runs to the window's right edge"
                    .into(),
            );
        } else {
            note(
                &e.id,
                "DrawText of a computed string has no reconstruction rule".into(),
            );
        }
    }
    for e in doc
        .elements
        .iter()
        .filter(|e| str_sem(e, "observed") == Some("raylib_call"))
    {
        if str_sem(e, "callee") == Some("TextFormat") {
            note(
                &e.id,
                "TextFormat is folded into the text-from binding that uses it".into(),
            );
        }
    }

    // Interactions: one per guarded call to a handler that a button guards.
    let mut interactions: Vec<Interaction> = Vec::new();
    let mut units = BTreeMap::new();
    let mut interaction_names = BTreeSet::new();
    let handler_count: BTreeMap<&str, usize> =
        extraction
            .guarded_calls
            .iter()
            .fold(BTreeMap::new(), |mut m, c| {
                *m.entry(c.callee.as_str()).or_default() += 1;
                m
            });
    for call in &extraction.guarded_calls {
        if let Some(reason) = extraction
            .reconstruction_limits
            .get(&call.site)
            .or_else(|| extraction.reconstruction_limits.get(&call.guard))
        {
            note(
                &format!("{}:{}", call.site.0, call.site.1),
                format!("handler call is not reconstructed: {reason}"),
            );
            continue;
        }
        let Some(guard) = doc.elements.iter().find(|e| {
            e.provenance.file == call.guard.0 && e.provenance.span_start == Some(call.guard.1)
        }) else {
            continue;
        };
        let Some(button) = widgets
            .iter()
            .find(|w| w.element == guard.id && w.kind == "button")
        else {
            note(
                &guard.id,
                format!(
                    "a call to {} is guarded by something other than a button",
                    call.callee
                ),
            );
            continue;
        };
        let fn_name = call.callee.rsplit(':').next().unwrap_or(&call.callee);
        let Some(body) = extraction.bodies.get(&call.callee) else {
            note(
                &guard.id,
                format!(
                    "handler {fn_name} is outside the scoped subset (body: open); no interaction"
                ),
            );
            continue;
        };
        let base = if handler_count
            .get(call.callee.as_str())
            .copied()
            .unwrap_or(0)
            > 1
        {
            format!("{}_{}", slug(fn_name), button.node)
        } else {
            slug(fn_name)
        };
        let iname = unique(&mut interaction_names, base);
        match interaction(extraction, call, body, &iname, button, &widgets, &state) {
            Ok((i, source)) => {
                units.insert(i.unit.clone(), source);
                interactions.push(i);
            }
            Err(why) => note(&guard.id, format!("no interaction for {fn_name}: {why}")),
        }
    }
    // Draw cells: one per unguarded call to a graphic's function, bound to
    // the scene state or constant it passes.
    let mut draws: Vec<(String, String, String, (i64, i64))> = Vec::new(); // node, graphic, rules, canvas
    let mut draw_states: BTreeSet<String> = BTreeSet::new();
    for call in &extraction.project_calls {
        let Some((_, g)) = graphic_list.iter().find(|(k, _)| *k == call.callee) else {
            continue;
        };
        if let Some(reason) = extraction.reconstruction_limits.get(&call.site) {
            note(
                &format!("{}:{}", call.site.0, call.site.1),
                format!("call to {} is not drawn: {reason}", g.name),
            );
            continue;
        }
        let at = doc
            .elements
            .iter()
            .find(|e| {
                e.kind == ElementKind::LogicUnit
                    && element_key(e).as_deref() == Some(call.caller.as_str())
            })
            .map_or_else(|| call.caller.clone(), |e| e.id.clone());
        if call.guarded {
            note(&at, format!("a call to {} is conditional; presence is not reconstructed, so it is not drawn", g.name));
            continue;
        }
        if !has_window {
            note(
                &at,
                format!(
                    "no InitWindow: @graphic {} is declared but not drawn",
                    g.name
                ),
            );
            continue;
        }
        let rules = match call.args.get(g.index) {
            Some((_, Some(SemanticsValue::Int(v)))) => graphics::rules_for_constant(g, *v),
            Some((Some(text), None)) => match state_by_c_name.get(text.trim()) {
                Some(var) => {
                    draw_states.insert(var.to_string());
                    graphics::rules_for_state(g, var)
                }
                None => {
                    note(
                        &at,
                        format!(
                            "a call to {} passes `{text}`, which is not scene state",
                            g.name
                        ),
                    );
                    continue;
                }
            },
            _ => {
                note(
                    &at,
                    format!("a call to {} passes no literal or variable", g.name),
                );
                continue;
            }
        };
        let node = unique(&mut names, format!("{}_view", g.name));
        note(
            &at,
            format!(
                "the call to {} becomes @cell {node}, drawn after the other cells",
                g.name
            ),
        );
        draws.push((node, g.name.clone(), rules, g.canvas));
    }
    let used: BTreeSet<&String> = interactions
        .iter()
        .flat_map(|i| i.reads.iter().chain(&i.writes))
        .chain(draw_states.iter())
        .chain(texts.iter().filter_map(|(_, line, _)| {
            line.strip_prefix("text-from: state.")
                .and_then(|v| v.strip_suffix(';'))
                .and_then(|v| state.values().find(|(n, _, _)| n == v).map(|(n, _, _)| n))
        }))
        .collect();

    // The scene.
    let mut s = String::new();
    let _ = writeln!(
        s,
        "// Reconstructed by {RECONSTRUCTOR} from C ({PROFILE}). Do not edit by hand:\n// rerun Vatican. Notes on what was not carried are in the reconstruction report."
    );
    let _ = writeln!(s, "@ontology {} {{", slug(name));
    let declared: Vec<_> = state
        .values()
        .filter(|(n, _, _)| used.contains(n))
        .collect();
    if !declared.is_empty() {
        let decls: Vec<String> = declared
            .iter()
            .map(|(n, ty, init)| {
                format!(
                    "{n}: {} = {init} session;",
                    if *ty == Ty::Int { "int" } else { "bool" }
                )
            })
            .collect();
        let _ = writeln!(s, "  @state {{ {} }}", decls.join(" "));
    }
    for (_, g) in &graphic_list {
        s.push_str(&g.source);
    }
    let _ = writeln!(s, "  @cell root {{\n    id: \"window.root\";");
    if let Some(title) = &title {
        let _ = writeln!(s, "    text: {};", quote(title));
    }
    if let Some(fill) = &background {
        let _ = writeln!(s, "    fill: {fill};");
    }
    let place = |s: &mut String, r: [i64; 4]| {
        let _ = writeln!(
            s,
            "      position_p: ({}, {}, 0);\n      extent_p: ({}, {}, 0);",
            frac(r[0], width),
            frac(r[1], height),
            frac(r[2], width),
            frac(r[3], height)
        );
    };
    for w in &widgets {
        let _ = writeln!(
            s,
            "    @{} {} {{\n      id: {};",
            w.kind,
            w.node,
            quote(&w.id)
        );
        if w.kind == "button" {
            let _ = writeln!(s, "      text: {};", quote(&w.label));
        }
        if let Some(v) = w.initial {
            let _ = writeln!(s, "      text: {};", quote(&v.to_string()));
        }
        place(&mut s, w.rect);
        let _ = writeln!(s, "      @iden {{ label: {}; }}\n    }}", quote(&w.label));
    }
    for (node, line, r) in &texts {
        let _ = writeln!(
            s,
            "    @cell {node} {{\n      id: \"window.{node}\";\n      {line}"
        );
        place(&mut s, *r);
        let _ = writeln!(s, "    }}");
    }
    for (node, graphic, rules, (cw, ch)) in &draws {
        let _ = writeln!(s, "    @cell {node} {{\n      id: \"window.{node}\";");
        place(&mut s, [0, 0, *cw, *ch]);
        let _ = writeln!(s, "      @draw {graphic} {{ {rules} }}\n    }}");
    }
    let _ = writeln!(s, "  }}");
    for i in &interactions {
        let _ = writeln!(
            s,
            "  @interaction {} {{\n    id: {};\n    trigger: button.{}.activate;\n    class: D1;",
            i.name,
            quote(&i.id),
            i.trigger
        );
        let ty_of = |k: &String| {
            state
                .values()
                .find(|(n, _, _)| n == k)
                .map_or(
                    "int",
                    |(_, t, _)| if *t == Ty::Int { "int" } else { "bool" },
                )
        };
        let keys: Vec<String> = i
            .reads
            .iter()
            .map(|k| format!("read {k}: {};", ty_of(k)))
            .chain(i.writes.iter().map(|k| format!("write {k}: {};", ty_of(k))))
            .collect();
        let _ = writeln!(s, "    state {}", block(&keys));
        let inputs: Vec<String> = i
            .inputs
            .iter()
            .map(|(k, (t, field))| {
                format!(
                    "{k}: {} from {};",
                    if *t == Ty::Int { "int" } else { "bool" },
                    quote(field)
                )
            })
            .collect();
        let _ = writeln!(s, "    input {}", block(&inputs));
        let _ = writeln!(
            s,
            "    scoped c {{ unit: {}; entry: {}; sha256: {}; pure: {}; }}",
            quote(&i.unit),
            quote(&i.entry),
            quote(&i.sha256),
            if i.sets.is_some() {
                "equivalent"
            } else {
                "absent"
            }
        );
        for set in i.sets.iter().flatten() {
            let _ = writeln!(s, "    {set}");
        }
        let _ = writeln!(s, "  }}");
    }
    let _ = writeln!(s, "}}");

    for e in &doc.elements {
        if e.kind == ElementKind::LogicUnit
            && str_sem(e, "body") == Some("open")
            && !element_key(e).is_some_and(|k| graphic_keys.contains_key(&k))
        {
            let reason = str_sem(e, "body_limit").unwrap_or("?");
            note(
                &e.id,
                format!(
                    "function {} is outside the scoped subset ({reason}); its effects are carried only through the scene constructs above",
                    str_sem(e, "name").unwrap_or("?")
                ),
            );
        }
    }
    goya_lang::handoff::admit_v7_live(&s).map_err(|e| Refusal::InvalidScene {
        code: e.code.to_string(),
        name: e.name.to_string(),
    })?;
    Ok(Reconstruction {
        scene: s,
        units,
        notes: notes.into_iter().collect(),
    })
}

/// Builds one interaction and its scoped unit.
fn interaction(
    extraction: &Extraction,
    call: &goya_disparate_c::GuardedCall,
    body: &Body,
    name: &str,
    button: &Widget,
    widgets: &[Widget],
    state: &BTreeMap<String, (String, Ty, String)>,
) -> Result<(Interaction, String), String> {
    // Parameters: a literal, or a local of the caller that a value box edits.
    if call.args.len() != body.params.len() {
        return Err("argument count differs from the parameter list".into());
    }
    let mut params = BTreeMap::new();
    let mut inputs: BTreeMap<String, (Ty, String)> = BTreeMap::new();
    for ((pname, pty), (text, value)) in body.params.iter().zip(&call.args) {
        if let Some(v) = int(value.as_ref()) {
            let v = if *pty == Ty::Bool {
                i64::from(v != 0)
            } else {
                v
            };
            params.insert(pname.clone(), ParamSource::Const(v));
            continue;
        }
        let text = text.as_deref().unwrap_or("").trim();
        let caller_fn = call.caller.rsplit(':').next().unwrap_or(&call.caller);
        let bound: Vec<&Widget> = widgets
            .iter()
            .filter(|w| {
                w.bound
                    .as_ref()
                    .is_some_and(|(caller, var)| caller == caller_fn && var == text)
            })
            .collect();
        match bound.as_slice() {
            [w] if *pty == Ty::Int => {
                params.insert(pname.clone(), ParamSource::Input(pname.clone()));
                inputs.insert(pname.clone(), (Ty::Int, w.id.clone()));
            }
            [_] => {
                return Err(format!(
                    "parameter {pname} is bool but bound to a value box"
                ))
            }
            [] => {
                return Err(format!(
                    "argument `{text}` is neither a literal nor a value box's variable"
                ))
            }
            _ => {
                return Err(format!(
                    "argument `{text}` is edited by several value boxes"
                ))
            }
        }
    }

    // State the body touches.
    let mut reads = BTreeSet::new();
    let mut writes = BTreeSet::new();
    touched(&body.stmts, &mut reads, &mut writes);
    let scene_state = |keys: &BTreeSet<String>| -> Result<BTreeSet<String>, String> {
        keys.iter()
            .map(|k| {
                state
                    .get(k)
                    .map(|(n, _, _)| n.clone())
                    .ok_or_else(|| format!("variable {k} is not carried as scene state"))
            })
            .collect()
    };
    let read_names = scene_state(&reads)?;
    let write_names = scene_state(&writes)?;

    // Pure set: only for a D1-shaped body.
    let sets = if body::is_d1(body) {
        pure_sets(body, state, &params).ok()
    } else {
        None
    };

    // Scoped unit.
    let id = format!("action.{name}");
    let entry = format!("goya_{}", slug(&id));
    let unit_state: BTreeMap<String, (String, Ty)> = reads
        .iter()
        .chain(&writes)
        .filter_map(|k| state.get(k).map(|(n, t, _)| (k.clone(), (n.clone(), *t))))
        .collect();
    let unit_inputs: BTreeMap<String, Ty> =
        inputs.iter().map(|(k, (t, _))| (k.clone(), *t)).collect();
    let site = extraction
        .document
        .elements
        .iter()
        .find(|e| {
            e.kind == ElementKind::LogicUnit
                && element_key(e).as_deref() == Some(call.callee.as_str())
        })
        .map(|e| {
            format!(
                "{}:{} `{}`",
                e.provenance.file,
                e.provenance.line,
                str_sem(e, "name").unwrap_or("?")
            )
        })
        .unwrap_or_else(|| call.callee.clone());
    let source = scoped::emit(&scoped::Unit {
        entry: &entry,
        origin: &site,
        state: &unit_state,
        inputs: &unit_inputs,
        params: &params,
        body,
    })?;
    let sha256 = Sha256::digest(source.as_bytes())
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect();
    Ok((
        Interaction {
            name: name.to_string(),
            id,
            trigger: button.node.clone(),
            reads: read_names,
            writes: write_names,
            inputs,
            sets,
            unit: format!("{UNIT_DIR}/{entry}.c"),
            entry,
            sha256,
        },
        source,
    ))
}

/// Project variables read and written anywhere in `stmts`.
fn touched(stmts: &[Stmt], reads: &mut BTreeSet<String>, writes: &mut BTreeSet<String>) {
    fn expr(e: &Expr, reads: &mut BTreeSet<String>) {
        match e {
            Expr::Read(Place::Global(k), _) => {
                reads.insert(k.clone());
            }
            Expr::Read(..) | Expr::Int(_) => {}
            Expr::Bin(_, a, b) => {
                expr(a, reads);
                expr(b, reads);
            }
            Expr::Neg(a) | Expr::Not(a) | Expr::ToBool(a) | Expr::FromBool(a) => expr(a, reads),
        }
    }
    for s in stmts {
        match s {
            Stmt::Local { init: Some(e), .. } => expr(e, reads),
            Stmt::Local { .. } | Stmt::Return => {}
            Stmt::Assign { place, value, .. } => {
                expr(value, reads);
                if let Place::Global(k) = place {
                    writes.insert(k.clone());
                }
            }
            Stmt::If {
                cond,
                then,
                otherwise,
            } => {
                expr(cond, reads);
                touched(then, reads, writes);
                touched(otherwise, reads, writes);
            }
            Stmt::Block(b) => touched(b, reads, writes),
        }
    }
}

/// D1 `set` statements for a D1-shaped body.
fn pure_sets(
    body: &Body,
    state: &BTreeMap<String, (String, Ty, String)>,
    params: &BTreeMap<String, ParamSource>,
) -> Result<Vec<String>, String> {
    fn value(
        e: &Expr,
        state: &BTreeMap<String, (String, Ty, String)>,
        params: &BTreeMap<String, ParamSource>,
        param_types: &BTreeMap<&str, Ty>,
    ) -> Result<String, String> {
        Ok(match e {
            Expr::Int(v) => v.to_string(),
            Expr::ToBool(inner) => match **inner {
                Expr::Int(v) => (v != 0).to_string(),
                _ => return Err("not D1".into()),
            },
            Expr::Read(Place::Global(k), _) => {
                format!("state.{}", state.get(k).ok_or("not scene state")?.0)
            }
            Expr::Read(Place::Param(p), _) => match params.get(p) {
                Some(ParamSource::Input(k)) => format!("input.{k}"),
                Some(ParamSource::Const(v)) if param_types.get(p.as_str()) == Some(&Ty::Bool) => {
                    (v != &0).to_string()
                }
                Some(ParamSource::Const(v)) => v.to_string(),
                None => return Err("unbound parameter".into()),
            },
            Expr::Bin(BinOp::Add, a, b) => {
                format!(
                    "{} + {}",
                    value(a, state, params, param_types)?,
                    value(b, state, params, param_types)?
                )
            }
            _ => return Err("not D1".into()),
        })
    }
    let param_types = body
        .params
        .iter()
        .map(|(name, ty)| (name.as_str(), *ty))
        .collect();
    let mut written = BTreeSet::new();
    body.stmts
        .iter()
        .filter(|s| !matches!(s, Stmt::Return))
        .map(|s| match s {
            Stmt::Assign {
                place: Place::Global(k),
                value: v,
                ..
            } => {
                if !written.insert(k) {
                    return Err("D1 cannot assign a state key twice".into());
                }
                Ok(format!(
                    "set {} = {};",
                    state.get(k).ok_or("not scene state")?.0,
                    value(v, state, params, &param_types)?
                ))
            }
            _ => Err("not D1".into()),
        })
        .collect()
}
