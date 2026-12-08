//! Function-body shape (VATICAN-0 §10, P3).
//!
//! Builds a small typed tree of a function body from clang's JSON AST and
//! classifies it:
//!
//! * `d1`: straight-line assignments to project state whose values are
//!   literals, parameters, state and left-nested `+`, with no state read
//!   after it is written. The D1 VM reads every key from the state before
//!   the transition, so this last rule is what makes C's sequential reads
//!   and D1's snapshot reads agree.
//! * `scoped`: inside the scoped-C subset of GSSH/7 (decision D21):
//!   `int` and `bool` values only, locals, `if`/`else`, assignment and
//!   compound assignment, `++`/`--` as statements, `+ - * / %`,
//!   comparisons, `! && ||`, unary minus, and a `void` return.
//! * `open`: anything else, with the first construct that put it there.
//!
//! The tree carries no locations: provenance stays with the function's
//! element. It is built from the node alone, so it never touches the
//! walker's delta-encoded location state.

use serde_json::Value;
use std::collections::{BTreeMap, BTreeSet};

/// A value type inside the subset. C `int` is widened to the scene's 64-bit
/// integer (decision D20).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Ty {
    Int,
    Bool,
}

/// Where a value lives.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Place {
    /// A parameter, by name.
    Param(String),
    /// A local, by name (block scoping is kept by [`Stmt::Block`]).
    Local(String),
    /// A project variable with static storage, by the extractor's key.
    Global(String),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BinOp {
    Add,
    Sub,
    Mul,
    Div,
    Rem,
    Lt,
    Le,
    Gt,
    Ge,
    Eq,
    Ne,
    And,
    Or,
}

impl BinOp {
    fn from_opcode(op: &str) -> Option<Self> {
        Some(match op {
            "+" => Self::Add,
            "-" => Self::Sub,
            "*" => Self::Mul,
            "/" => Self::Div,
            "%" => Self::Rem,
            "<" => Self::Lt,
            "<=" => Self::Le,
            ">" => Self::Gt,
            ">=" => Self::Ge,
            "==" => Self::Eq,
            "!=" => Self::Ne,
            "&&" => Self::And,
            "||" => Self::Or,
            _ => return None,
        })
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Expr {
    Int(i64),
    Read(Place, Ty),
    Bin(BinOp, Box<Expr>, Box<Expr>),
    Neg(Box<Expr>),
    Not(Box<Expr>),
    /// `int` → `bool`: nonzero is true.
    ToBool(Box<Expr>),
    /// `bool` → `int`: 0 or 1.
    FromBool(Box<Expr>),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Stmt {
    /// A local; one without an initialiser starts at 0 in scoped C.
    Local {
        name: String,
        ty: Ty,
        init: Option<Expr>,
    },
    Assign {
        place: Place,
        ty: Ty,
        value: Expr,
    },
    If {
        cond: Expr,
        then: Vec<Stmt>,
        otherwise: Vec<Stmt>,
    },
    Block(Vec<Stmt>),
    Return,
}

/// A function body inside the scoped subset.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Body {
    pub params: Vec<(String, Ty)>,
    pub stmts: Vec<Stmt>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Shape {
    D1,
    Scoped,
    Open(String),
}

impl Shape {
    pub fn name(&self) -> &'static str {
        match self {
            Self::D1 => "d1",
            Self::Scoped => "scoped",
            Self::Open(_) => "open",
        }
    }
}

/// The result for one function definition.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Analysis {
    pub shape: Shape,
    /// Present unless the shape is `open`.
    pub body: Option<Body>,
}

/// Analyses a `FunctionDecl` with a body. `globals` maps the TU's
/// declaration ids to project variable keys.
pub fn analyse(function: &Value, globals: &BTreeMap<String, String>) -> Analysis {
    match build(function, globals) {
        Ok(body) => Analysis {
            shape: if is_d1(&body) {
                Shape::D1
            } else {
                Shape::Scoped
            },
            body: Some(body),
        },
        Err(reason) => Analysis {
            shape: Shape::Open(reason),
            body: None,
        },
    }
}

type Open<T> = Result<T, String>;

fn inner(node: &Value) -> &[Value] {
    node.get("inner")
        .and_then(Value::as_array)
        .map(Vec::as_slice)
        .unwrap_or(&[])
}

fn field<'v>(node: &'v Value, key: &str) -> Option<&'v str> {
    node.get(key).and_then(Value::as_str)
}

fn kind(node: &Value) -> &str {
    field(node, "kind").unwrap_or("")
}

fn qual_type(node: &Value) -> &str {
    node.get("type")
        .and_then(|t| t.get("qualType"))
        .and_then(Value::as_str)
        .unwrap_or("")
}

fn ty_of(t: &str) -> Open<Ty> {
    match t {
        "int" => Ok(Ty::Int),
        "bool" | "_Bool" => Ok(Ty::Bool),
        other => Err(format!("type {other}")),
    }
}

struct Builder<'g> {
    globals: &'g BTreeMap<String, String>,
    /// Declaration id → local name.
    locals: BTreeMap<String, String>,
}

fn build(function: &Value, globals: &BTreeMap<String, String>) -> Open<Body> {
    if function
        .get("variadic")
        .and_then(Value::as_bool)
        .unwrap_or(false)
    {
        return Err("variadic".into());
    }
    if !qual_type(function).starts_with("void (") {
        return Err("returns a value".into());
    }
    let mut params = Vec::new();
    let mut body = None;
    for c in inner(function) {
        match kind(c) {
            "ParmVarDecl" => {
                let name = field(c, "name").ok_or("unnamed parameter")?;
                params.push((name.to_string(), ty_of(qual_type(c))?));
            }
            "CompoundStmt" => body = Some(c),
            _ => {}
        }
    }
    let body = body.ok_or("no body")?;
    let mut b = Builder {
        globals,
        locals: BTreeMap::new(),
    };
    let stmts = b.block(body)?;
    Ok(Body { params, stmts })
}

impl Builder<'_> {
    fn block(&mut self, node: &Value) -> Open<Vec<Stmt>> {
        let mut out = Vec::new();
        for c in inner(node) {
            self.stmt(c, &mut out)?;
        }
        Ok(out)
    }

    /// A statement as a list: an `if` branch that is a single statement
    /// becomes a one-element list.
    fn branch(&mut self, node: &Value) -> Open<Vec<Stmt>> {
        if kind(node) == "CompoundStmt" {
            return self.block(node);
        }
        let mut out = Vec::new();
        self.stmt(node, &mut out)?;
        Ok(out)
    }

    fn stmt(&mut self, node: &Value, out: &mut Vec<Stmt>) -> Open<()> {
        match kind(node) {
            "NullStmt" => {}
            "CompoundStmt" => out.push(Stmt::Block(self.block(node)?)),
            "DeclStmt" => {
                for d in inner(node) {
                    if kind(d) != "VarDecl" {
                        return Err(format!("declaration {}", kind(d)));
                    }
                    if let Some(sc) = field(d, "storageClass") {
                        return Err(format!("{sc} local"));
                    }
                    let name = field(d, "name").ok_or("unnamed local")?.to_string();
                    let ty = ty_of(qual_type(d))?;
                    let init = match (d.get("init"), inner(d).first()) {
                        (Some(_), Some(e)) => Some(self.expr(e)?),
                        (Some(_), None) => return Err("initialiser without a value".into()),
                        _ => None,
                    };
                    let id = field(d, "id").unwrap_or("").to_string();
                    self.locals.insert(id, name.clone());
                    out.push(Stmt::Local { name, ty, init });
                }
            }
            "BinaryOperator" if field(node, "opcode") == Some("=") => {
                let [lhs, rhs] = inner(node) else {
                    return Err("malformed assignment".into());
                };
                let (place, ty) = self.place(lhs)?;
                let value = self.expr(rhs)?;
                out.push(Stmt::Assign { place, ty, value });
            }
            "CompoundAssignOperator" => {
                let op = field(node, "opcode").unwrap_or("");
                let bin = op
                    .strip_suffix('=')
                    .and_then(BinOp::from_opcode)
                    .filter(|b| {
                        matches!(
                            b,
                            BinOp::Add | BinOp::Sub | BinOp::Mul | BinOp::Div | BinOp::Rem
                        )
                    })
                    .ok_or_else(|| format!("operator {op}"))?;
                let [lhs, rhs] = inner(node) else {
                    return Err("malformed assignment".into());
                };
                let (place, ty) = self.place(lhs)?;
                if ty != Ty::Int {
                    return Err(format!("operator {op} on bool"));
                }
                let value = Expr::Bin(
                    bin,
                    Box::new(Expr::Read(place.clone(), ty)),
                    Box::new(self.expr(rhs)?),
                );
                out.push(Stmt::Assign { place, ty, value });
            }
            "UnaryOperator" if matches!(field(node, "opcode"), Some("++" | "--")) => {
                let [operand] = inner(node) else {
                    return Err("malformed increment".into());
                };
                let (place, ty) = self.place(operand)?;
                if ty != Ty::Int {
                    return Err("increment of bool".into());
                }
                let op = if field(node, "opcode") == Some("++") {
                    BinOp::Add
                } else {
                    BinOp::Sub
                };
                let value = Expr::Bin(
                    op,
                    Box::new(Expr::Read(place.clone(), ty)),
                    Box::new(Expr::Int(1)),
                );
                out.push(Stmt::Assign { place, ty, value });
            }
            "IfStmt" => {
                let parts = inner(node);
                let (cond, then, otherwise) = match parts {
                    [c, t] => (c, t, None),
                    [c, t, e] => (c, t, Some(e)),
                    _ => return Err("if with an initialiser or condition variable".into()),
                };
                let cond = self.expr(cond)?;
                let then = self.branch(then)?;
                let otherwise = match otherwise {
                    Some(e) => self.branch(e)?,
                    None => Vec::new(),
                };
                out.push(Stmt::If {
                    cond,
                    then,
                    otherwise,
                });
            }
            "ReturnStmt" if inner(node).is_empty() => out.push(Stmt::Return),
            "CallExpr" => return Err("call".into()),
            other => return Err(other.to_string()),
        }
        Ok(())
    }

    /// The target of an assignment.
    fn place(&mut self, node: &Value) -> Open<(Place, Ty)> {
        let node = strip_parens(node);
        if kind(node) != "DeclRefExpr" {
            return Err(format!("assignment to {}", kind(node)));
        }
        let place = self.reference(node)?;
        Ok((place, ty_of(qual_type(node))?))
    }

    fn reference(&self, node: &Value) -> Open<Place> {
        let decl = node.get("referencedDecl").ok_or("unresolved reference")?;
        let id = field(decl, "id").unwrap_or("");
        let name = field(decl, "name").unwrap_or("").to_string();
        match field(decl, "kind") {
            Some("ParmVarDecl") => Ok(Place::Param(name)),
            Some("VarDecl") => {
                if let Some(local) = self.locals.get(id) {
                    Ok(Place::Local(local.clone()))
                } else if let Some(key) = self.globals.get(id) {
                    Ok(Place::Global(key.clone()))
                } else {
                    Err(format!("reference to {name}, not a project variable"))
                }
            }
            Some(other) => Err(format!("reference to {other}")),
            None => Err("unresolved reference".into()),
        }
    }

    fn expr(&self, node: &Value) -> Open<Expr> {
        match kind(node) {
            "ParenExpr" => match inner(node) {
                [e] => self.expr(e),
                _ => Err("malformed parentheses".into()),
            },
            "IntegerLiteral" => {
                if ty_of(qual_type(node))? != Ty::Int {
                    return Err("bool literal".into());
                }
                field(node, "value")
                    .and_then(|v| v.parse::<i64>().ok())
                    .map(Expr::Int)
                    .ok_or_else(|| "integer literal".into())
            }
            "ImplicitCastExpr" | "CStyleCastExpr" => {
                let [e] = inner(node) else {
                    return Err("malformed cast".into());
                };
                let to = ty_of(qual_type(node))?;
                let from = ty_of(qual_type(e))?;
                let value = self.expr(e)?;
                match (field(node, "castKind").unwrap_or(""), from, to) {
                    ("LValueToRValue" | "NoOp", _, _) if from == to => Ok(value),
                    ("IntegralCast", Ty::Int, Ty::Int) => Ok(value),
                    ("IntegralCast", Ty::Bool, Ty::Int) => Ok(Expr::FromBool(Box::new(value))),
                    ("IntegralToBoolean", Ty::Int, Ty::Bool) => Ok(Expr::ToBool(Box::new(value))),
                    ("IntegralToBoolean", Ty::Bool, Ty::Bool) => Ok(value),
                    (k, _, _) => Err(format!("cast {k}")),
                }
            }
            "DeclRefExpr" => {
                let ty = ty_of(qual_type(node))?;
                Ok(Expr::Read(self.reference(node)?, ty))
            }
            "UnaryOperator" => {
                let [e] = inner(node) else {
                    return Err("malformed operator".into());
                };
                match field(node, "opcode").unwrap_or("") {
                    "-" => match self.expr(e)? {
                        Expr::Int(v) => Ok(Expr::Int(-v)),
                        v => Ok(Expr::Neg(Box::new(v))),
                    },
                    "+" => self.expr(e),
                    "!" => Ok(Expr::Not(Box::new(self.expr(e)?))),
                    "++" | "--" => Err("increment inside an expression".into()),
                    op => Err(format!("operator {op}")),
                }
            }
            "BinaryOperator" => {
                let op = field(node, "opcode").unwrap_or("");
                let bin = BinOp::from_opcode(op).ok_or_else(|| match op {
                    "=" => "assignment inside an expression".to_string(),
                    other => format!("operator {other}"),
                })?;
                let [l, r] = inner(node) else {
                    return Err("malformed operator".into());
                };
                if ty_of(qual_type(node))? != Ty::Int {
                    return Err(format!("operator {op} of bool type"));
                }
                Ok(Expr::Bin(
                    bin,
                    Box::new(self.expr(l)?),
                    Box::new(self.expr(r)?),
                ))
            }
            "CallExpr" => Err("call".into()),
            other => Err(other.to_string()),
        }
    }
}

fn strip_parens(mut node: &Value) -> &Value {
    while kind(node) == "ParenExpr" {
        match inner(node) {
            [e] => node = e,
            _ => break,
        }
    }
    node
}

/// The D1 rule: top-level assignments to globals (a trailing `return` is
/// allowed), values in the D1 grammar, and no global read after a write.
pub fn is_d1(body: &Body) -> bool {
    let stmts = match body.stmts.split_last() {
        Some((Stmt::Return, rest)) => rest,
        _ => &body.stmts[..],
    };
    if stmts.is_empty() {
        return false;
    }
    let mut written = BTreeSet::new();
    for s in stmts {
        let Stmt::Assign {
            place: Place::Global(key),
            ty,
            value,
        } = s
        else {
            return false;
        };
        let mut reads = BTreeSet::new();
        if !d1_value(value, *ty, &mut reads) || reads.iter().any(|r| written.contains(r)) {
            return false;
        }
        if !written.insert(key.clone()) {
            return false;
        }
    }
    true
}

/// D1 values: a literal, a parameter or a global, or a left-nested chain of
/// `+` over int atoms (D1 adds left to right, and `a + (b + c)` can
/// overflow where `(a + b) + c` does not).
fn d1_value(e: &Expr, ty: Ty, reads: &mut BTreeSet<String>) -> bool {
    match (e, ty) {
        (Expr::Read(Place::Global(k), t), _) if *t == ty => {
            reads.insert(k.clone());
            true
        }
        (Expr::Read(Place::Param(_), t), _) => *t == ty,
        (Expr::Int(_), Ty::Int) => true,
        (Expr::ToBool(inner), Ty::Bool) => matches!(**inner, Expr::Int(_)),
        (Expr::Bin(BinOp::Add, l, r), Ty::Int) => d1_value(l, Ty::Int, reads) && d1_atom(r, reads),
        _ => false,
    }
}

fn d1_atom(e: &Expr, reads: &mut BTreeSet<String>) -> bool {
    match e {
        Expr::Bin(..) => false,
        e => d1_value(e, Ty::Int, reads),
    }
}

/// Locals of a function that keep a literal initial value: `int`/`bool`,
/// not `static`, initialised by an integer literal (possibly negated), and
/// never the target of `=`, a compound assignment, `++` or `--` in the
/// function. Taking the address (`&amount`, as a raygui value box does) is
/// not an assignment here: the widget owns that variable. Names declared
/// twice in the function are left out.
pub fn constant_locals(function: &Value) -> BTreeMap<String, i64> {
    let mut decls: BTreeMap<String, (String, Option<i64>)> = BTreeMap::new();
    let mut names: BTreeMap<String, usize> = BTreeMap::new();
    let mut assigned: BTreeSet<String> = BTreeSet::new();
    fn literal(node: &Value) -> Option<i64> {
        match kind(node) {
            "IntegerLiteral" => field(node, "value")?.parse().ok(),
            "ImplicitCastExpr" | "ParenExpr" => match inner(node) {
                [e] => literal(e),
                _ => None,
            },
            "UnaryOperator" if field(node, "opcode") == Some("-") => match inner(node) {
                [e] => literal(e).map(|v| -v),
                _ => None,
            },
            _ => None,
        }
    }
    fn target_id(node: &Value) -> Option<String> {
        let node = strip_parens(node);
        (kind(node) == "DeclRefExpr")
            .then(|| node.get("referencedDecl").and_then(|d| field(d, "id")))
            .flatten()
            .map(str::to_string)
    }
    fn walk(
        node: &Value,
        decls: &mut BTreeMap<String, (String, Option<i64>)>,
        names: &mut BTreeMap<String, usize>,
        assigned: &mut BTreeSet<String>,
    ) {
        match kind(node) {
            "VarDecl" if field(node, "storageClass").is_none() => {
                if let (Some(id), Some(name)) = (field(node, "id"), field(node, "name")) {
                    *names.entry(name.to_string()).or_default() += 1;
                    let value = match (
                        ty_of(qual_type(node)),
                        node.get("init"),
                        inner(node).first(),
                    ) {
                        (Ok(_), Some(_), Some(e)) => literal(e),
                        _ => None,
                    };
                    decls.insert(id.to_string(), (name.to_string(), value));
                }
            }
            "BinaryOperator" if field(node, "opcode") == Some("=") => {
                if let Some(id) = inner(node).first().and_then(target_id) {
                    assigned.insert(id);
                }
            }
            "CompoundAssignOperator" => {
                if let Some(id) = inner(node).first().and_then(target_id) {
                    assigned.insert(id);
                }
            }
            "UnaryOperator" if matches!(field(node, "opcode"), Some("++" | "--")) => {
                if let Some(id) = inner(node).first().and_then(target_id) {
                    assigned.insert(id);
                }
            }
            _ => {}
        }
        for c in inner(node) {
            walk(c, decls, names, assigned);
        }
    }
    for c in inner(function) {
        if kind(c) == "CompoundStmt" {
            walk(c, &mut decls, &mut names, &mut assigned);
        }
    }
    decls
        .into_iter()
        .filter(|(id, (name, _))| !assigned.contains(id) && names.get(name) == Some(&1))
        .filter_map(|(_, (name, value))| Some((name, value?)))
        .collect()
}

/// One raylib draw call with all-literal arguments.
#[derive(Debug, Clone, PartialEq)]
pub struct Draw {
    pub callee: String,
    pub args: Vec<goya_fair::SemanticsValue>,
}

/// A function whose whole body is `switch (param)` over integer cases, each
/// case only draw calls with literal arguments and ending in `break` (the
/// last may fall off the end). Its picture depends on the parameter alone,
/// so it is a finite state model: one state per case, plus "any other
/// value", which is the `default` case or nothing (VATICAN-0 §11).
#[derive(Debug, Clone, PartialEq)]
pub struct DrawSwitch {
    /// The parameter switched on, and its position in the parameter list.
    pub param: String,
    pub index: usize,
    /// Case labels and their draws, in source order.
    pub cases: Vec<(Vec<i64>, Vec<Draw>)>,
    /// The `default` case's draws; `None` when there is no `default`.
    pub default: Option<Vec<Draw>>,
}

/// Draw calls a [`DrawSwitch`] may hold, with their argument counts.
pub const SWITCH_DRAWS: &[(&str, usize)] =
    &[("DrawRectangle", 5), ("DrawCircle", 4), ("DrawLine", 5)];

/// Reads a [`DrawSwitch`], or `None` when the function is anything else.
pub fn draw_switch(function: &Value) -> Option<DrawSwitch> {
    if !qual_type(function).starts_with("void (") {
        return None;
    }
    let mut params: Vec<String> = Vec::new();
    let mut body = None;
    for c in inner(function) {
        match kind(c) {
            "ParmVarDecl" => {
                if qual_type(c) != "int" {
                    return None;
                }
                params.push(field(c, "name")?.to_string());
            }
            "CompoundStmt" => body = Some(c),
            _ => {}
        }
    }
    let stmts: Vec<&Value> = inner(body?)
        .iter()
        .filter(|s| !matches!(kind(s), "NullStmt"))
        .collect();
    let switch = match stmts.as_slice() {
        [s] => *s,
        [s, r] if kind(r) == "ReturnStmt" && inner(r).is_empty() => *s,
        _ => return None,
    };
    if kind(switch) != "SwitchStmt" {
        return None;
    }
    let [cond, cases] = inner(switch) else {
        return None;
    };
    let mut on = cond;
    while matches!(kind(on), "ImplicitCastExpr" | "ParenExpr") {
        on = inner(on).first()?;
    }
    let decl = on.get("referencedDecl")?;
    if kind(on) != "DeclRefExpr" || field(decl, "kind") != Some("ParmVarDecl") {
        return None;
    }
    let param = field(decl, "name")?.to_string();
    let index = params.iter().position(|p| *p == param)?;
    if kind(cases) != "CompoundStmt" {
        return None;
    }

    // Groups: (labels, is_default, draws, closed by break).
    let mut groups: Vec<(Vec<i64>, bool, Vec<Draw>, bool)> = Vec::new();
    fn label(node: &Value) -> Option<i64> {
        match crate::ast::literal(node)? {
            goya_fair::SemanticsValue::Int(v) => Some(v),
            _ => None,
        }
    }
    fn draw(node: &Value) -> Option<Draw> {
        // `literal` preserves spelling values through explicit casts,
        // which is insufficient for geometry (e.g. (int)12.5). Refuse
        // those rather than silently choosing the pre-cast value.
        fn has_cast(node: &Value) -> bool {
            kind(node) == "CStyleCastExpr" || inner(node).iter().any(has_cast)
        }
        let parts = inner(node);
        let callee = crate::ast::direct_callee(parts.first()?)?;
        let (_, count) = SWITCH_DRAWS.iter().find(|(n, _)| *n == callee)?;
        if parts[1..].iter().any(has_cast) {
            return None;
        }
        let args = parts[1..]
            .iter()
            .map(crate::ast::literal)
            .collect::<Option<Vec<_>>>()?;
        (args.len() == *count).then_some(Draw { callee, args })
    }
    // A statement inside the switch body; `None` refuses the function.
    fn statement(node: &Value, groups: &mut Vec<(Vec<i64>, bool, Vec<Draw>, bool)>) -> Option<()> {
        let open = |groups: &mut Vec<(Vec<i64>, bool, Vec<Draw>, bool)>, l: Option<i64>| {
            match groups.last_mut() {
                // Stacked labels (`case 0: case 1:`) share one group.
                Some((labels, false, draws, false)) if draws.is_empty() && l.is_some() => {
                    labels.extend(l);
                    Some(())
                }
                // Falling into a new case from one that drew is refused.
                Some((_, _, draws, false)) if !draws.is_empty() => None,
                _ => {
                    groups.push((l.into_iter().collect(), l.is_none(), Vec::new(), false));
                    Some(())
                }
            }
        };
        match kind(node) {
            "CaseStmt" => {
                let parts = inner(node);
                let (value, sub) = match parts {
                    [v, s] => (v, s),
                    _ => return None,
                };
                open(groups, Some(label(value)?))?;
                statement(sub, groups)
            }
            "DefaultStmt" => {
                open(groups, None)?;
                statement(inner(node).first()?, groups)
            }
            "CallExpr" => {
                let d = draw(node)?;
                match groups.last_mut() {
                    Some((_, _, draws, false)) => {
                        draws.push(d);
                        Some(())
                    }
                    _ => None,
                }
            }
            "BreakStmt" => match groups.last_mut() {
                Some((_, _, _, closed @ false)) => {
                    *closed = true;
                    Some(())
                }
                _ => None,
            },
            "NullStmt" => Some(()),
            _ => None,
        }
    }
    for s in inner(cases) {
        statement(s, &mut groups)?;
    }
    let mut seen = BTreeSet::new();
    let mut out = DrawSwitch {
        param,
        index,
        cases: Vec::new(),
        default: None,
    };
    for (labels, is_default, draws, _) in groups {
        if is_default {
            // `case 3: default:` would need the labels kept too; refuse it.
            if out.default.is_some() || !labels.is_empty() {
                return None;
            }
            out.default = Some(draws);
        } else {
            if !labels.iter().all(|l| seen.insert(*l)) {
                return None;
            }
            out.cases.push((labels, draws));
        }
    }
    (!out.cases.is_empty()).then_some(out)
}
