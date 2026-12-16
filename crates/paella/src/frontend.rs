//! S02: canonical admission through goya-lang, then the `pollo-static/1`
//! capability check. Paella keeps no parser of its own.
//!
//! Admission uses GSSH/4, then GSSH/4-live. GSSH/7 is not admitted, so a
//! `scoped c` block is refused at admission with GY-E1026 (the static profile
//! runs no logic of either kind).

use crate::report::{Diagnostic, ExitClass, SourceSpan, StageId};
use crate::util::line_col;
use goya_lang::{ParsedScene, SceneCell, SourceRange};

/// What `pollo-static/1` implements, stated so reports can quote it.
pub const STATIC_PROFILE_SUPPORT: &str = "pollo-static/1 renders @cell and @button boxes (fill, stroke, text, absolute or \
proportional geometry) at 1920x1080, moves focus between @button elements with the D-pad (the desktop runtime's \
navigation rule), and records an action trace on Cross. Activation changes no state: the profile admits no \
@interaction, @state, @input, bindings, motion, presence conditions, graphics or scoped logic. @iden labels \
and hints are carried into the bundle and the action trace.";

pub struct Admitted {
    pub parsed: ParsedScene,
    pub source: String,
    pub path: String,
    pub admission: &'static str,
}

fn span(path: &str, source: &str, r: SourceRange) -> SourceSpan {
    let (line, column) = line_col(source, r.start);
    SourceSpan {
        path: path.to_string(),
        start: r.start,
        end: r.end,
        line,
        column,
    }
}

/// Canonical admission. Errors carry the GY code and the source span.
#[allow(clippy::result_large_err)] // one diagnostic, built once per build
pub fn admit(path: &str, source: &str) -> Result<Admitted, Diagnostic> {
    let res = match goya_lang::handoff::admit_v4(source) {
        Err(e) if e.code == "GY-E1012" => {
            goya_lang::handoff::admit_v4_live(source).map(|h| (h, "GSSH/4-live"))
        }
        other => other.map(|h| (h, "GSSH/4")),
    };
    match res {
        Ok((h, admission)) => Ok(Admitted {
            parsed: h.parsed().clone(),
            source: source.to_string(),
            path: path.to_string(),
            admission,
        }),
        Err(e) => {
            let s = span(path, source, e.range);
            let mut d = Diagnostic::new(ExitClass::Frontend, StageId::S02, 1, format!("{e}"))
                .observed(format!("`{}` at {}:{}:{}", e.name, s.line, s.column, path))
                .expected("source admitted by GSSH/4 or GSSH/4-live (canonical goya-lang admission)")
                .fix("Correct the source at the reported position; see docs/gssh for the profile rules.")
                .span(s);
            if e.code == "GY-E1026" {
                d = d
                    .capability("goya.scoped-logic")
                    .fix("Remove the scoped C block: the Pollo static profile runs no logic.");
            }
            Err(d)
        }
    }
}

struct Walker<'a> {
    path: &'a str,
    source: &'a str,
    parsed: &'a ParsedScene,
    out: Vec<Diagnostic>,
}

impl Walker<'_> {
    fn element_range(&self, cell: &SceneCell, scene_path: &[usize]) -> SourceRange {
        let by_path = self.parsed.entries.iter().find(|e| {
            matches!(e.kind.as_str(), "cell" | "button" | "input")
                && e.scene_path.as_deref() == Some(scene_path)
        });
        let by_name = || {
            self.parsed.entries.iter().find(|e| {
                matches!(e.kind.as_str(), "cell" | "button" | "input") && e.name == cell.name
            })
        };
        by_path
            .or_else(by_name)
            .map(|e| e.range)
            .unwrap_or(SourceRange { start: 0, end: 0 })
    }

    fn property_range(&self, within: SourceRange, names: &[&str]) -> SourceRange {
        self.parsed
            .entries
            .iter()
            .find(|e| {
                e.range.start >= within.start
                    && e.range.end <= within.end
                    && names.contains(&e.name.as_str())
            })
            .map(|e| e.range)
            .unwrap_or(within)
    }

    fn refuse(&mut self, range: SourceRange, capability: &str, what: String) {
        let n = self.out.len() as u32 + 2;
        let s = span(self.path, self.source, range);
        self.out.push(
            Diagnostic::new(ExitClass::Frontend, StageId::S02, n, format!("{what} is not supported by pollo-static/1"))
                .capability(capability)
                .observed(format!("{what} at {}:{}:{}", self.path, s.line, s.column))
                .expected("only the constructs listed in the profile statement")
                .fix(format!("Remove {what}, or wait for a Pollo profile that implements `{capability}`; Paella never drops behaviour silently."))
                .span(s),
        );
    }

    fn cell(&mut self, cell: &SceneCell, scene_path: &mut Vec<usize>) {
        let r = self.element_range(cell, scene_path);
        let mut props: Vec<(&str, &[&str], bool)> = vec![
            (
                "goya.input",
                &["@input"],
                cell.is_input || cell.kind == goya_lang::CellKind::Input,
            ),
            (
                "goya.display-binding",
                &["text-from"],
                cell.text_from.is_some(),
            ),
            (
                "goya.image-binding",
                &["image-from"],
                cell.image_from.is_some(),
            ),
            (
                "goya.presence",
                &["present-when", "when"],
                cell.present_when.is_some(),
            ),
            (
                "goya.motion",
                &["fill-to", "fill-period"],
                cell.fill_to.is_some() || cell.fill_period_s.is_some(),
            ),
            (
                "goya.motion",
                &["drift-p", "drift-period"],
                cell.drift_p.is_some() || cell.drift_period_s.is_some(),
            ),
            (
                "goya.motion",
                &["appear", "appear-from-p"],
                cell.appear_s.is_some() || cell.appear_from_p.is_some(),
            ),
            ("goya.graphic", &["@draw", "draw"], cell.draw.is_some()),
            (
                "goya.spatial",
                &["@spatial", "spatial"],
                cell.spatial.is_some(),
            ),
            ("goya.scroll", &["scroll"], cell.scroll),
            (
                "goya.gestures",
                &["@gestures", "gestures"],
                cell.gestures.is_some(),
            ),
            (
                "goya.remote-digit",
                &["remote-digit"],
                cell.remote_digit.is_some(),
            ),
            (
                "goya.remote-colour",
                &["remote-colour"],
                cell.remote_colour.is_some(),
            ),
            (
                "goya.colour-group",
                &["colour-group"],
                cell.colour_group.is_some(),
            ),
            (
                "goya.sky",
                &["sky", "contrast-sky"],
                cell.sky.is_some() || cell.contrast_sky,
            ),
        ];
        if let Some(iden) = &cell.iden {
            if !iden.reserved.is_empty() {
                props.push(("goya.iden-reserved", &["@iden"], true));
            }
        }
        for (cap, names, present) in props {
            if present {
                let pr = self.property_range(r, names);
                self.refuse(pr, cap, format!("`{}` on `{}`", names[0], cell.name));
            }
        }
        for (i, child) in cell.children.iter().enumerate() {
            scene_path.push(i);
            self.cell(child, scene_path);
            scene_path.pop();
        }
    }
}

/// Every construct outside `pollo-static/1`, each with its source span and
/// capability name. Empty means admitted.
pub fn static_profile_refusals(a: &Admitted) -> Vec<Diagnostic> {
    let p = &a.parsed;
    let mut w = Walker {
        path: &a.path,
        source: &a.source,
        parsed: p,
        out: Vec::new(),
    };
    let entry_range = |kind: &str, name: Option<&str>| {
        p.entries
            .iter()
            .find(|e| e.kind == kind && name.is_none_or(|n| e.name == n))
            .map(|e| e.range)
            .unwrap_or(SourceRange { start: 0, end: 0 })
    };
    for i in &p.scene.interactions {
        let r = entry_range("interaction", Some(&i.name));
        w.refuse(r, "goya.interaction", format!("@interaction `{}`", i.name));
    }
    let d = &p.declarations;
    if let Some((_, r)) = &d.state {
        w.refuse(*r, "goya.state", "@state".into());
    }
    if !d.bindings.is_empty() {
        let r = entry_range("binding", None);
        w.refuse(r, "goya.input-binding", "input bindings".into());
    }
    if d.persistence_cache_targets.is_some() || d.persistence_migration.is_some() {
        w.refuse(
            entry_range("persistence", None),
            "goya.persistence",
            "@persistence".into(),
        );
    }
    if !d.platform_exceptions.is_empty() {
        w.refuse(
            entry_range("platform", None),
            "goya.platform-exception",
            "platform exceptions".into(),
        );
    }
    if d.desktop.is_some() {
        w.refuse(
            entry_range("desktop", None),
            "goya.desktop",
            "@desktop".into(),
        );
    }
    for l in &d.links {
        let _ = l;
        w.refuse(entry_range("link", None), "goya.link", "@link".into());
    }
    if !d.apps.is_empty() {
        w.refuse(entry_range("apps", None), "goya.apps", "@apps".into());
    }
    for g in &d.graphics {
        w.refuse(
            entry_range("graphic", Some(&g.name)),
            "goya.graphic",
            format!("@graphic `{}`", g.name),
        );
    }
    if !p.scene.intents.is_empty() {
        w.refuse(entry_range("intent", None), "goya.intent", "@intent".into());
    }
    if p.scene.chromatics.is_some() {
        w.refuse(
            entry_range("chromatics", None),
            "goya.chromatics",
            "@chromatics".into(),
        );
    }
    w.cell(&p.scene.root, &mut Vec::new());
    // Identity: button names key the action trace, so they must be unique.
    let mut seen = std::collections::BTreeMap::new();
    collect_buttons(&p.scene.root, &mut seen);
    for (name, count) in seen {
        if count > 1 {
            let r = p
                .entries
                .iter()
                .filter(|e| e.kind == "button" && e.name == name)
                .nth(1)
                .map(|e| e.range)
                .unwrap_or(SourceRange { start: 0, end: 0 });
            w.refuse(
                r,
                "goya.unique-button-name",
                format!("{count} buttons named `{name}`"),
            );
        }
    }
    let mut out = w.out;
    for (i, d) in out.iter_mut().enumerate() {
        d.root_cause = i == 0;
    }
    out
}

fn collect_buttons(c: &SceneCell, seen: &mut std::collections::BTreeMap<String, usize>) {
    if c.kind == goya_lang::CellKind::Button {
        *seen.entry(c.name.clone()).or_default() += 1;
    }
    for ch in &c.children {
        collect_buttons(ch, seen);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const OK: &str = r#"@ontology tiny {
    @cell window { id: "window"; fill: #101018;
        @button go { id: "go"; position_p: (0.1, 0.1, 0); extent_p: (0.3, 0.2, 0); text: "go"; fill: #555555; @iden { label: "Go"; } }
    }
}"#;

    #[test]
    fn a_static_scene_is_admitted() {
        let a = admit("tiny.gscene", OK).unwrap();
        assert_eq!(static_profile_refusals(&a), vec![]);
    }

    #[test]
    fn syntax_errors_carry_a_span() {
        let bad = OK.replace("fill: #101018;", "fill: #10101;");
        let d = admit("tiny.gscene", &bad).err().unwrap();
        assert_eq!(d.family, "PAELLA-FRONTEND");
        let s = d.source.unwrap();
        assert!(s.line >= 1 && s.end >= s.start);
    }

    #[test]
    fn duplicate_buttons_are_refused() {
        let dup = OK.replace(
            "@iden { label: \"Go\"; } }",
            "@iden { label: \"Go\"; } }\n        @button go { id: \"go2\"; position_p: (0.5, 0.1, 0); extent_p: (0.3, 0.2, 0); text: \"again\"; fill: #555555; @iden { label: \"Again\"; } }",
        );
        match admit("tiny.gscene", &dup) {
            Err(d) => assert_eq!(d.family, "PAELLA-FRONTEND"),
            Ok(a) => {
                let r = static_profile_refusals(&a);
                assert!(
                    r.iter()
                        .any(|d| d.capability.as_deref() == Some("goya.unique-button-name")),
                    "{r:?}"
                );
            }
        }
    }
}
