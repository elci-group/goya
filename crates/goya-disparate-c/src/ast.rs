//! Reading clang's JSON AST into facts about project source.
//!
//! Clang prints a location's `file` only when it differs from the last
//! location printed, and its `line` only when the file or line changed.
//! The walker therefore visits every node, project or not, in clang's print
//! order: `loc` (spelling, then expansion), `range.begin`, `range.end`, then
//! `inner`. Positions use the expansion location, which is where a macro
//! was used in the source.
//!
//! Clang reports real (spelling) files and lines here, not the ones a
//! `#line` directive presumes. Every line the tracker resolves for a
//! project file is still checked against the file's own text: a mismatch
//! means the encoding is not what this walker expects, and extraction stops
//! instead of attributing facts to the wrong place.

use goya_fair::SemanticsValue;
use serde_json::Value;
use std::collections::{BTreeMap, BTreeSet};

/// Deepest AST nesting walked before giving up.
const MAX_DEPTH: usize = 20_000;

/// A project source file: its text and line starts.
pub struct SourceText {
    pub text: String,
    line_starts: Vec<usize>,
}

impl SourceText {
    pub fn new(text: String) -> Self {
        let mut line_starts = vec![0];
        line_starts.extend(
            text.bytes()
                .enumerate()
                .filter(|(_, b)| *b == b'\n')
                .map(|(i, _)| i + 1),
        );
        SourceText { text, line_starts }
    }

    /// 1-based line of a byte offset.
    pub fn line_of(&self, offset: usize) -> u64 {
        match self.line_starts.binary_search(&offset) {
            Ok(i) => i as u64 + 1,
            Err(i) => i as u64,
        }
    }

    /// The text of `[start, end)`, if it is a valid range.
    pub fn slice(&self, start: u64, end: u64) -> Option<&str> {
        let (s, e) = (usize::try_from(start).ok()?, usize::try_from(end).ok()?);
        self.text.get(s..e)
    }
}

/// A position in a project file.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub struct Site {
    pub file: String,
    pub start: u64,
    pub end: u64,
    pub line: u64,
}

/// How an expression uses a variable.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Mode {
    Read,
    Write,
    ReadWrite,
    /// Its address is taken, or an array decays to a pointer: any later
    /// read or write through that pointer is invisible here.
    Escape,
    /// The callee position of a call.
    Callee,
}

/// One argument of a call.
#[derive(Debug, Clone)]
pub struct Arg {
    /// Source text of the argument at its expansion site (a macro name
    /// stays a macro name).
    pub text: Option<String>,
    /// Its value, when it is a literal or a compound literal of literals.
    pub value: Option<SemanticsValue>,
}

/// A direct or indirect call inside a function.
#[derive(Debug, Clone)]
pub struct Call {
    /// The called function's name; `None` for a call through a pointer.
    pub callee: Option<String>,
    /// Resolved after the translation unit: the key of a project function.
    pub callee_key: Option<String>,
    /// The header that declares the callee, when it is not project source.
    pub callee_header: Option<String>,
    pub site: Option<Site>,
    pub args: Vec<Arg>,
    /// The innermost switch case enclosing the call, if any.
    pub case: Option<CaseOf>,
    /// The call whose result guards this one: the condition of the
    /// innermost enclosing `if` whose condition is a direct call and whose
    /// then-branch holds this call.
    pub guard: Option<Site>,
    /// Why this source call is not safe to reconstruct as visible UI or
    /// an interaction. It remains in FAIR regardless.
    pub reconstruction_limit: Option<String>,
    /// The call was admitted under the canonical raylib frame loop;
    /// resolved declaration provenance is checked after the full TU walk.
    pub frame_loop: bool,
}

/// A use of a project variable.
#[derive(Debug, Clone)]
pub struct VarRef {
    pub key: String,
    pub name: String,
    pub mode: Mode,
    pub site: Option<Site>,
}

/// A `switch` statement.
#[derive(Debug, Clone)]
pub struct Switch {
    pub on: Option<String>,
    pub cases: Vec<String>,
    pub default: bool,
    pub line: u64,
    /// Labels of the case being walked.
    current: Vec<String>,
    /// Labels stacked directly on the next one (`case 0: case 1:`).
    carry: Vec<String>,
}

impl Switch {
    /// Enters the statement under a label.
    fn enter(&mut self, label: String, substatement: Option<&Value>) {
        let mut labels = std::mem::take(&mut self.carry);
        labels.push(label);
        if substatement.is_some_and(|c| matches!(kind(c), "CaseStmt" | "DefaultStmt")) {
            self.carry = labels;
        } else {
            self.current = labels;
        }
    }
}

/// The case a call sits under: the switch's line and the case labels.
#[derive(Debug, Clone)]
pub struct CaseOf {
    pub switch_line: u64,
    pub labels: Vec<String>,
}

/// A function definition in project source.
#[derive(Debug, Clone)]
pub struct Function {
    pub key: String,
    pub name: String,
    pub is_static: bool,
    pub site: Site,
    pub signature: String,
    pub params: Vec<String>,
    pub variadic: bool,
    pub calls: Vec<Call>,
    pub var_refs: Vec<VarRef>,
    pub function_refs: BTreeSet<String>,
    pub opaque: BTreeSet<&'static str>,
    pub switches: Vec<Switch>,
    pub allocates: bool,
    /// Names of globals declared `extern` in project source whose
    /// definition was not seen in this translation unit (resolved later).
    pub extern_globals: BTreeSet<String>,
    /// Body shape and, inside the scoped subset, the body itself.
    pub logic: crate::body::Analysis,
    /// Locals that keep their literal initial value ([`crate::body::constant_locals`]).
    pub constant_locals: BTreeMap<String, i64>,
    /// The body as a finite picture ([`crate::body::draw_switch`]).
    pub draw_switch: Option<crate::body::DrawSwitch>,
}

/// A variable with static storage in project source.
#[derive(Debug, Clone)]
pub struct Variable {
    pub key: String,
    pub name: String,
    pub site: Site,
    pub type_: String,
    pub storage: &'static str,
    /// The function, for a `static` local.
    pub scope: Option<String>,
    pub is_const: bool,
    pub init: Option<String>,
}

/// A type declaration in project source (struct, union, enum or typedef).
#[derive(Debug, Clone)]
pub struct TypeDecl {
    pub observed: &'static str,
    pub site: Site,
    pub semantics: BTreeMap<String, SemanticsValue>,
}

/// Everything learned from one translation unit.
#[derive(Debug, Default)]
pub struct Facts {
    pub functions: Vec<Function>,
    pub variables: Vec<Variable>,
    pub types: Vec<TypeDecl>,
}

#[derive(Clone)]
struct Loc {
    file: Option<String>,
    line: Option<u64>,
    offset: Option<u64>,
    tok_len: u64,
}

struct Walker<'a> {
    project: &'a BTreeMap<String, SourceText>,
    file: Option<String>,
    line: Option<u64>,
    facts: Facts,
    /// Per-TU declaration id → project variable key.
    var_ids: BTreeMap<String, (String, String)>,
    /// Per-TU declaration id → name of an `extern` project global.
    extern_ids: BTreeMap<String, String>,
    /// Functions declared outside project source: name → header.
    decl_headers: BTreeMap<String, String>,
    /// Static functions defined in this TU: name → key.
    tu_statics: BTreeMap<String, String>,
    current: Option<Function>,
    switches: Vec<Switch>,
    /// Sites of calls guarding the branch being walked.
    guards: Vec<Site>,
    flow: crate::control_flow::Calls,
}

/// Normalises a path as clang printed it, relative to the extraction root.
/// Returns `None` for paths that leave the root.
pub fn normalise(path: &str) -> Option<String> {
    if path.starts_with('/') {
        return None;
    }
    let mut parts: Vec<&str> = Vec::new();
    for part in path.split('/') {
        match part {
            "" | "." => {}
            ".." => {
                parts.pop()?;
            }
            p => parts.push(p),
        }
    }
    Some(parts.join("/"))
}

/// Walks one translation unit's JSON AST.
pub fn walk(tu: &Value, project: &BTreeMap<String, SourceText>) -> Result<Facts, String> {
    let mut w = Walker {
        project,
        file: None,
        line: None,
        facts: Facts::default(),
        var_ids: BTreeMap::new(),
        extern_ids: BTreeMap::new(),
        decl_headers: BTreeMap::new(),
        tu_statics: BTreeMap::new(),
        current: None,
        switches: Vec::new(),
        guards: Vec::new(),
        flow: crate::control_flow::Calls::default(),
    };
    for node in children(tu) {
        w.top_level(node)?;
    }
    // Calls resolve after the walk: a static function may be defined after
    // its first call.
    let Walker {
        mut facts,
        tu_statics,
        decl_headers,
        ..
    } = w;
    let project_names: BTreeSet<String> = facts.functions.iter().map(|f| f.name.clone()).collect();
    let real_frame_loop = !project_names.contains("WindowShouldClose")
        && decl_headers
            .get("WindowShouldClose")
            .is_some_and(|header| crate::tables::framework_of_header(header) == Some("raylib"));
    for f in &mut facts.functions {
        for c in &mut f.calls {
            if let Some(name) = &c.callee {
                c.callee_key = Some(
                    tu_statics
                        .get(name)
                        .cloned()
                        .unwrap_or_else(|| name.clone()),
                );
                c.callee_header = decl_headers.get(name).cloned();
            }
            if c.frame_loop && !real_frame_loop {
                c.reconstruction_limit =
                    Some("frame-loop condition is not raylib WindowShouldClose".into());
            }
        }
    }
    validate_framework_calls(&mut facts);
    Ok(facts)
}

/// Adapter assumptions must survive resolution of all project providers,
/// including definitions from other translation units.
pub(crate) fn validate_framework_calls(facts: &mut Facts) {
    let project_names: BTreeSet<String> = facts.functions.iter().map(|f| f.name.clone()).collect();
    for f in &mut facts.functions {
        if project_names.contains("WindowShouldClose") {
            for call in &mut f.calls {
                if call.frame_loop {
                    call.reconstruction_limit = Some("frame-loop condition resolves to a project function, not raylib WindowShouldClose".into());
                }
            }
        }
        // A spelling match alone cannot establish that a C call draws:
        // a project may define its own DrawRectangle/DrawCircle/DrawLine.
        if f.draw_switch.is_some()
            && f.calls.iter().any(|c| {
                let Some(name) = c.callee.as_deref() else {
                    return true;
                };
                !crate::body::SWITCH_DRAWS
                    .iter()
                    .any(|(draw, _)| *draw == name)
                    || project_names.contains(name)
                    || c.callee_header
                        .as_deref()
                        .and_then(crate::tables::framework_of_header)
                        != Some("raylib")
            })
        {
            f.draw_switch = None;
        }
    }
}

fn children(node: &Value) -> &[Value] {
    node.get("inner")
        .and_then(Value::as_array)
        .map_or(&[], Vec::as_slice)
}

fn kind(node: &Value) -> &str {
    node.get("kind").and_then(Value::as_str).unwrap_or("")
}

fn name(node: &Value) -> &str {
    node.get("name").and_then(Value::as_str).unwrap_or("")
}

fn qual_type(node: &Value) -> String {
    node.pointer("/type/qualType")
        .and_then(Value::as_str)
        .unwrap_or("")
        .to_string()
}

fn str_field<'v>(node: &'v Value, key: &str) -> Option<&'v str> {
    node.get(key).and_then(Value::as_str)
}

impl<'a> Walker<'a> {
    /// Consumes one bare location, updating the delta state.
    fn bare(&mut self, v: &Value) -> Loc {
        if let Some(f) = v.get("file").and_then(Value::as_str) {
            self.file = Some(f.to_string());
        }
        if let Some(l) = v.get("line").and_then(Value::as_u64) {
            self.line = Some(l);
        }
        let offset = v.get("offset").and_then(Value::as_u64);
        Loc {
            file: offset.and(self.file.clone()),
            line: offset.and(self.line),
            offset,
            tok_len: v.get("tokLen").and_then(Value::as_u64).unwrap_or(0),
        }
    }

    /// Consumes a location that may be a macro pair; returns the expansion.
    fn loc(&mut self, v: Option<&Value>) -> Option<Loc> {
        let v = v?;
        if v.get("spellingLoc").is_some() || v.get("expansionLoc").is_some() {
            if let Some(s) = v.get("spellingLoc") {
                self.bare(s);
            }
            return v.get("expansionLoc").map(|e| self.bare(e));
        }
        Some(self.bare(v))
    }

    /// Consumes a node's own locations and returns its project site, if any.
    fn site(&mut self, node: &Value) -> Result<Option<Site>, String> {
        self.loc(node.get("loc"));
        let begin = self.loc(node.pointer("/range/begin"));
        let end = self.loc(node.pointer("/range/end"));
        let Some(begin) = begin else { return Ok(None) };
        let (Some(file), Some(line), Some(start)) = (begin.file, begin.line, begin.offset) else {
            return Ok(None);
        };
        let Some(rel) = normalise(&file) else {
            return Ok(None);
        };
        let Some(src) = self.project.get(&rel) else {
            return Ok(None);
        };
        let actual = src.line_of(start as usize);
        if actual != line {
            return Err(format!(
                "clang placed offset {start} of {rel} on line {line}, but it is on line {actual}; \
                 the AST location encoding is not what this extractor expects"
            ));
        }
        let end = match end {
            Some(Loc {
                file: Some(f),
                offset: Some(o),
                tok_len,
                ..
            }) if normalise(&f).as_deref() == Some(rel.as_str()) => o + tok_len,
            _ => start,
        };
        let end = if end >= start && (end as usize) <= src.text.len() {
            end
        } else {
            start
        };
        Ok(Some(Site {
            file: rel,
            start,
            end,
            line,
        }))
    }

    fn text(&self, site: &Option<Site>) -> Option<String> {
        let s = site.as_ref()?;
        self.project
            .get(&s.file)?
            .slice(s.start, s.end)
            .map(str::to_string)
    }

    /// Visits a subtree only to keep the location state in step.
    fn skip(&mut self, node: &Value, depth: usize) -> Result<(), String> {
        if depth > MAX_DEPTH {
            return Err(format!("AST deeper than {MAX_DEPTH}"));
        }
        self.site(node)?;
        for c in children(node) {
            self.skip(c, depth + 1)?;
        }
        Ok(())
    }

    fn top_level(&mut self, node: &Value) -> Result<(), String> {
        let k = kind(node).to_string();
        // Peek at the file before consuming: the site is only known for
        // project nodes, but non-project declarations matter too.
        let site = self.site(node)?;
        let in_project = site.is_some();
        match k.as_str() {
            "FunctionDecl" => {
                let has_body = children(node).iter().any(|c| kind(c) == "CompoundStmt");
                if !in_project && !has_body {
                    if let Some(f) = self.file.clone() {
                        self.decl_headers.entry(name(node).to_string()).or_insert(f);
                    }
                }
                match (site, has_body) {
                    (Some(site), true) => self.function(node, site),
                    _ => self.children_of(node, 1),
                }
            }
            "VarDecl" => {
                if let Some(site) = site {
                    self.variable(node, site, None);
                }
                self.children_of(node, 1)
            }
            "RecordDecl" | "EnumDecl" | "TypedefDecl" => {
                let decl = site.map(|s| self.type_decl(node, s));
                self.children_of(node, 1)?;
                if let Some(Some(d)) = decl {
                    self.facts.types.push(d);
                }
                Ok(())
            }
            _ => self.children_of(node, 1),
        }
    }

    fn children_of(&mut self, node: &Value, depth: usize) -> Result<(), String> {
        for c in children(node) {
            self.skip(c, depth)?;
        }
        Ok(())
    }

    fn variable(&mut self, node: &Value, site: Site, scope: Option<&str>) {
        let id = str_field(node, "id").unwrap_or("").to_string();
        let var_name = name(node).to_string();
        let storage_class = str_field(node, "storageClass");
        if storage_class == Some("extern") && node.get("init").is_none() {
            self.extern_ids.insert(id, var_name);
            return;
        }
        let is_static = storage_class == Some("static");
        let key = match (scope, is_static) {
            (Some(f), _) => format!("{}:{}:{}", site.file, f, var_name),
            (None, true) => format!("{}:{}", site.file, var_name),
            (None, false) => var_name.clone(),
        };
        let t = qual_type(node);
        let is_const = t.ends_with(" const") || t.starts_with("const ") && !t.contains('*');
        let init = node.get("init").and_then(|_| {
            // The initializer's text runs from just after `=`; take the
            // declaration's text and cut at the first `=`.
            let s = self.project.get(&site.file)?.slice(site.start, site.end)?;
            s.split_once('=').map(|(_, v)| v.trim().to_string())
        });
        self.var_ids.insert(id, (key.clone(), var_name.clone()));
        self.facts.variables.push(Variable {
            key,
            name: var_name,
            site,
            type_: t,
            storage: if is_static { "static" } else { "extern" },
            scope: scope.map(str::to_string),
            is_const,
            init,
        });
    }

    fn type_decl(&mut self, node: &Value, site: Site) -> Option<TypeDecl> {
        let mut sem = BTreeMap::new();
        sem.insert(
            "name".to_string(),
            SemanticsValue::Str(name(node).to_string()),
        );
        let observed = match kind(node) {
            "RecordDecl" => {
                if node.get("completeDefinition").and_then(Value::as_bool) != Some(true) {
                    return None;
                }
                let fields = children(node)
                    .iter()
                    .filter(|c| kind(c) == "FieldDecl")
                    .map(|c| SemanticsValue::Str(format!("{}: {}", name(c), qual_type(c))))
                    .collect();
                sem.insert("fields".into(), SemanticsValue::List(fields));
                if str_field(node, "tagUsed") == Some("union") {
                    "c_union"
                } else {
                    "c_struct"
                }
            }
            "EnumDecl" => {
                let mut next: Option<i64> = Some(0);
                let mut items = Vec::new();
                for c in children(node)
                    .iter()
                    .filter(|c| kind(c) == "EnumConstantDecl")
                {
                    let explicit = children(c)
                        .iter()
                        .find_map(|e| e.get("value").and_then(Value::as_str))
                        .and_then(|v| v.parse::<i64>().ok());
                    let has_init = !children(c).is_empty();
                    let value = if has_init { explicit } else { next };
                    next = value.and_then(|v| v.checked_add(1));
                    let mut m = BTreeMap::new();
                    m.insert("name".to_string(), SemanticsValue::Str(name(c).to_string()));
                    m.insert(
                        "value".to_string(),
                        value.map_or(SemanticsValue::Str("unknown".into()), SemanticsValue::Int),
                    );
                    items.push(SemanticsValue::Map(m));
                }
                sem.insert("enumerators".into(), SemanticsValue::List(items));
                "c_enum"
            }
            _ => {
                sem.insert("type".into(), SemanticsValue::Str(qual_type(node)));
                "c_typedef"
            }
        };
        Some(TypeDecl {
            observed,
            site,
            semantics: sem,
        })
    }

    fn function(&mut self, node: &Value, site: Site) -> Result<(), String> {
        let fn_name = name(node).to_string();
        let is_static = str_field(node, "storageClass") == Some("static");
        let key = if is_static {
            format!("{}:{}", site.file, fn_name)
        } else {
            fn_name.clone()
        };
        if is_static {
            self.tu_statics.insert(fn_name.clone(), key.clone());
        }
        let params = children(node)
            .iter()
            .filter(|c| kind(c) == "ParmVarDecl")
            .map(|c| format!("{}: {}", name(c), qual_type(c)))
            .collect();
        let globals: BTreeMap<String, String> = self
            .var_ids
            .iter()
            .map(|(id, (key, _))| (id.clone(), key.clone()))
            .chain(
                self.extern_ids
                    .iter()
                    .map(|(id, n)| (id.clone(), n.clone())),
            )
            .collect();
        let logic = crate::body::analyse(node, &globals);
        let constant_locals = crate::body::constant_locals(node);
        let draw_switch = crate::body::draw_switch(node);
        self.flow = crate::control_flow::calls(node, fn_name == "main" && !is_static);
        self.current = Some(Function {
            draw_switch,
            logic,
            constant_locals,
            key,
            name: fn_name,
            is_static,
            site,
            signature: qual_type(node),
            params,
            variadic: node
                .get("variadic")
                .and_then(Value::as_bool)
                .unwrap_or(false),
            calls: Vec::new(),
            var_refs: Vec::new(),
            function_refs: BTreeSet::new(),
            opaque: BTreeSet::new(),
            switches: Vec::new(),
            allocates: false,
            extern_globals: BTreeSet::new(),
        });
        for c in children(node) {
            self.expr(c, Mode::Read, false, 1)?;
        }
        if let Some(mut f) = self.current.take() {
            f.switches.sort_by_key(|s| s.line);
            if f.calls
                .iter()
                .any(|c| c.callee.as_deref() == Some(f.name.as_str()))
            {
                f.opaque.insert("direct_recursion");
            }
            self.facts.functions.push(f);
        }
        Ok(())
    }

    fn cur(&mut self) -> Option<&mut Function> {
        self.current.as_mut()
    }

    /// Visits a node inside a function body. `mode` is how the enclosing
    /// expression uses this node's value; `subscript_base` marks the base
    /// of an array subscript, where array decay is not an escape.
    fn expr(
        &mut self,
        node: &Value,
        mode: Mode,
        subscript_base: bool,
        depth: usize,
    ) -> Result<Option<Site>, String> {
        if depth > MAX_DEPTH {
            return Err(format!("AST deeper than {MAX_DEPTH}"));
        }
        let site = self.site(node)?;
        let kids = children(node);
        let k = kind(node);
        match k {
            "CallExpr" => {
                let callee = kids.first().and_then(direct_callee);
                let guard = self.guards.last().cloned();
                let case = self
                    .switches
                    .last()
                    .filter(|w| !w.current.is_empty())
                    .map(|w| CaseOf {
                        switch_line: w.line,
                        labels: w.current.clone(),
                    });
                let mut args = Vec::new();
                for (i, c) in kids.iter().enumerate() {
                    let m = if i == 0 { Mode::Callee } else { Mode::Read };
                    let s = self.expr(c, m, false, depth + 1)?;
                    if i > 0 {
                        args.push(Arg {
                            text: self.text(&s),
                            value: literal(c),
                        });
                    }
                }
                if let Some(func) = self.cur() {
                    if let Some(n) = &callee {
                        if matches!(
                            n.as_str(),
                            "malloc"
                                | "calloc"
                                | "realloc"
                                | "free"
                                | "aligned_alloc"
                                | "strdup"
                                | "strndup"
                        ) {
                            func.allocates = true;
                        }
                        if matches!(
                            n.as_str(),
                            "setjmp"
                                | "longjmp"
                                | "_setjmp"
                                | "_longjmp"
                                | "siglongjmp"
                                | "sigsetjmp"
                        ) {
                            func.opaque.insert("nonlocal_jump");
                        }
                    } else {
                        func.opaque.insert("indirect_call");
                    }
                    func.calls.push(Call {
                        callee,
                        callee_key: None,
                        callee_header: None,
                        site: site.clone(),
                        args,
                        case,
                        guard: guard.clone(),
                        reconstruction_limit: None,
                        frame_loop: false,
                    });
                }
                if let Some(call) = self.current.as_mut().and_then(|f| f.calls.last_mut()) {
                    if let Some(flow) = str_field(node, "id").and_then(|id| self.flow.get(id)) {
                        call.reconstruction_limit = flow.limit.clone();
                        call.frame_loop = flow.frame;
                    } else {
                        call.reconstruction_limit =
                            Some("call has no supported placement context".into());
                    }
                }
                return Ok(site);
            }
            "DeclRefExpr" => {
                let r = node.get("referencedDecl");
                let rk = r.and_then(|r| str_field(r, "kind")).unwrap_or("");
                let rid = r.and_then(|r| str_field(r, "id")).unwrap_or("").to_string();
                let rname = r
                    .and_then(|r| str_field(r, "name"))
                    .unwrap_or("")
                    .to_string();
                if rk == "FunctionDecl" && mode != Mode::Callee {
                    if let Some(func) = self.cur() {
                        func.function_refs.insert(rname);
                    }
                } else if rk == "VarDecl" {
                    if let Some((key, vname)) = self.var_ids.get(&rid).cloned() {
                        if let Some(func) = self.cur() {
                            func.var_refs.push(VarRef {
                                key,
                                name: vname,
                                mode,
                                site: site.clone(),
                            });
                        }
                    } else if let Some(g) = self.extern_ids.get(&rid).cloned() {
                        if let Some(func) = self.cur() {
                            func.extern_globals.insert(g.clone());
                            func.var_refs.push(VarRef {
                                key: g.clone(),
                                name: g,
                                mode,
                                site: site.clone(),
                            });
                        }
                    }
                }
            }
            "VarDecl" if str_field(node, "storageClass") == Some("static") => {
                if let (Some(s), Some(fname)) =
                    (site.clone(), self.current.as_ref().map(|c| c.name.clone()))
                {
                    self.variable(node, s, Some(&fname));
                }
            }
            "GCCAsmStmt" | "MSAsmStmt" => {
                if let Some(func) = self.cur() {
                    func.opaque.insert("inline_asm");
                }
            }
            "GotoStmt" => {
                if let Some(func) = self.cur() {
                    func.opaque.insert("goto");
                }
            }
            "IndirectGotoStmt" => {
                if let Some(func) = self.cur() {
                    func.opaque.insert("computed_goto");
                }
            }
            "IfStmt" => {
                // [condition, then, else?]; C has no init statement or
                // condition variable, but skip them if clang reports one.
                let cond = usize::from(node.get("hasInit").is_some())
                    + usize::from(node.get("hasVar").is_some());
                let mut guard = None;
                for (i, c) in kids.iter().enumerate() {
                    let pushed = i == cond + 1 && guard.is_some();
                    if pushed {
                        self.guards.extend(guard.take());
                    }
                    let s = self.expr(c, Mode::Read, false, depth + 1)?;
                    if pushed {
                        self.guards.pop();
                    }
                    if i == cond && guarding_call(c) {
                        guard = s;
                    }
                }
                return Ok(site);
            }
            "SwitchStmt" => {
                self.switches.push(Switch {
                    on: None,
                    cases: Vec::new(),
                    default: false,
                    line: site.as_ref().map_or(0, |s| s.line),
                    current: Vec::new(),
                    carry: Vec::new(),
                });
                // The condition is the last child before the body (an init
                // statement or condition variable may come first).
                let n = kids.len();
                for (i, c) in kids.iter().enumerate() {
                    let s = self.expr(c, Mode::Read, false, depth + 1)?;
                    if i + 2 == n {
                        let text = self.text(&s);
                        if let Some(top) = self.switches.last_mut() {
                            top.on = text;
                        }
                    }
                }
                if let Some(sw) = self.switches.pop() {
                    if let Some(func) = self.cur() {
                        func.switches.push(sw);
                    }
                }
                return Ok(site);
            }
            "CaseStmt" => {
                // Case labels: clang's folded value when it stored one, else
                // the literal, else the label's source text.
                let labels = if node.get("isGNURange").and_then(Value::as_bool) == Some(true) {
                    2
                } else {
                    1
                };
                let mut values = Vec::new();
                for (i, c) in kids.iter().enumerate() {
                    if i == labels {
                        if let Some(top) = self.switches.last_mut() {
                            top.enter(values.join("..."), Some(c));
                        }
                    }
                    let s = self.expr(c, Mode::Read, false, depth + 1)?;
                    if i < labels {
                        let v = match (c.get("value").and_then(Value::as_str), literal(c)) {
                            (Some(v), _) => v.to_string(),
                            (None, Some(SemanticsValue::Int(i))) => i.to_string(),
                            _ => self.text(&s).unwrap_or_else(|| "?".into()),
                        };
                        values.push(v);
                        if i + 1 == labels {
                            if let Some(top) = self.switches.last_mut() {
                                top.cases.push(values.join("..."));
                            }
                        }
                    }
                }
                return Ok(site);
            }
            "DefaultStmt" => {
                if let Some(top) = self.switches.last_mut() {
                    top.default = true;
                    top.enter("default".into(), kids.first());
                }
            }
            "BinaryOperator" | "CompoundAssignOperator" => {
                let op = str_field(node, "opcode").unwrap_or("");
                if qual_type(node).ends_with('*') && matches!(op, "+" | "-" | "+=" | "-=") {
                    if let Some(func) = self.cur() {
                        func.opaque.insert("pointer_arithmetic");
                    }
                }
                let lhs = match (k, op) {
                    ("BinaryOperator", "=") => Mode::Write,
                    ("CompoundAssignOperator", _) => Mode::ReadWrite,
                    _ => Mode::Read,
                };
                for (i, c) in kids.iter().enumerate() {
                    self.expr(c, if i == 0 { lhs } else { Mode::Read }, false, depth + 1)?;
                }
                return Ok(site);
            }
            "UnaryOperator" => {
                let op = str_field(node, "opcode").unwrap_or("");
                if qual_type(node).ends_with('*') && matches!(op, "++" | "--") {
                    if let Some(func) = self.cur() {
                        func.opaque.insert("pointer_arithmetic");
                    }
                }
                let m = match op {
                    "&" => Mode::Escape,
                    "++" | "--" => Mode::ReadWrite,
                    _ => Mode::Read,
                };
                for c in kids {
                    self.expr(c, m, false, depth + 1)?;
                }
                return Ok(site);
            }
            "ImplicitCastExpr" | "CStyleCastExpr" => {
                let m = match str_field(node, "castKind").unwrap_or("") {
                    "LValueToRValue" => Mode::Read,
                    "ArrayToPointerDecay" if subscript_base => mode,
                    "ArrayToPointerDecay" => Mode::Escape,
                    "FunctionToPointerDecay" => mode,
                    _ => Mode::Read,
                };
                for c in kids {
                    self.expr(c, m, false, depth + 1)?;
                }
                return Ok(site);
            }
            "ParenExpr" => {
                for c in kids {
                    self.expr(c, mode, subscript_base, depth + 1)?;
                }
                return Ok(site);
            }
            "MemberExpr" => {
                let arrow = node.get("isArrow").and_then(Value::as_bool) == Some(true);
                for c in kids {
                    self.expr(c, if arrow { Mode::Read } else { mode }, false, depth + 1)?;
                }
                return Ok(site);
            }
            "ArraySubscriptExpr" => {
                for (i, c) in kids.iter().enumerate() {
                    self.expr(c, if i == 0 { mode } else { Mode::Read }, i == 0, depth + 1)?;
                }
                return Ok(site);
            }
            _ => {}
        }
        for c in kids {
            self.expr(c, Mode::Read, false, depth + 1)?;
        }
        Ok(site)
    }
}

/// True when an `if` condition is a direct call, seen through implicit
/// casts only, so the condition's range is the call's range.
fn guarding_call(node: &Value) -> bool {
    match kind(node) {
        "ImplicitCastExpr" => children(node).first().is_some_and(guarding_call),
        "CallExpr" => children(node).first().and_then(direct_callee).is_some(),
        _ => false,
    }
}

/// The name of a directly called function, looking through casts and parentheses.
pub(crate) fn direct_callee(node: &Value) -> Option<String> {
    match kind(node) {
        "ImplicitCastExpr" | "ParenExpr" => children(node).first().and_then(direct_callee),
        "DeclRefExpr" => {
            let r = node.get("referencedDecl")?;
            (str_field(r, "kind") == Some("FunctionDecl"))
                .then(|| str_field(r, "name").unwrap_or("").to_string())
        }
        _ => None,
    }
}

/// The value of a literal argument, or of a compound literal whose members
/// are all literals.
pub fn literal(node: &Value) -> Option<SemanticsValue> {
    match kind(node) {
        "ImplicitCastExpr" | "ParenExpr" | "ConstantExpr" | "CStyleCastExpr" => {
            let kids = children(node);
            if kids.len() == 1 {
                literal(&kids[0])
            } else {
                None
            }
        }
        "IntegerLiteral" => str_field(node, "value")?
            .parse::<i64>()
            .ok()
            .map(SemanticsValue::Int),
        "CharacterLiteral" => node.get("value")?.as_i64().map(SemanticsValue::Int),
        "FloatingLiteral" => str_field(node, "value").map(|v| SemanticsValue::Str(v.to_string())),
        "StringLiteral" => str_field(node, "value").map(|v| SemanticsValue::Str(v.to_string())),
        "UnaryOperator" if str_field(node, "opcode") == Some("-") => {
            match literal(children(node).first()?)? {
                SemanticsValue::Int(i) => i.checked_neg().map(SemanticsValue::Int),
                SemanticsValue::Str(s) if !s.starts_with('"') => {
                    Some(SemanticsValue::Str(format!("-{s}")))
                }
                _ => None,
            }
        }
        "CompoundLiteralExpr" => literal(children(node).first()?),
        "InitListExpr" => children(node)
            .iter()
            .map(literal)
            .collect::<Option<Vec<_>>>()
            .map(SemanticsValue::List),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn project(files: &[(&str, &str)]) -> BTreeMap<String, SourceText> {
        files
            .iter()
            .map(|(p, t)| (p.to_string(), SourceText::new(t.to_string())))
            .collect()
    }

    #[test]
    fn normalises_paths() {
        assert_eq!(normalise("./a/../b/c.h").as_deref(), Some("b/c.h"));
        assert_eq!(normalise("../x.h"), None);
        assert_eq!(normalise("/usr/include/stdio.h"), None);
    }

    #[test]
    fn delta_locations_carry_across_nodes_and_macro_pairs() {
        // g is defined in a.c; the second decl omits file and line; the
        // third is a macro pair whose spelling sets the file to b.h and
        // whose expansion returns to a.c.
        let text = "int g;\nint h;\n#define M int k\nM;\n";
        let p = project(&[("a.c", text)]);
        let tu = json!({"kind": "TranslationUnitDecl", "inner": [
            {"kind": "VarDecl", "id": "0x1", "name": "g", "type": {"qualType": "int"},
             "loc": {"offset": 4, "file": "./a.c", "line": 1, "col": 5, "tokLen": 1},
             "range": {"begin": {"offset": 0, "col": 1, "tokLen": 3}, "end": {"offset": 4, "col": 5, "tokLen": 1}}},
            {"kind": "VarDecl", "id": "0x2", "name": "h", "type": {"qualType": "int"},
             "loc": {"offset": 11, "line": 2, "col": 5, "tokLen": 1},
             "range": {"begin": {"offset": 7, "col": 1, "tokLen": 3}, "end": {"offset": 11, "col": 5, "tokLen": 1}}},
            {"kind": "VarDecl", "id": "0x3", "name": "k", "type": {"qualType": "int"},
             "loc": {"spellingLoc": {"offset": 0, "file": "b.h", "line": 9, "col": 1, "tokLen": 1},
                     "expansionLoc": {"offset": 30, "file": "./a.c", "line": 4, "col": 1, "tokLen": 1}},
             "range": {"begin": {"spellingLoc": {"offset": 0, "file": "b.h", "line": 9, "col": 1, "tokLen": 1},
                                 "expansionLoc": {"offset": 30, "file": "./a.c", "line": 4, "col": 1, "tokLen": 1}},
                       "end": {"spellingLoc": {"offset": 1, "col": 2, "tokLen": 1},
                               "expansionLoc": {"offset": 30, "file": "./a.c", "line": 4, "col": 1, "tokLen": 1}}}}
        ]});
        let facts = walk(&tu, &p).unwrap();
        let lines: Vec<_> = facts
            .variables
            .iter()
            .map(|v| (v.name.as_str(), v.site.line))
            .collect();
        assert_eq!(lines, [("g", 1), ("h", 2), ("k", 4)]);
        assert_eq!(
            &text[facts.variables[1].site.start as usize..facts.variables[1].site.end as usize],
            "int h"
        );
    }

    #[test]
    fn a_wrong_line_is_refused() {
        let p = project(&[("a.c", "int g;\n")]);
        let tu = json!({"inner": [{"kind": "VarDecl", "id": "0x1", "name": "g",
            "loc": {"offset": 4, "file": "a.c", "line": 7, "tokLen": 1},
            "range": {"begin": {"offset": 0, "tokLen": 3}, "end": {"offset": 4, "tokLen": 1}}}]});
        assert!(walk(&tu, &p).unwrap_err().contains("location encoding"));
    }

    #[test]
    fn literals() {
        let neg = json!({"kind": "UnaryOperator", "opcode": "-", "inner": [{"kind": "IntegerLiteral", "value": "5"}]});
        assert_eq!(literal(&neg), Some(SemanticsValue::Int(-5)));
        let colour = json!({"kind": "CompoundLiteralExpr", "inner": [{"kind": "InitListExpr", "inner": [
            {"kind": "ImplicitCastExpr", "inner": [{"kind": "IntegerLiteral", "value": "0"}]},
            {"kind": "IntegerLiteral", "value": "121"}]}]});
        assert_eq!(
            literal(&colour),
            Some(SemanticsValue::List(vec![
                SemanticsValue::Int(0),
                SemanticsValue::Int(121)
            ]))
        );
        assert_eq!(literal(&json!({"kind": "DeclRefExpr"})), None);
    }
}
