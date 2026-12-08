//! GY-SCOPED-C/0 unit emission (GSSH/7, decision D21).
//!
//! A unit is self-contained C99: it includes only `<stdint.h>`, declares
//! the interaction's state and input structs, defines the checked helpers
//! it uses, and defines one entry function:
//!
//! ```c
//! int <entry>(<entry>_state *state, const <entry>_input *input);
//! ```
//!
//! `int` keys are `int64_t` and `bool` keys `uint8_t` (0 or 1), as struct
//! members named by the keys in sorted order; an interaction with no keys
//! of a kind takes `void *` there instead. The entry returns 0 on success,
//! 1 on 64-bit overflow and 2 on division by zero. The caller passes a
//! scratch copy of the state and commits it only on 0, which matches D1:
//! a transition either commits whole or not at all.
//!
//! C `int` is widened (decision D20): every `+ - *`, unary minus, `/` and
//! `%` is checked at 64 bits, so overflow that is undefined in the source
//! becomes a refused transition, exactly where D1's `checked_add` refuses.

use goya_disparate_c::body::{BinOp, Body, Expr, Place, Stmt, Ty};
use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Write as _;

/// The calling convention emitted units implement.
pub const ABI: &str = "GY-SCOPED-C/0";

/// Where a C parameter's value comes from.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ParamSource {
    /// An interaction input, by key.
    Input(String),
    /// A constant from the call site.
    Const(i64),
}

/// Everything the emitter needs for one interaction.
pub struct Unit<'a> {
    pub entry: &'a str,
    /// Where the logic came from, for the header comment.
    pub origin: &'a str,
    /// Project variable key → (scene state key, type).
    pub state: &'a BTreeMap<String, (String, Ty)>,
    /// Input key → type.
    pub inputs: &'a BTreeMap<String, Ty>,
    pub params: &'a BTreeMap<String, ParamSource>,
    pub body: &'a Body,
}

#[derive(Default)]
struct Out {
    lines: Vec<String>,
    depth: usize,
    temps: usize,
    helpers: BTreeSet<&'static str>,
}

impl Out {
    fn line(&mut self, s: impl AsRef<str>) {
        self.lines
            .push(format!("{}{}", "    ".repeat(self.depth), s.as_ref()));
    }
    fn temp(&mut self) -> String {
        self.temps += 1;
        format!("t{}", self.temps)
    }
}

fn c_type(ty: Ty) -> &'static str {
    match ty {
        Ty::Int => "int64_t",
        Ty::Bool => "uint8_t",
    }
}

/// Canonical checked arithmetic templates emitted in GY-SCOPED-C/0 units.
/// Consumers validating units must admit these exact helper bodies rather
/// than trusting a helper's name or signature alone.
pub const CHECKED_HELPERS: &[(&str, &str)] = &[
    (
        "add",
        "static int goya_checked_add(int64_t a, int64_t b, int64_t *r)\n{\n    if ((b > 0 && a > INT64_MAX - b) || (b < 0 && a < INT64_MIN - b))\n        return 1;\n    *r = a + b;\n    return 0;\n}\n",
    ),
    (
        "sub",
        "static int goya_checked_sub(int64_t a, int64_t b, int64_t *r)\n{\n    if ((b < 0 && a > INT64_MAX + b) || (b > 0 && a < INT64_MIN + b))\n        return 1;\n    *r = a - b;\n    return 0;\n}\n",
    ),
    (
        "mul",
        "static int goya_checked_mul(int64_t a, int64_t b, int64_t *r)\n{\n    if (a > 0) {\n        if (b > 0) {\n            if (a > INT64_MAX / b)\n                return 1;\n        } else if (b < INT64_MIN / a) {\n            return 1;\n        }\n    } else if (a < 0) {\n        if (b > 0) {\n            if (a < INT64_MIN / b)\n                return 1;\n        } else if (b < 0 && a < INT64_MAX / b) {\n            return 1;\n        }\n    }\n    *r = a * b;\n    return 0;\n}\n",
    ),
    (
        "div",
        "static int goya_checked_div(int64_t a, int64_t b, int64_t *r)\n{\n    if (b == 0)\n        return 2;\n    if (a == INT64_MIN && b == -1)\n        return 1;\n    *r = a / b;\n    return 0;\n}\n",
    ),
    (
        "rem",
        "static int goya_checked_rem(int64_t a, int64_t b, int64_t *r)\n{\n    if (b == 0)\n        return 2;\n    if (a == INT64_MIN && b == -1)\n        return 1;\n    *r = a % b;\n    return 0;\n}\n",
    ),
];

/// Emits the unit's source text.
pub fn emit(unit: &Unit) -> Result<String, String> {
    let mut out = Out {
        depth: 1,
        ..Out::default()
    };
    // Parameters become locals, so a C assignment to a parameter stays a
    // local assignment, as in the source.
    for (name, ty) in &unit.body.params {
        let source = unit
            .params
            .get(name)
            .ok_or_else(|| format!("parameter {name} has no source"))?;
        let value = match source {
            ParamSource::Input(key) => format!("input->{key}"),
            ParamSource::Const(v) => int_literal(*v),
        };
        let value = match ty {
            Ty::Int => value,
            Ty::Bool => format!("({value} != 0)"),
        };
        out.line(format!("int64_t p_{name} = {value};"));
        out.line(format!("(void)p_{name};"));
    }
    if unit.inputs.is_empty() {
        out.line("(void)input;");
    }
    if unit.state.is_empty() {
        out.line("(void)state;");
    }
    stmts(unit, &unit.body.stmts, &mut out)?;
    out.line("return 0;");

    let mut s = String::new();
    let _ = writeln!(
        s,
        "/* Generated by goya-vatican from {}. {ABI}; see docs/gssh/GSSH-7.md.\n * C int is widened to int64_t and every operation is checked (decision D20).\n * Do not edit: the scene pins this file's SHA-256. */\n#include <stdint.h>\n",
        unit.origin
    );
    let state_t = struct_decl(
        &mut s,
        &format!("{}_state", unit.entry),
        unit.state.values().map(|(k, t)| (k.as_str(), *t)).collect(),
    );
    let input_t = struct_decl(
        &mut s,
        &format!("{}_input", unit.entry),
        unit.inputs.iter().map(|(k, t)| (k.as_str(), *t)).collect(),
    );
    for (name, text) in CHECKED_HELPERS {
        if out.helpers.contains(name) {
            s.push_str(text);
            s.push('\n');
        }
    }
    let _ = writeln!(
        s,
        "int {entry}({state_t} *state, const {input_t} *input);\n\nint {entry}({state_t} *state, const {input_t} *input)\n{{",
        entry = unit.entry
    );
    for l in &out.lines {
        s.push_str(l);
        s.push('\n');
    }
    s.push_str("}\n");
    Ok(s)
}

/// Declares a struct of keys and returns its type name, or `void` when
/// there are no keys.
fn struct_decl(s: &mut String, name: &str, mut keys: Vec<(&str, Ty)>) -> String {
    if keys.is_empty() {
        return "void".into();
    }
    keys.sort_by(|a, b| a.0.cmp(b.0));
    let _ = writeln!(s, "typedef struct {{");
    for (k, t) in keys {
        let _ = writeln!(s, "    {} {k};", c_type(t));
    }
    let _ = writeln!(s, "}} {name};\n");
    name.to_string()
}

fn int_literal(v: i64) -> String {
    if v == i64::MIN {
        "INT64_MIN".into()
    } else if v < 0 {
        format!("(-INT64_C({}))", v.unsigned_abs())
    } else {
        format!("INT64_C({v})")
    }
}

fn place(unit: &Unit, p: &Place) -> Result<String, String> {
    match p {
        Place::Param(n) => Ok(format!("p_{n}")),
        Place::Local(n) => Ok(format!("l_{n}")),
        Place::Global(k) => unit
            .state
            .get(k)
            .map(|(name, _)| format!("state->{name}"))
            .ok_or_else(|| format!("variable {k} is not scene state")),
    }
}

fn stmts(unit: &Unit, list: &[Stmt], out: &mut Out) -> Result<(), String> {
    for st in list {
        match st {
            Stmt::Local { name, ty, init } => {
                let v = match init {
                    Some(e) => expr(unit, e, out)?,
                    None => "0".into(),
                };
                let _ = ty;
                out.line(format!("int64_t l_{name} = {v};"));
                out.line(format!("(void)l_{name};"));
            }
            Stmt::Assign {
                place: p,
                ty,
                value,
            } => {
                let v = expr(unit, value, out)?;
                let target = place(unit, p)?;
                match (p, ty) {
                    (Place::Global(_), Ty::Bool) => {
                        out.line(format!("{target} = (uint8_t)({v} != 0);"))
                    }
                    _ => out.line(format!("{target} = {v};")),
                }
            }
            Stmt::If {
                cond,
                then,
                otherwise,
            } => {
                let c = expr(unit, cond, out)?;
                out.line(format!("if ({c} != 0) {{"));
                out.depth += 1;
                stmts(unit, then, out)?;
                out.depth -= 1;
                if otherwise.is_empty() {
                    out.line("}");
                } else {
                    out.line("} else {");
                    out.depth += 1;
                    stmts(unit, otherwise, out)?;
                    out.depth -= 1;
                    out.line("}");
                }
            }
            Stmt::Block(inner) => {
                out.line("{");
                out.depth += 1;
                stmts(unit, inner, out)?;
                out.depth -= 1;
                out.line("}");
            }
            Stmt::Return => out.line("return 0;"),
        }
    }
    Ok(())
}

/// Lowers an expression, emitting its checks, and returns a side-effect-free
/// operand.
fn expr(unit: &Unit, e: &Expr, out: &mut Out) -> Result<String, String> {
    Ok(match e {
        Expr::Int(v) => int_literal(*v),
        Expr::Read(p, Ty::Bool) => format!("((int64_t){})", place(unit, p)?),
        Expr::Read(p, Ty::Int) => place(unit, p)?,
        Expr::Neg(a) => {
            let a = expr(unit, a, out)?;
            out.helpers.insert("sub");
            let t = out.temp();
            out.line(format!("int64_t {t};"));
            out.line(format!(
                "if (goya_checked_sub(INT64_C(0), {a}, &{t})) return 1;"
            ));
            t
        }
        Expr::Not(a) => format!("({} == 0)", expr(unit, a, out)?),
        Expr::ToBool(a) => format!("({} != 0)", expr(unit, a, out)?),
        Expr::FromBool(a) => expr(unit, a, out)?,
        Expr::Bin(op @ (BinOp::And | BinOp::Or), a, b) => {
            let t = out.temp();
            let a = expr(unit, a, out)?;
            out.line(format!(
                "int64_t {t} = {};",
                if *op == BinOp::And { 0 } else { 1 }
            ));
            let test = if *op == BinOp::And { "!=" } else { "==" };
            out.line(format!("if ({a} {test} 0) {{"));
            out.depth += 1;
            let b = expr(unit, b, out)?;
            out.line(format!("{t} = ({b} != 0);"));
            out.depth -= 1;
            out.line("}");
            t
        }
        Expr::Bin(op, a, b) => {
            let a = expr(unit, a, out)?;
            let b = expr(unit, b, out)?;
            let compare = |sym: &str| format!("((int64_t)({a} {sym} {b}))");
            match op {
                BinOp::Add | BinOp::Sub | BinOp::Mul => {
                    let name = match op {
                        BinOp::Add => "add",
                        BinOp::Sub => "sub",
                        _ => "mul",
                    };
                    out.helpers.insert(name);
                    let t = out.temp();
                    out.line(format!("int64_t {t};"));
                    out.line(format!(
                        "if (goya_checked_{name}({a}, {b}, &{t})) return 1;"
                    ));
                    t
                }
                BinOp::Div | BinOp::Rem => {
                    let name = if *op == BinOp::Div { "div" } else { "rem" };
                    out.helpers.insert(name);
                    let t = out.temp();
                    out.line(format!("int64_t {t};"));
                    out.line(format!("if ({b} == 0) return 2;"));
                    out.line(format!(
                        "if (goya_checked_{name}({a}, {b}, &{t})) return 1;"
                    ));
                    t
                }
                BinOp::Lt => compare("<"),
                BinOp::Le => compare("<="),
                BinOp::Gt => compare(">"),
                BinOp::Ge => compare(">="),
                BinOp::Eq => compare("=="),
                BinOp::Ne => compare("!="),
                BinOp::And | BinOp::Or => unreachable!("handled above"),
            }
        }
    })
}
