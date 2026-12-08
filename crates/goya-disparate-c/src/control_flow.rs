//! Conservative source-call placement contexts for Vatican.
//!
//! This is not a CFG proof. The supported placement root is `main`, with
//! its straight-line statements, canonical raylib frame loop and direct
//! button then-branches. Other branches and helper bodies remain static
//! extraction evidence but need explicit presence/call-site lowering before
//! they can become visible UI. This pass never consumes source locations.

use serde_json::Value;
use std::collections::BTreeMap;

#[derive(Clone, Default)]
pub(crate) struct Context {
    pub limit: Option<String>,
    pub frame: bool,
}

pub(crate) type Calls = BTreeMap<String, Context>;

fn kind(node: &Value) -> &str {
    node.get("kind").and_then(Value::as_str).unwrap_or("")
}

fn children(node: &Value) -> &[Value] {
    node.get("inner")
        .and_then(Value::as_array)
        .map_or(&[], Vec::as_slice)
}

fn implicit(mut node: &Value) -> &Value {
    while kind(node) == "ImplicitCastExpr" {
        let [inner] = children(node) else { break };
        node = inner;
    }
    node
}

fn direct_call(node: &Value, name: &str) -> bool {
    let node = implicit(node);
    kind(node) == "CallExpr"
        && children(node)
            .first()
            .and_then(crate::ast::direct_callee)
            .as_deref()
            == Some(name)
}

fn frame_condition(node: &Value) -> bool {
    let node = implicit(node);
    kind(node) == "UnaryOperator"
        && node.get("opcode").and_then(Value::as_str) == Some("!")
        && matches!(children(node), [call] if direct_call(call, "WindowShouldClose") && children(implicit(call)).len() == 1)
}

fn limited(context: &Context, reason: &str) -> Context {
    Context {
        limit: context.limit.clone().or_else(|| Some(reason.to_string())),
        ..context.clone()
    }
}

fn transfers(node: &Value) -> bool {
    matches!(
        kind(node),
        "ReturnStmt" | "BreakStmt" | "ContinueStmt" | "GotoStmt" | "IndirectGotoStmt"
    ) || children(node).iter().any(transfers)
}

/// Records a context for every CallExpr, keyed by its clang AST node ID.
pub(crate) fn calls(function: &Value, placement_root: bool) -> Calls {
    let context = Context {
        limit: (!placement_root).then(|| "call is outside the main placement root; helper or unreachable code needs call-site expansion".into()),
        frame: false,
    };
    let mut out = Calls::new();
    walk(function, &context, &mut out);
    out
}

fn walk(node: &Value, context: &Context, calls: &mut Calls) {
    let kids = children(node);
    if kind(node) == "CallExpr" {
        if let Some(id) = node.get("id").and_then(Value::as_str) {
            calls.insert(id.to_string(), context.clone());
        }
    }
    match kind(node) {
        "CompoundStmt" => {
            let mut next = context.clone();
            for child in kids {
                walk(child, &next, calls);
                if transfers(child) {
                    next = limited(
                        &next,
                        "call follows a possible control transfer; presence is not reconstructed",
                    );
                }
            }
        }
        "IfStmt" => {
            let [condition, then, rest @ ..] = kids else {
                for child in kids {
                    walk(child, &limited(context, "unsupported if structure"), calls);
                }
                return;
            };
            walk(condition, context, calls);
            let branch = if direct_call(condition, "GuiButton") {
                context.clone()
            } else {
                limited(
                    context,
                    "call is conditional; presence is not reconstructed",
                )
            };
            walk(then, &branch, calls);
            for child in rest {
                walk(
                    child,
                    &limited(
                        context,
                        "call is in an else branch; presence is not reconstructed",
                    ),
                    calls,
                );
            }
        }
        "WhileStmt" => {
            if let [condition, body] = kids {
                if frame_condition(condition) {
                    let frame = Context {
                        frame: true,
                        ..context.clone()
                    };
                    walk(condition, &frame, calls);
                    walk(body, &frame, calls);
                    return;
                }
            }
            for child in kids {
                walk(child, &limited(context, "call is in an unsupported loop; frame/presence semantics are not reconstructed"), calls);
            }
        }
        "ForStmt"
        | "DoStmt"
        | "SwitchStmt"
        | "ConditionalOperator"
        | "BinaryConditionalOperator" => {
            for child in kids {
                walk(
                    child,
                    &limited(
                        context,
                        "call is conditional or repeated; presence is not reconstructed",
                    ),
                    calls,
                );
            }
        }
        "BinaryOperator"
            if matches!(
                node.get("opcode").and_then(Value::as_str),
                Some("&&" | "||")
            ) =>
        {
            for (index, child) in kids.iter().enumerate() {
                if index == 0 {
                    walk(child, context, calls);
                } else {
                    walk(
                        child,
                        &limited(
                            context,
                            "call is short-circuited; presence is not reconstructed",
                        ),
                        calls,
                    );
                }
            }
        }
        _ => {
            for child in kids {
                walk(child, context, calls);
            }
        }
    }
}
