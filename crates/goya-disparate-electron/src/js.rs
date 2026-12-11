//! JavaScript and TypeScript pass (Oxc). Static only: the code is parsed and
//! never run.
//!
//! Names are resolved by binding only: `const { ipcMain } = require('electron')`
//! makes `ipcMain.handle` read as `electron.ipcMain.handle`. There is no scope
//! analysis, so a shadowing local is read as the outer binding.

use crate::emit::{b, list, s, Emitter, Origin, Semantics, Status};
use goya_fair::{ElementKind, SemanticsValue};
use oxc_allocator::Allocator;
use oxc_ast::ast::*;
use oxc_ast_visit::{walk, Visit};
use oxc_parser::Parser;
use oxc_span::SourceType;
use oxc_syntax::scope::ScopeFlags;
use std::collections::{BTreeMap, BTreeSet};

/// A `window.<key>.<member>(…)` call outside any DOM handler. Whether it is a
/// bridge call depends on keys exposed in other files, so the caller decides.
pub struct BridgeCandidate {
    pub span: (u32, u32),
    pub key: String,
    pub member: String,
}

pub struct JsOutput {
    pub bridge_candidates: Vec<BridgeCandidate>,
    /// Keys this file passes to `contextBridge.exposeInMainWorld`.
    pub exposed_keys: BTreeSet<String>,
}

/// What a named function body does, recorded so that a JSX handler given only
/// the function's name can still be described. The same no-control-flow limit
/// applies: every assignment in the body is counted, whatever the branches.
#[derive(Default)]
pub struct FnSummary {
    pub prevents_default: bool,
    pub window_calls: BTreeSet<String>,
    pub mutates: BTreeSet<String>,
    pub reads: BTreeSet<String>,
}

/// One open JSX element. `None` marks a fragment, which produces no element of
/// its own: children attach to the nearest real ancestor.
struct OpenJsx {
    component: Option<usize>,
    text: String,
    expressions: Vec<String>,
}

fn source_type(path: &str) -> SourceType {
    if path.ends_with(".cjs") {
        SourceType::cjs()
    } else if path.ends_with(".mjs") {
        SourceType::mjs()
    } else if path.ends_with(".js") {
        SourceType::unambiguous()
    } else {
        SourceType::from_path(path).unwrap_or_else(|_| SourceType::unambiguous())
    }
}

pub fn extract(text: &str, em: &mut Emitter) -> JsOutput {
    let allocator = Allocator::default();
    let parsed = Parser::new(&allocator, text, source_type(em.file())).parse();
    if parsed.diagnostics.has_errors() || parsed.panicked {
        let message = parsed
            .diagnostics
            .errors()
            .next()
            .map(|d| d.message.to_string())
            .unwrap_or_else(|| "parser stopped".into());
        let mut sem = Semantics::new();
        sem.insert("panicked".into(), b(parsed.panicked));
        em.unknown(
            "javascript_parse_error",
            Origin::Line {
                line: 1,
                fallback: true,
            },
            "PARSE_FAILED",
            message,
            sem,
        );
    }
    let mut walker = Walker {
        text,
        em,
        bindings: BTreeMap::new(),
        dom: BTreeMap::new(),
        windows: BTreeSet::new(),
        lets: BTreeMap::new(),
        depth: 0,
        handler_depth: 0,
        hook_state: BTreeMap::new(),
        hook_setters: BTreeMap::new(),
        fns: BTreeMap::new(),
        const_members: BTreeMap::new(),
        handled_hooks: BTreeSet::new(),
        jsx_stack: Vec::new(),
        out: JsOutput {
            bridge_candidates: Vec::new(),
            exposed_keys: BTreeSet::new(),
        },
    };
    walker.collect_module_lets(&parsed.program);
    walker.visit_program(&parsed.program);
    walker.emit_state_stores();
    walker.out
}

struct LetInfo {
    span: (u32, u32),
    kind: &'static str,
    init: Option<String>,
    assignment_lines: BTreeSet<u64>,
}

struct Walker<'t, 'e> {
    text: &'t str,
    em: &'e mut Emitter,
    /// Local name → canonical name (`electron.ipcMain`, `fs`, `path`).
    bindings: BTreeMap<String, String>,
    /// Local name → DOM element ID, from `getElementById` or `querySelector('#…')`.
    dom: BTreeMap<String, String>,
    /// Locals bound to `new BrowserWindow(…)`.
    windows: BTreeSet<String>,
    /// Module-scope `let` and `var` bindings.
    lets: BTreeMap<String, LetInfo>,
    depth: usize,
    handler_depth: usize,
    /// React state local → state name (`count` for `const [count, …] = useState`).
    hook_state: BTreeMap<String, String>,
    /// React setter local → state name (`setCount` for `count`).
    hook_setters: BTreeMap<String, String>,
    /// Named function bodies, for JSX handlers written as a bare identifier.
    fns: BTreeMap<String, FnSummary>,
    /// Module-scope `const` object literals and their members' IPC calls, by
    /// local name, for bridges exposed through a named object.
    const_members: BTreeMap<String, BTreeMap<String, BTreeSet<String>>>,
    /// Spans of hook calls already handled through their declarator.
    handled_hooks: BTreeSet<(u32, u32)>,
    /// Open JSX elements, innermost last. `None` marks a fragment.
    jsx_stack: Vec<OpenJsx>,
    out: JsOutput,
}

/// Node built-ins are named without the `node:` prefix.
fn canonical_module(name: &str) -> String {
    name.strip_prefix("node:").unwrap_or(name).to_string()
}

fn string_arg<'a>(args: &'a [Argument<'a>], index: usize) -> Option<&'a str> {
    match args.get(index) {
        Some(Argument::StringLiteral(lit)) => Some(lit.value.as_str()),
        Some(Argument::TemplateLiteral(t)) if t.expressions.is_empty() && t.quasis.len() == 1 => {
            t.quasis[0].value.cooked.as_ref().map(|c| c.as_str())
        }
        _ => None,
    }
}

/// `require('<literal>')`, possibly followed by `.member`.
/// `require('<literal>')`, possibly followed by `.member`. A TypeScript or
/// Babel interop wrapper around the call (`__importDefault(require("x"))`)
/// is unwrapped, up to three layers.
fn require_target(expr: &Expression<'_>) -> Option<(String, Option<String>)> {
    require_target_at(expr, 0)
}

fn require_target_at(expr: &Expression<'_>, depth: usize) -> Option<(String, Option<String>)> {
    match expr.without_parentheses() {
        Expression::CallExpression(call) if is_require(&call.callee) => {
            string_arg(&call.arguments, 0).map(|m| (canonical_module(m), None))
        }
        Expression::StaticMemberExpression(m) => require_target_at(&m.object, depth)
            .filter(|(_, member)| member.is_none())
            .map(|(module, _)| (module, Some(m.property.name.as_str().to_string()))),
        Expression::CallExpression(call) if depth < 3 && call.arguments.len() == 1 => {
            require_target_at(call.arguments[0].as_expression()?, depth + 1)
        }
        _ => None,
    }
}

fn is_require(callee: &Expression<'_>) -> bool {
    matches!(callee.without_parentheses(), Expression::Identifier(id) if id.name.as_str() == "require")
}

/// The tag of a JSX element, as written (`main`, `App`, `React.Fragment`).
fn jsx_tag_name(name: &JSXElementName<'_>) -> String {
    match name {
        JSXElementName::Identifier(id) => id.name.as_str().to_string(),
        JSXElementName::IdentifierReference(id) => id.name.as_str().to_string(),
        JSXElementName::NamespacedName(n) => {
            format!("{}:{}", n.namespace.name.as_str(), n.name.name.as_str())
        }
        JSXElementName::MemberExpression(m) => format!(
            "{}.{}",
            jsx_object_name(&m.object),
            m.property.name.as_str()
        ),
        JSXElementName::ThisExpression(_) => "this".to_string(),
    }
}

fn jsx_object_name(obj: &JSXMemberExpressionObject<'_>) -> String {
    match obj {
        JSXMemberExpressionObject::IdentifierReference(id) => id.name.as_str().to_string(),
        JSXMemberExpressionObject::MemberExpression(m) => format!(
            "{}.{}",
            jsx_object_name(&m.object),
            m.property.name.as_str()
        ),
        JSXMemberExpressionObject::ThisExpression(_) => "this".to_string(),
    }
}

fn jsx_attr_name(name: &JSXAttributeName<'_>) -> String {
    match name {
        JSXAttributeName::Identifier(id) => id.name.as_str().to_string(),
        JSXAttributeName::NamespacedName(n) => {
            format!("{}:{}", n.namespace.name.as_str(), n.name.name.as_str())
        }
    }
}

/// A lowercase `on…` attribute is a React synthetic event handler. JSX names
/// are camelCase (`onClick`), unlike DOM property assignments (`onclick`).
fn is_jsx_handler(name: &str) -> bool {
    name.len() > 2 && name.starts_with("on") && name[2..].chars().all(|c| c.is_ascii_alphabetic())
}

fn chain_with(
    bindings: &BTreeMap<String, String>,
    windows: &BTreeSet<String>,
    expr: &Expression<'_>,
) -> Option<String> {
    match expr.without_parentheses() {
        Expression::Identifier(id) => {
            let name = id.name.as_str();
            Some(if let Some(bound) = bindings.get(name) {
                bound.clone()
            } else if windows.contains(name) {
                "BrowserWindow(instance)".to_string()
            } else {
                name.to_string()
            })
        }
        Expression::StaticMemberExpression(m) => Some(format!(
            "{}.{}",
            chain_with(bindings, windows, &m.object)?,
            m.property.name.as_str()
        )),
        _ => None,
    }
}

/// Normalises a `/`-separated relative path. `None` if it escapes the root.
pub fn normalise(path: &str) -> Option<String> {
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

pub fn parent_dir(file: &str) -> &str {
    file.rsplit_once('/').map(|(dir, _)| dir).unwrap_or("")
}

const OS_API_MODULES: &[&str] = &[
    "autoUpdater",
    "clipboard",
    "crashReporter",
    "desktopCapturer",
    "dialog",
    "globalShortcut",
    "Menu",
    "MenuItem",
    "nativeImage",
    "nativeTheme",
    "net",
    "Notification",
    "powerMonitor",
    "powerSaveBlocker",
    "protocol",
    "safeStorage",
    "screen",
    "session",
    "shell",
    "systemPreferences",
    "Tray",
];

impl<'t, 'e> Walker<'t, 'e> {
    fn chain(&self, expr: &Expression<'_>) -> Option<String> {
        chain_with(&self.bindings, &self.windows, expr)
    }

    fn slice(&self, span: oxc_span::Span) -> &'t str {
        &self.text[span.start as usize..span.end as usize]
    }

    fn origin(span: oxc_span::Span) -> Origin {
        Origin::Span(span.start, span.end)
    }

    fn collect_module_lets(&mut self, program: &Program<'_>) {
        for stmt in &program.body {
            if let Statement::VariableDeclaration(decl) = stmt {
                let kind = match decl.kind {
                    VariableDeclarationKind::Let => "let",
                    VariableDeclarationKind::Var => "var",
                    _ => continue,
                };
                for d in &decl.declarations {
                    if let BindingPattern::BindingIdentifier(id) = &d.id {
                        let init = d.init.as_ref().map(|e| {
                            let span = oxc_span::GetSpan::span(e);
                            self.slice(span).to_string()
                        });
                        self.lets.insert(
                            id.name.as_str().to_string(),
                            LetInfo {
                                span: (d.span.start, d.span.end),
                                kind,
                                init,
                                assignment_lines: BTreeSet::new(),
                            },
                        );
                    }
                }
            }
        }
    }

    /// Module-scope mutable bindings assigned inside a function are state.
    fn emit_state_stores(&mut self) {
        let mut found: Vec<_> = self
            .lets
            .iter()
            .filter(|(_, info)| !info.assignment_lines.is_empty())
            .collect();
        found.sort_by_key(|(_, info)| info.span.0);
        let mut pending = Vec::new();
        for (name, info) in found {
            let mut sem = Semantics::new();
            sem.insert("name".into(), s(name.clone()));
            sem.insert("declaration".into(), s(info.kind));
            if let Some(init) = &info.init {
                sem.insert("initial".into(), s(init.clone()));
            }
            sem.insert(
                "assigned_at_lines".into(),
                list(
                    info.assignment_lines
                        .iter()
                        .map(|l| SemanticsValue::Int(*l as i64)),
                ),
            );
            sem.insert(
                "basis".into(),
                s("module-scope binding assigned inside a function"),
            );
            pending.push((info.span, sem));
        }
        for (span, sem) in pending {
            self.em.emit(
                ElementKind::StateStore,
                Origin::Span(span.0, span.1),
                Status::Extracted,
                sem,
            );
        }
    }

    fn note_assignment(&mut self, name: &str, offset: u32) {
        if self.depth > 0 {
            let line = self.em.line_of(offset as usize);
            if let Some(info) = self.lets.get_mut(name) {
                info.assignment_lines.insert(line);
            }
        }
    }

    fn literal(&self, expr: &Expression<'_>) -> SemanticsValue {
        match expr.without_parentheses() {
            Expression::StringLiteral(l) => s(l.value.as_str()),
            Expression::BooleanLiteral(l) => b(l.value),
            Expression::NumericLiteral(n) if n.value.fract() == 0.0 && n.value.abs() < 9.0e15 => {
                SemanticsValue::Int(n.value as i64)
            }
            Expression::ObjectExpression(obj) => {
                let mut map = BTreeMap::new();
                for prop in &obj.properties {
                    match prop {
                        ObjectPropertyKind::ObjectProperty(p) => match p.key.static_name() {
                            Some(key) => {
                                map.insert(key.to_string(), self.literal(&p.value));
                            }
                            None => {
                                map.insert(
                                    format!("[computed@{}]", p.span.start),
                                    self.expression_text(p.span),
                                );
                            }
                        },
                        ObjectPropertyKind::SpreadProperty(sp) => {
                            map.insert(
                                format!("[spread@{}]", sp.span.start),
                                self.expression_text(sp.span),
                            );
                        }
                    }
                }
                SemanticsValue::Map(map)
            }
            other => self.expression_text(oxc_span::GetSpan::span(other)),
        }
    }

    fn expression_text(&self, span: oxc_span::Span) -> SemanticsValue {
        let mut map = BTreeMap::new();
        map.insert("expression".into(), s(self.slice(span)));
        SemanticsValue::Map(map)
    }

    /// Resolves `path.join(__dirname, 'a', …)` (or `path.resolve`) in this
    /// file to the raw joined path, without normalising it: the caller
    /// decides whether the result stays under the extraction root. A
    /// bundler's CommonJS interop renames the module and adds a `.default`
    /// link (`node_path_1.default.join`), so the module prefix is matched
    /// after undoing that link.
    fn dirname_path(&self, expr: &Expression<'_>) -> Option<String> {
        let Expression::CallExpression(call) = expr.without_parentheses() else {
            return None;
        };
        let callee = self.chain(&call.callee)?;
        let (module, method) = callee.rsplit_once('.')?;
        if method != "join" && method != "resolve" {
            return None;
        }
        let module = module.strip_suffix(".default").unwrap_or(module);
        if module != "path" && module != "node:path" {
            return None;
        }
        let mut args = call.arguments.iter();
        match args.next()? {
            Argument::Identifier(id) if id.name.as_str() == "__dirname" => {}
            _ => return None,
        }
        let mut joined = parent_dir(self.em.file()).to_string();
        for arg in args {
            let Argument::StringLiteral(lit) = arg else {
                return None;
            };
            joined.push('/');
            joined.push_str(lit.value.as_str());
        }
        Some(joined)
    }

    fn scan(&self, expr: &Expression<'_>) -> Scan<'_> {
        let mut scan = self.make_scan();
        scan.visit_expression(expr);
        scan
    }

    fn scan_arrow(&self, arrow: &ArrowFunctionExpression<'_>) -> FnSummary {
        let mut scan = self.make_scan();
        match &arrow.body {
            ArrowFunctionBody::FunctionBody(body) => scan.visit_function_body(body),
            expr => {
                if let Some(e) = expr.as_expression() {
                    scan.visit_expression(e);
                }
            }
        }
        FnSummary {
            prevents_default: scan.prevents_default,
            window_calls: scan.window_calls,
            mutates: scan.mutates,
            reads: scan.reads,
        }
    }

    fn scan_function(&self, function: &Function<'_>) -> FnSummary {
        let mut scan = self.make_scan();
        scan.visit_function(function, ScopeFlags::empty());
        FnSummary {
            prevents_default: scan.prevents_default,
            window_calls: scan.window_calls,
            mutates: scan.mutates,
            reads: scan.reads,
        }
    }

    fn make_scan(&self) -> Scan<'_> {
        Scan {
            bindings: &self.bindings,
            windows: &self.windows,
            lets: &self.lets,
            hook_state: &self.hook_state,
            hook_setters: &self.hook_setters,
            prevents_default: false,
            window_calls: BTreeSet::new(),
            mutates: BTreeSet::new(),
            reads: BTreeSet::new(),
            ipc: BTreeSet::new(),
        }
    }

    fn summary(&self, expr: &Expression<'_>) -> FnSummary {
        let scan = self.scan(expr);
        FnSummary {
            prevents_default: scan.prevents_default,
            window_calls: scan.window_calls,
            mutates: scan.mutates,
            reads: scan.reads,
        }
    }

    /// The hook name of a call whose callee resolves to `react.<use…>`.
    fn react_hook<'a>(&self, callee: &'a Expression<'a>) -> Option<String> {
        let chain = self.chain(callee)?;
        let rest = chain.strip_prefix("react.")?;
        (rest.len() > 3
            && rest.starts_with("use")
            && rest.chars().all(|c| c.is_ascii_alphanumeric()))
        .then(|| rest.to_string())
    }

    fn ipc(&mut self, call: &CallExpression<'_>, side: &str, method: &str) {
        let mut sem = Semantics::new();
        sem.insert("side".into(), s(side));
        sem.insert("method".into(), s(method));
        let status = match string_arg(&call.arguments, 0) {
            Some(channel) => {
                sem.insert("channel".into(), s(channel));
                Status::Extracted
            }
            None => Status::Undetermined {
                reason: "IPC_CHANNEL_COMPUTED",
                detail: "the channel name is not a string literal".into(),
            },
        };
        if let Some(handler) = call.arguments.get(1).and_then(|a| a.as_expression()) {
            let scan = self.scan(handler);
            if !scan.mutates.is_empty() {
                sem.insert(
                    "mutates".into(),
                    list(scan.mutates.iter().map(|m| s(m.clone()))),
                );
            }
            if !scan.reads.is_empty() {
                sem.insert(
                    "reads".into(),
                    list(scan.reads.iter().map(|m| s(m.clone()))),
                );
            }
        }
        self.em.emit(
            ElementKind::IpcChannel,
            Self::origin(call.span),
            status,
            sem,
        );
    }

    fn event_handler(
        &mut self,
        span: oxc_span::Span,
        event: &str,
        target: SemanticsValue,
        via: &str,
        handler: Option<&Expression<'_>>,
    ) {
        let mut sem = Semantics::new();
        sem.insert("event".into(), s(event));
        sem.insert("target".into(), target);
        sem.insert("via".into(), s(via));
        // A handler written as a bare identifier resolves to the recorded body
        // of that local, when one was kept.
        let named = handler.and_then(|h| match h.without_parentheses() {
            Expression::Identifier(id) => self.fns.get(id.name.as_str()).map(|summary| {
                (
                    summary.prevents_default,
                    summary.window_calls.clone(),
                    summary.mutates.clone(),
                    summary.reads.clone(),
                )
            }),
            _ => None,
        });
        if let Some((prevents, window_calls, mutates, reads)) = named {
            sem.insert("prevents_default".into(), b(prevents));
            if !window_calls.is_empty() {
                sem.insert(
                    "window_calls".into(),
                    list(window_calls.iter().map(|c| s(c.clone()))),
                );
            }
            if !mutates.is_empty() {
                sem.insert("mutates".into(), list(mutates.iter().map(|m| s(m.clone()))));
            }
            if !reads.is_empty() {
                sem.insert("reads".into(), list(reads.iter().map(|r| s(r.clone()))));
            }
        } else if let Some(handler) = handler {
            let scan = self.scan(handler);
            sem.insert("prevents_default".into(), b(scan.prevents_default));
            if !scan.window_calls.is_empty() {
                sem.insert(
                    "window_calls".into(),
                    list(scan.window_calls.iter().map(|c| s(c.clone()))),
                );
            }
            if !scan.mutates.is_empty() {
                sem.insert(
                    "mutates".into(),
                    list(scan.mutates.iter().map(|m| s(m.clone()))),
                );
            }
            if !scan.reads.is_empty() {
                sem.insert(
                    "reads".into(),
                    list(scan.reads.iter().map(|r| s(r.clone()))),
                );
            }
        }
        self.em.emit(
            ElementKind::EventHandler,
            Self::origin(span),
            Status::Extracted,
            sem,
        );
    }

    fn dom_target(&self, expr: &Expression<'_>) -> SemanticsValue {
        if let Expression::Identifier(id) = expr.without_parentheses() {
            if let Some(dom_id) = self.dom.get(id.name.as_str()) {
                let mut map = BTreeMap::new();
                map.insert("dom_id".into(), s(dom_id.clone()));
                return SemanticsValue::Map(map);
            }
        }
        match self.chain(expr) {
            Some(chain) => {
                let mut map = BTreeMap::new();
                map.insert("chain".into(), s(chain));
                SemanticsValue::Map(map)
            }
            None => self.expression_text(oxc_span::GetSpan::span(expr)),
        }
    }

    fn module_import(&mut self, span: oxc_span::Span, module: &str, form: &str) {
        let mut sem = Semantics::new();
        sem.insert("module".into(), s(module));
        sem.insert("form".into(), s(form));
        if module.ends_with(".node") {
            self.em.emit(
                ElementKind::NativeModule,
                Self::origin(span),
                Status::Extracted,
                sem,
            );
        } else {
            self.em.emit(
                ElementKind::ModuleImport,
                Self::origin(span),
                Status::Extracted,
                sem,
            );
        }
    }

    fn api_element(&mut self, kind: ElementKind, call: &CallExpression<'_>, api: &str) {
        let mut sem = Semantics::new();
        sem.insert("api".into(), s(api));
        if let Some(arg) = string_arg(&call.arguments, 0) {
            sem.insert("first_argument".into(), s(arg));
        }
        self.em
            .emit(kind, Self::origin(call.span), Status::Extracted, sem);
    }

    fn classify_call(&mut self, call: &CallExpression<'_>) {
        if is_require(&call.callee) {
            match string_arg(&call.arguments, 0) {
                Some(module) => self.module_import(call.span, &canonical_module(module), "require"),
                None => self.dynamic(call.span, "require"),
            }
            return;
        }
        // React hooks. A hook reached through a declarator was already
        // handled there, where `useState` learns its state name.
        if let Some(hook) = self.react_hook(&call.callee) {
            if self
                .handled_hooks
                .contains(&(call.span.start, call.span.end))
            {
                return;
            }
            return self.react_hook_call(call, &hook, None);
        }
        let Some(callee) = self.chain(&call.callee) else {
            return;
        };
        let (head, method) = callee.rsplit_once('.').unwrap_or(("", callee.as_str()));
        match head {
            "electron.ipcMain" => return self.ipc(call, "main", method),
            "electron.ipcRenderer" => return self.ipc(call, "renderer", method),
            "BrowserWindow(instance).webContents" if method == "send" => {
                return self.ipc(call, "main", "webContents.send")
            }
            _ => {}
        }
        if callee == "electron.contextBridge.exposeInMainWorld" {
            return self.preload_bridge(call);
        }
        if head == "electron.app"
            || head == "electron.BrowserWindow"
            || head.starts_with("BrowserWindow(instance)")
        {
            let api = callee.replacen("electron.", "", 1);
            let mut sem = Semantics::new();
            sem.insert("api".into(), s(api));
            if let Some(event) = string_arg(&call.arguments, 0) {
                sem.insert("first_argument".into(), s(event));
            }
            if matches!(method, "loadFile" | "loadURL") {
                if let Some(arg) = call.arguments.first().and_then(|a| a.as_expression()) {
                    let joined = self.dirname_path(arg);
                    let literal = string_arg(&call.arguments, 0);
                    // loadFile resolves a relative path against the app root.
                    let resolved = match (method, joined.as_deref(), literal.as_deref()) {
                        ("loadFile", Some(raw), _) => normalise(raw),
                        ("loadFile", None, Some(lit)) => normalise(lit),
                        _ => None,
                    };
                    match (method, joined.as_deref(), resolved) {
                        (_, _, Some(p)) => {
                            sem.insert("resolved_path".into(), s(p));
                        }
                        // A loadFile target that climbs above the extraction
                        // root is still resolved — the expression is
                        // deterministic — but the page it names is not part
                        // of this material, so the join target is recorded
                        // as such.
                        ("loadFile", Some(raw), None) => {
                            sem.insert(
                                "resolved_path".into(),
                                s(raw.strip_prefix('/').unwrap_or(raw).to_string()),
                            );
                            sem.insert("outside_root".into(), b(true));
                        }
                        _ => {
                            sem.insert("target".into(), self.literal(arg));
                        }
                    }
                }
            }
            self.em.emit(
                ElementKind::WindowLifecycle,
                Self::origin(call.span),
                Status::Extracted,
                sem,
            );
            return;
        }
        if let Some(rest) = head
            .strip_prefix("electron.")
            .or((head == "electron").then_some(""))
        {
            let module = rest.split('.').next().unwrap_or("");
            let module = if module.is_empty() { method } else { module };
            if OS_API_MODULES.contains(&module) {
                return self.api_element(
                    ElementKind::OsApiCall,
                    call,
                    &callee["electron.".len()..],
                );
            }
            let mut sem = Semantics::new();
            sem.insert("api".into(), s(callee.clone()));
            self.em.unknown(
                &format!("electron_api:{callee}"),
                Self::origin(call.span),
                "ELECTRON_API_UNCLASSIFIED",
                "an Electron API this extractor version does not classify",
                sem,
            );
            return;
        }
        let root = callee.split('.').next().unwrap_or("");
        match root {
            "fs" | "fs/promises" => {
                return self.api_element(ElementKind::FilesystemOperation, call, &callee)
            }
            "child_process" => return self.api_element(ElementKind::ChildProcess, call, &callee),
            _ => {}
        }
        if matches!(
            head,
            "localStorage" | "sessionStorage" | "window.localStorage" | "window.sessionStorage"
        ) || callee == "indexedDB.open"
            || callee == "window.indexedDB.open"
        {
            return self.api_element(ElementKind::StateStore, call, &callee);
        }
        if method == "addEventListener" {
            if let (Some(event), Expression::StaticMemberExpression(m)) = (
                string_arg(&call.arguments, 0),
                call.callee.without_parentheses(),
            ) {
                let target = self.dom_target(&m.object);
                let handler = call.arguments.get(1).and_then(|a| a.as_expression());
                self.event_handler(call.span, event, target, "addEventListener", handler);
            }
            return;
        }
        if self.handler_depth == 0 {
            let parts: Vec<&str> = callee.split('.').collect();
            // `window.<key>.<member>` and nested paths
            // `window.<key>.<member>.<sub>` join the same bridge members.
            if parts.len() >= 3 && parts[0] == "window" {
                self.out.bridge_candidates.push(BridgeCandidate {
                    span: (call.span.start, call.span.end),
                    key: parts[1].to_string(),
                    member: parts[2..].join("."),
                });
            }
        }
    }

    /// A `useState` declarator: `const [count, setCount] = useState('0')`.
    /// The destructured local is the state name; the setter is recorded so
    /// handler scans can read `setCount(…)` as a mutation of `count`.
    fn react_state(&mut self, call: &CallExpression<'_>, state: &str, setter: Option<&str>) {
        self.hook_state.insert(state.to_string(), state.to_string());
        if let Some(setter) = setter {
            self.hook_setters
                .insert(setter.to_string(), state.to_string());
        }
        let mut sem = Semantics::new();
        sem.insert("name".into(), s(state));
        sem.insert("hook".into(), s("useState"));
        if let Some(arg) = call.arguments.first().and_then(|a| a.as_expression()) {
            sem.insert("initial".into(), self.literal(arg));
        }
        self.em.emit(
            ElementKind::StateStore,
            Self::origin(call.span),
            Status::Extracted,
            sem,
        );
    }

    /// Any other `react.use…` call: an effect, a memoised callback, a ref.
    fn react_hook_call(&mut self, call: &CallExpression<'_>, hook: &str, binding: Option<&str>) {
        let mut sem = Semantics::new();
        sem.insert("hook".into(), s(hook));
        if let Some(name) = binding {
            sem.insert("name".into(), s(name));
        }
        let callback = call.arguments.first().and_then(|a| a.as_expression());
        if let Some(cb) = callback {
            let scan = self.scan(cb);
            if scan.prevents_default {
                sem.insert("prevents_default".into(), b(true));
            }
            if !scan.window_calls.is_empty() {
                sem.insert(
                    "window_calls".into(),
                    list(scan.window_calls.iter().map(|c| s(c.clone()))),
                );
            }
            if !scan.mutates.is_empty() {
                sem.insert(
                    "mutates".into(),
                    list(scan.mutates.iter().map(|m| s(m.clone()))),
                );
            }
            if !scan.reads.is_empty() {
                sem.insert(
                    "reads".into(),
                    list(scan.reads.iter().map(|r| s(r.clone()))),
                );
            }
        }
        if let Some(dep) = call.arguments.get(1).and_then(|a| a.as_expression()) {
            sem.insert("dependencies".into(), self.literal(dep));
        }
        self.em.emit(
            ElementKind::Hook,
            Self::origin(call.span),
            Status::Extracted,
            sem,
        );
        if matches!(hook, "useCallback" | "useMemo") {
            if let (Some(name), Some(cb)) = (binding, callback) {
                let summary = self.summary(cb);
                self.fns.insert(name.to_string(), summary);
            }
        }
    }

    /// Emits the `component` for one JSX element and its `on*` handlers, then
    /// descends into children. Fragments are transparent.
    fn jsx_element<'a>(&mut self, it: &JSXElement<'a>) {
        let opening = &it.opening_element;
        let tag = jsx_tag_name(&opening.name);
        let mut attrs = BTreeMap::new();
        let mut handlers: Vec<(oxc_span::Span, String, Option<&Expression<'a>>)> = Vec::new();
        let mut attr_elements: Vec<&JSXElement<'a>> = Vec::new();
        let mut dom_id: Option<String> = None;
        for item in &opening.attributes {
            match item {
                JSXAttributeItem::Attribute(a) => {
                    let name = jsx_attr_name(&a.name);
                    match &a.value {
                        Some(JSXAttributeValue::StringLiteral(l)) => {
                            if name == "id" {
                                dom_id = Some(l.value.as_str().to_string());
                            }
                            attrs.insert(name, s(l.value.as_str()));
                        }
                        Some(JSXAttributeValue::ExpressionContainer(c)) => {
                            let expr = c.expression.as_expression();
                            match expr {
                                None => {
                                    attrs.insert(name, s(""));
                                }
                                Some(expr) => {
                                    let text =
                                        self.slice(oxc_span::GetSpan::span(expr)).to_string();
                                    if is_jsx_handler(&name) {
                                        attrs.insert(name.clone(), s(text.clone()));
                                        // React names the synthetic event after
                                        // the attribute: `onClick` is `click`.
                                        handlers.push((
                                            c.span,
                                            name[2..].to_ascii_lowercase(),
                                            Some(expr),
                                        ));
                                    } else {
                                        if name == "id" {
                                            dom_id = Some(text.clone());
                                        }
                                        attrs.insert(name, s(text));
                                        self.visit_expression(expr);
                                    }
                                }
                            }
                        }
                        Some(JSXAttributeValue::Element(e)) => {
                            attr_elements.push(e.as_ref());
                            attrs.insert(name, s(self.slice(e.span)));
                        }
                        Some(JSXAttributeValue::Fragment(f)) => {
                            attrs.insert(name, s(self.slice(f.span)));
                        }
                        None => {
                            attrs.insert(name, s(""));
                        }
                    }
                }
                JSXAttributeItem::SpreadAttribute(sp) => {
                    attrs.insert(
                        format!("[spread@{}]", sp.span.start),
                        self.expression_text(sp.span),
                    );
                }
            }
        }
        let mut sem = Semantics::new();
        sem.insert("tag".into(), s(tag.clone()));
        if let Some(parent) = self.jsx_stack.iter().rev().find_map(|o| o.component) {
            let parent_id = self.em.elements[parent].id.clone();
            sem.insert("parent".into(), s(parent_id));
        }
        sem.insert("attributes".into(), SemanticsValue::Map(attrs));
        let index = self.em.emit(
            ElementKind::Component,
            Self::origin(opening.span),
            Status::Extracted,
            sem,
        );
        let mut deferred: Vec<&Expression<'a>> = Vec::new();
        for (span, event, expr) in handlers {
            let mut target = BTreeMap::new();
            match &dom_id {
                Some(dom) => {
                    target.insert("dom_id".into(), s(dom.clone()));
                }
                None => {
                    target.insert("tag".into(), s(tag.clone()));
                }
            }
            self.event_handler(span, &event, SemanticsValue::Map(target), "jsx_prop", expr);
            if let Some(expr) = expr {
                deferred.push(expr);
            }
        }
        for expr in deferred {
            self.visit_expression(expr);
        }
        self.jsx_stack.push(OpenJsx {
            component: Some(index),
            text: String::new(),
            expressions: Vec::new(),
        });
        for child in &it.children {
            self.jsx_child(child);
        }
        self.jsx_close();
        for e in attr_elements {
            self.jsx_element(e);
        }
    }

    /// Records one JSX child on the innermost open element and descends.
    fn jsx_child<'a>(&mut self, child: &JSXChild<'a>) {
        match child {
            JSXChild::Text(t) => {
                if let Some(top) = self.jsx_stack.last_mut() {
                    top.text.push_str(t.value.as_str());
                }
            }
            JSXChild::Element(e) => self.jsx_element(e),
            JSXChild::Fragment(f) => {
                self.jsx_stack.push(OpenJsx {
                    component: None,
                    text: String::new(),
                    expressions: Vec::new(),
                });
                for child in &f.children {
                    self.jsx_child(child);
                }
                self.jsx_stack.pop();
            }
            JSXChild::ExpressionContainer(c) => match c.expression.as_expression() {
                None => {}
                Some(expr) => {
                    let text = self.slice(oxc_span::GetSpan::span(expr)).to_string();
                    if let Some(top) = self.jsx_stack.last_mut() {
                        top.expressions.push(text);
                    }
                    self.visit_expression(expr);
                }
            },
            JSXChild::Spread(_) => {}
        }
    }

    /// Fills the closed element's direct text and child expressions.
    fn jsx_close(&mut self) {
        let open = self
            .jsx_stack
            .pop()
            .expect("jsx_close without an open element");
        let Some(component) = open.component else {
            return;
        };
        let text = open.text.split_whitespace().collect::<Vec<_>>().join(" ");
        let element = &mut self.em.elements[component];
        if !text.is_empty() {
            element.semantics.insert("text".into(), s(text));
        }
        if !open.expressions.is_empty() {
            element.semantics.insert(
                "expressions".into(),
                list(open.expressions.iter().map(|x| s(x.clone()))),
            );
        }
    }

    fn dynamic(&mut self, span: oxc_span::Span, form: &str) {
        let mut sem = Semantics::new();
        sem.insert("form".into(), s(form));
        sem.insert("resolution".into(), s("unresolved"));
        sem.insert("expression".into(), s(self.slice(span)));
        self.em.emit(
            ElementKind::DynamicModuleResolution,
            Self::origin(span),
            Status::Undetermined {
                reason: "DYNAMIC_REQUIRE_UNRESOLVED",
                detail: "the module specifier is not a string literal".into(),
            },
            sem,
        );
    }

    /// Collects a bridge object's members as `(dotted name, value)` pairs.
    /// Nested objects flatten (`fs.readFile`), so a renderer call
    /// `window.<key>.<member>.<sub>()` joins to the same members map.
    fn bridge_members<'b>(
        &self,
        obj: &'b ObjectExpression<'b>,
        prefix: &str,
        depth: usize,
        out: &mut Vec<(String, &'b Expression<'b>)>,
    ) {
        for prop in &obj.properties {
            if let ObjectPropertyKind::ObjectProperty(p) = prop {
                let name = p
                    .key
                    .static_name()
                    .map(|n| n.to_string())
                    .unwrap_or_else(|| format!("[computed@{}]", p.span.start));
                let dotted = if prefix.is_empty() {
                    name
                } else {
                    format!("{prefix}.{name}")
                };
                match (depth < 3, p.value.without_parentheses()) {
                    (true, Expression::ObjectExpression(nested)) => {
                        self.bridge_members(nested, &dotted, depth + 1, out);
                    }
                    (_, value) => out.push((dotted, value)),
                }
            }
        }
    }

    fn preload_bridge(&mut self, call: &CallExpression<'_>) {
        let mut sem = Semantics::new();
        let key = string_arg(&call.arguments, 0);
        let status = match key {
            Some(key) => {
                sem.insert("key".into(), s(key));
                self.out.exposed_keys.insert(key.to_string());
                Status::Extracted
            }
            None => Status::Undetermined {
                reason: "BRIDGE_KEY_COMPUTED",
                detail: "the exposed key is not a string literal".into(),
            },
        };
        let arg = call
            .arguments
            .get(1)
            .and_then(|a| a.as_expression())
            .map(|e| e.without_parentheses());
        let (members, exposed_via): (BTreeMap<String, BTreeSet<String>>, Option<&str>) = match arg {
            // Inline object literal, or a module-scope `const` recorded when
            // its declarator was visited (source order).
            Some(Expression::ObjectExpression(obj)) => {
                let mut flattened = Vec::new();
                self.bridge_members(obj, "", 0, &mut flattened);
                let members = flattened
                    .into_iter()
                    .map(|(name, value)| (name, self.scan(value).ipc))
                    .collect();
                (members, Some("literal"))
            }
            Some(Expression::Identifier(id)) => {
                let members = self
                    .const_members
                    .get(id.name.as_str())
                    .cloned()
                    .unwrap_or_default();
                (members, Some("binding"))
            }
            _ => (BTreeMap::new(), None),
        };
        if let Some(via) = exposed_via {
            sem.insert("exposed_via".into(), s(via));
        }
        if !members.is_empty() {
            let map = members
                .into_iter()
                .map(|(name, ipc)| {
                    let mut member = BTreeMap::new();
                    member.insert("ipc".into(), list(ipc.iter().map(|c| s(c.clone()))));
                    (name, SemanticsValue::Map(member))
                })
                .collect();
            sem.insert("members".into(), SemanticsValue::Map(map));
        }
        self.em.emit(
            ElementKind::PreloadBridge,
            Self::origin(call.span),
            status,
            sem,
        );
    }
}

impl<'a> Visit<'a> for Walker<'_, '_> {
    fn visit_import_declaration(&mut self, it: &ImportDeclaration<'a>) {
        let module = canonical_module(it.source.value.as_str());
        self.module_import(it.span, &module, "import");
        for spec in it.specifiers.iter().flatten() {
            match spec {
                ImportDeclarationSpecifier::ImportSpecifier(sp) => {
                    let imported = match &sp.imported {
                        ModuleExportName::IdentifierName(n) => n.name.as_str().to_string(),
                        ModuleExportName::IdentifierReference(n) => n.name.as_str().to_string(),
                        ModuleExportName::StringLiteral(n) => n.value.as_str().to_string(),
                    };
                    self.bindings.insert(
                        sp.local.name.as_str().to_string(),
                        format!("{module}.{imported}"),
                    );
                }
                ImportDeclarationSpecifier::ImportDefaultSpecifier(sp) => {
                    self.bindings
                        .insert(sp.local.name.as_str().to_string(), module.clone());
                }
                ImportDeclarationSpecifier::ImportNamespaceSpecifier(sp) => {
                    self.bindings
                        .insert(sp.local.name.as_str().to_string(), module.clone());
                }
            }
        }
        walk::walk_import_declaration(self, it);
    }

    fn visit_import_expression(&mut self, it: &ImportExpression<'a>) {
        match it.source.without_parentheses() {
            Expression::StringLiteral(lit) => {
                let module = canonical_module(lit.value.as_str());
                self.module_import(it.span, &module, "import()");
            }
            _ => self.dynamic(it.span, "import()"),
        }
        walk::walk_import_expression(self, it);
    }

    fn visit_variable_declarator(&mut self, it: &VariableDeclarator<'a>) {
        if let Some(init) = &it.init {
            if let Some((module, member)) = require_target(init) {
                let base = match member {
                    Some(m) => format!("{module}.{m}"),
                    None => module,
                };
                match &it.id {
                    BindingPattern::BindingIdentifier(id) => {
                        self.bindings.insert(id.name.as_str().to_string(), base);
                    }
                    BindingPattern::ObjectPattern(pattern) => {
                        for prop in &pattern.properties {
                            if let (Some(key), BindingPattern::BindingIdentifier(local)) =
                                (prop.key.static_name(), &prop.value)
                            {
                                self.bindings.insert(
                                    local.name.as_str().to_string(),
                                    format!("{base}.{key}"),
                                );
                            }
                        }
                    }
                    _ => {}
                }
            }
            // React hooks on a declarator: `const [count, setCount] = useState('0')`.
            if let Expression::CallExpression(call) = init.without_parentheses() {
                if let Some(hook) = self.react_hook(&call.callee) {
                    self.handled_hooks.insert((call.span.start, call.span.end));
                    match (&it.id, hook.as_str()) {
                        (BindingPattern::ArrayPattern(arr), "useState") => {
                            let named = |p: Option<&BindingPattern<'a>>| {
                                p.and_then(|p| match p {
                                    BindingPattern::BindingIdentifier(id) => {
                                        Some(id.name.as_str().to_string())
                                    }
                                    _ => None,
                                })
                            };
                            let state = named(arr.elements.first().and_then(|e| e.as_ref()));
                            let setter = named(arr.elements.get(1).and_then(|e| e.as_ref()));
                            if let Some(state) = state {
                                self.react_state(call, &state, setter.as_deref());
                            } else {
                                self.react_hook_call(call, &hook, None);
                            }
                        }
                        (BindingPattern::BindingIdentifier(id), "useState") => {
                            self.react_state(call, id.name.as_str(), None);
                        }
                        (BindingPattern::BindingIdentifier(id), _) => {
                            self.react_hook_call(call, &hook, Some(id.name.as_str()));
                        }
                        _ => {}
                    }
                }
            }
            // A module-scope `const` object literal may later be exposed as
            // a preload bridge by name (`exposeInMainWorld('x', api)`), so
            // its members are scanned and kept now, in source order.
            if self.depth == 0 {
                if let (BindingPattern::BindingIdentifier(id), Expression::ObjectExpression(obj)) =
                    (&it.id, init.without_parentheses())
                {
                    let mut flattened = Vec::new();
                    self.bridge_members(obj, "", 0, &mut flattened);
                    let mut members = BTreeMap::new();
                    for (name, value) in flattened {
                        let scan = self.scan(value);
                        members.insert(name, scan.ipc);
                    }
                    self.const_members
                        .insert(id.name.as_str().to_string(), members);
                }
            }
            if let BindingPattern::BindingIdentifier(id) = &it.id {
                let local = id.name.as_str().to_string();
                match init.without_parentheses() {
                    Expression::CallExpression(call) => {
                        let callee = self.chain(&call.callee);
                        let arg = string_arg(&call.arguments, 0);
                        match (callee.as_deref(), arg) {
                            (Some("document.getElementById"), Some(dom_id)) => {
                                self.dom.insert(local, dom_id.to_string());
                            }
                            (Some("document.querySelector"), Some(sel))
                                if sel.starts_with('#')
                                    && sel[1..].chars().all(|c| {
                                        c.is_ascii_alphanumeric() || c == '-' || c == '_'
                                    }) =>
                            {
                                self.dom.insert(local, sel[1..].to_string());
                            }
                            _ => {}
                        }
                    }
                    Expression::NewExpression(new)
                        if self.chain(&new.callee).as_deref() == Some("electron.BrowserWindow") =>
                    {
                        self.windows.insert(local);
                    }
                    // A function value kept under a name, so JSX handlers can
                    // be written as a bare identifier.
                    Expression::ArrowFunctionExpression(arrow) => {
                        let summary = self.scan_arrow(arrow);
                        self.fns.insert(local, summary);
                    }
                    Expression::FunctionExpression(func) => {
                        let summary = self.scan_function(func);
                        self.fns.insert(local, summary);
                    }
                    _ => {}
                }
            }
        }
        walk::walk_variable_declarator(self, it);
    }

    fn visit_call_expression(&mut self, it: &CallExpression<'a>) {
        self.classify_call(it);
        let is_listener = matches!(
            it.callee.without_parentheses(),
            Expression::StaticMemberExpression(m) if m.property.name.as_str() == "addEventListener"
        );
        if is_listener {
            self.handler_depth += 1;
        }
        walk::walk_call_expression(self, it);
        if is_listener {
            self.handler_depth -= 1;
        }
    }

    fn visit_new_expression(&mut self, it: &NewExpression<'a>) {
        if let Some(callee) = self.chain(&it.callee) {
            if callee == "electron.BrowserWindow" {
                let mut sem = Semantics::new();
                sem.insert("api".into(), s("new BrowserWindow"));
                if let Some(options) = it.arguments.first().and_then(|a| a.as_expression()) {
                    sem.insert("options".into(), self.literal(options));
                    if let Expression::ObjectExpression(obj) = options.without_parentheses() {
                        let preload = obj.properties.iter().find_map(|p| match p {
                            ObjectPropertyKind::ObjectProperty(p)
                                if p.key.static_name().as_deref() == Some("webPreferences") =>
                            {
                                match p.value.without_parentheses() {
                                    Expression::ObjectExpression(prefs) => {
                                        prefs.properties.iter().find_map(|q| match q {
                                            ObjectPropertyKind::ObjectProperty(q)
                                                if q.key.static_name().as_deref()
                                                    == Some("preload") =>
                                            {
                                                Some(&q.value)
                                            }
                                            _ => None,
                                        })
                                    }
                                    _ => None,
                                }
                            }
                            _ => None,
                        });
                        if let Some(path) = preload
                            .and_then(|e| self.dirname_path(e))
                            .and_then(|p| normalise(&p))
                        {
                            sem.insert("preload_path".into(), s(path));
                        }
                    }
                }
                self.em.emit(
                    ElementKind::WindowLifecycle,
                    Self::origin(it.span),
                    Status::Extracted,
                    sem,
                );
            } else if let Some(rest) = callee.strip_prefix("electron.") {
                let mut sem = Semantics::new();
                sem.insert("api".into(), s(format!("new {rest}")));
                if OS_API_MODULES.contains(&rest) {
                    self.em.emit(
                        ElementKind::OsApiCall,
                        Self::origin(it.span),
                        Status::Extracted,
                        sem,
                    );
                } else {
                    self.em.unknown(
                        &format!("electron_api:new {rest}"),
                        Self::origin(it.span),
                        "ELECTRON_API_UNCLASSIFIED",
                        "an Electron constructor this extractor version does not classify",
                        sem,
                    );
                }
            }
        }
        walk::walk_new_expression(self, it);
    }

    fn visit_assignment_expression(&mut self, it: &AssignmentExpression<'a>) {
        match &it.left {
            AssignmentTarget::AssignmentTargetIdentifier(id) => {
                let name = id.name.as_str().to_string();
                self.note_assignment(&name, it.span.start);
            }
            AssignmentTarget::StaticMemberExpression(m) => {
                let prop = m.property.name.as_str();
                if prop.len() > 2
                    && prop.starts_with("on")
                    && prop[2..].chars().all(|c| c.is_ascii_lowercase())
                {
                    let target = self.dom_target(&m.object);
                    let event = prop[2..].to_string();
                    self.event_handler(it.span, &event, target, "property", Some(&it.right));
                }
            }
            _ => {}
        }
        walk::walk_assignment_expression(self, it);
    }

    fn visit_update_expression(&mut self, it: &UpdateExpression<'a>) {
        if let SimpleAssignmentTarget::AssignmentTargetIdentifier(id) = &it.argument {
            let name = id.name.as_str().to_string();
            self.note_assignment(&name, it.span.start);
        }
        walk::walk_update_expression(self, it);
    }

    fn visit_function(&mut self, it: &Function<'a>, flags: ScopeFlags) {
        if self.depth == 0 && it.r#type == FunctionType::FunctionDeclaration {
            if let Some(id) = &it.id {
                let summary = self.scan_function(it);
                self.fns.insert(id.name.as_str().to_string(), summary);
                let mut sem = Semantics::new();
                sem.insert("name".into(), s(id.name.as_str()));
                sem.insert(
                    "parameters".into(),
                    SemanticsValue::Int(it.params.items.len() as i64),
                );
                sem.insert("async".into(), b(it.r#async));
                sem.insert("form".into(), s("function_declaration"));
                self.em.emit(
                    ElementKind::LogicUnit,
                    Self::origin(it.span),
                    Status::Extracted,
                    sem,
                );
            }
        }
        self.depth += 1;
        walk::walk_function(self, it, flags);
        self.depth -= 1;
    }

    fn visit_jsx_element(&mut self, it: &JSXElement<'a>) {
        self.jsx_element(it);
    }

    fn visit_jsx_fragment(&mut self, it: &JSXFragment<'a>) {
        self.jsx_stack.push(OpenJsx {
            component: None,
            text: String::new(),
            expressions: Vec::new(),
        });
        for child in &it.children {
            self.jsx_child(child);
        }
        self.jsx_stack.pop();
    }

    fn visit_arrow_function_expression(&mut self, it: &ArrowFunctionExpression<'a>) {
        self.depth += 1;
        walk::walk_arrow_function_expression(self, it);
        self.depth -= 1;
    }
}

/// Scans a handler or bridge member without emitting anything.
struct Scan<'w> {
    bindings: &'w BTreeMap<String, String>,
    windows: &'w BTreeSet<String>,
    lets: &'w BTreeMap<String, LetInfo>,
    /// React state locals, local → state name.
    hook_state: &'w BTreeMap<String, String>,
    /// React setter locals, setter → state name.
    hook_setters: &'w BTreeMap<String, String>,
    prevents_default: bool,
    window_calls: BTreeSet<String>,
    mutates: BTreeSet<String>,
    /// Module-scope bindings read (a plain `x = …` is a write only).
    reads: BTreeSet<String>,
    ipc: BTreeSet<String>,
}

impl<'a> Visit<'a> for Scan<'_> {
    fn visit_call_expression(&mut self, it: &CallExpression<'a>) {
        if let Some(callee) = chain_with(self.bindings, self.windows, &it.callee) {
            if callee.ends_with(".preventDefault") {
                self.prevents_default = true;
            }
            if callee.starts_with("window.")
                && callee.matches('.').count() >= 2
                && !callee.ends_with(".addEventListener")
            {
                self.window_calls.insert(callee.clone());
            }
            if let Some(method) = callee.strip_prefix("electron.ipcRenderer.") {
                if let Some(channel) = string_arg(&it.arguments, 0) {
                    self.ipc.insert(format!("{method} {channel}"));
                }
            }
        }
        if let Expression::Identifier(id) = it.callee.without_parentheses() {
            if let Some(state) = self.hook_setters.get(id.name.as_str()) {
                self.mutates.insert(state.clone());
            }
        }
        walk::walk_call_expression(self, it);
    }

    fn visit_assignment_expression(&mut self, it: &AssignmentExpression<'a>) {
        if let AssignmentTarget::AssignmentTargetIdentifier(id) = &it.left {
            if self.lets.contains_key(id.name.as_str()) {
                self.mutates.insert(id.name.as_str().to_string());
                if it.operator == AssignmentOperator::Assign {
                    // A plain assignment writes the binding without reading it.
                    self.visit_expression(&it.right);
                    return;
                }
            }
            if let Some(state) = self.hook_setters.get(id.name.as_str()) {
                self.mutates.insert(state.clone());
            }
        }
        walk::walk_assignment_expression(self, it);
    }

    fn visit_identifier_reference(&mut self, it: &IdentifierReference<'a>) {
        let name = it.name.as_str();
        if self.hook_setters.contains_key(name) {
            return;
        }
        if let Some(state) = self.hook_state.get(name) {
            self.reads.insert(state.clone());
            return;
        }
        if self.lets.contains_key(name) {
            self.reads.insert(name.to_string());
        }
    }

    fn visit_update_expression(&mut self, it: &UpdateExpression<'a>) {
        if let SimpleAssignmentTarget::AssignmentTargetIdentifier(id) = &it.argument {
            if self.lets.contains_key(id.name.as_str()) {
                self.mutates.insert(id.name.as_str().to_string());
            }
        }
        walk::walk_update_expression(self, it);
    }
}
