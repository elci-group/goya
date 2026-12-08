//! Strict conformance corpus for GSSH/7 scoped logic sets (decision D21).
//!
//! The profile text is `docs/gssh/GSSH-7.md` (approved 2 December 2026); this
//! corpus checks each of its rules against the public API, at the exact
//! source range the profile names:
//!
//! * every earlier strict profile, every earlier handoff and the
//!   compatibility parser refuse a scoped block (`GY-E1026`, at the block);
//! * each admission rule refuses with `GY-E1027` at the block, before the D1
//!   compiler's `GY-E1004`; key order and key set are `GY-E1000`;
//! * the selection table holds for every GSSH platform, preference and
//!   declaration (`GY-E1028`), and units are verified by digest (`GY-E1029`);
//! * the live split matches GSSH/4's: `text-from` needs GSSH/7-live;
//! * byte deletions inside the block never panic and report in-bounds,
//!   char-aligned ranges, deterministically.
//!
//! Consumers bind to this corpus through the compliance register
//! (`docs/gssh/consumer-compliance.toml`, `logic_sets`).

use goya_lang::handoff::{self, CONTRACT_V7, CONTRACT_V7_LIVE};
use goya_lang::{
    compile_d1_interactions, parse, parse_strict, parse_strict_gssh2, parse_strict_gssh3,
    parse_strict_gssh3_live, parse_strict_gssh4, parse_strict_gssh4_live, parse_strict_gssh5,
    parse_strict_gssh5_live, parse_strict_gssh7, parse_strict_gssh7_live, platform_admits_scoped_c,
    select_logic_set, verify_scoped_unit, LogicSet, ParsedScene, Preference, PureLogic,
    SourceRange, StrictParseError, TargetLogic, TransitionError,
};

/// SHA-256 of the empty unit.
const EMPTY: &str = "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855";
const SET: &str = "set count = state.count + input.amount;";
const PLATFORMS: [&str; 9] = [
    "android",
    "android_tv",
    "ios",
    "tvos",
    "macos",
    "windows",
    "linux",
    "browser",
    "webos",
];

type Admit = fn(&str) -> Result<ParsedScene, StrictParseError>;

/// A GSSH/4-shaped scene: one input with its required `@iden`.
fn scene(scoped: &str, sets: &str) -> String {
    format!(
        "@ontology app {{\n  @state {{ count: int = 0 session; }}\n  @cell root {{ id: \"root\";\n    \
         @input amount {{ id: \"amount\"; text: \"1\"; @iden {{ label: \"Amount\"; }} }}\n    \
         @button add {{ id: \"add\"; text: \"Add\"; }}\n  }}\n  \
         @interaction add {{ id: \"action.add\"; trigger: button.add.activate; class: D1;\n    \
         state {{ read count: int; write count: int; }}\n    input {{ amount: int from \"amount\"; }}\n    \
         {scoped}\n    {sets}\n  }}\n}}\n"
    )
}

/// A scene with no input, so profiles before GSSH/4 (no `@iden`) reach the block.
fn bare_scene(scoped: &str) -> String {
    format!(
        "@ontology app {{ @state {{ count: int = 0 session; }} \
         @cell root {{ id: \"root\"; @button add {{ id: \"add\"; text: \"Add\"; }} }} \
         @interaction add {{ id: \"action.add\"; trigger: button.add.activate; class: D1; \
         state {{ read count: int; write count: int; }} input {{ }} \
         {scoped} set count = state.count + 1; }} }}"
    )
}

fn block_with(unit: &str, entry: &str, sha256: &str, pure: &str) -> String {
    format!(
        "scoped c {{ unit: \"{unit}\"; entry: \"{entry}\"; sha256: \"{sha256}\"; pure: {pure}; }}"
    )
}

fn block(pure: &str) -> String {
    block_with("scoped/goya_action_add.c", "goya_action_add", EMPTY, pure)
}

fn text(source: &str, range: SourceRange) -> &str {
    &source[range.start..range.end]
}

/// The error is `code` and spans exactly `expected` (the first occurrence).
#[track_caller]
fn assert_refused_at(
    result: Result<ParsedScene, StrictParseError>,
    source: &str,
    code: &str,
    expected: &str,
) {
    let error = result.expect_err("must be refused");
    assert_eq!(error.code, code, "{error}");
    assert_eq!(text(source, error.range), expected, "{code} range");
}

#[test]
fn earlier_strict_profiles_refuse_scoped_logic_at_the_block() {
    let scoped = block("equivalent");
    let gssh4_source = scene(&scoped, SET);
    let gssh4: [(&str, Admit); 4] = [
        ("GSSH/4", parse_strict_gssh4),
        ("GSSH/4-live", parse_strict_gssh4_live),
        ("GSSH/5", parse_strict_gssh5),
        ("GSSH/5-live", parse_strict_gssh5_live),
    ];
    for (name, admit) in gssh4 {
        let error = admit(&gssh4_source).expect_err(name);
        assert_eq!(error.code, "GY-E1026", "{name}: {error}");
        assert_eq!(text(&gssh4_source, error.range), scoped, "{name}");
    }
    let bare = bare_scene(&scoped);
    // GSSH/1 has no @state or @interaction, so it refuses before the block.
    assert!(parse_strict(&bare).is_err());
    assert!(handoff::admit(&bare).is_err());
    let earlier: [(&str, Admit); 3] = [
        ("GSSH/2", parse_strict_gssh2),
        ("GSSH/3", parse_strict_gssh3),
        ("GSSH/3-live", parse_strict_gssh3_live),
    ];
    for (name, admit) in earlier {
        let error = admit(&bare).expect_err(name);
        assert_eq!(error.code, "GY-E1026", "{name}: {error}");
        assert_eq!(text(&bare, error.range), scoped, "{name}");
    }
    // The handoffs follow their profiles.
    for (name, result) in [
        ("admit_v2", handoff::admit_v2(&bare).map(|_| ())),
        ("admit_v3", handoff::admit_v3(&bare).map(|_| ())),
        ("admit_v3_live", handoff::admit_v3_live(&bare).map(|_| ())),
        ("admit_v4", handoff::admit_v4(&gssh4_source).map(|_| ())),
        (
            "admit_v4_live",
            handoff::admit_v4_live(&gssh4_source).map(|_| ()),
        ),
        ("admit_v5", handoff::admit_v5(&gssh4_source).map(|_| ())),
        (
            "admit_v5_live",
            handoff::admit_v5_live(&gssh4_source).map(|_| ()),
        ),
    ] {
        assert_eq!(result.expect_err(name).code, "GY-E1026", "{name}");
    }
    // The compatibility parser refuses it too.
    assert!(parse(&gssh4_source).is_err());
    assert!(parse(&bare).is_err());
    // Without the block, every one of these scenes is admitted where it was.
    assert!(parse_strict_gssh4(&scene("", SET)).is_ok());
    assert!(parse_strict_gssh2(&bare_scene("")).is_ok());
}

#[test]
fn gssh7_admits_the_block_and_records_it() {
    for pure in ["equivalent", "absent"] {
        let scoped = block(pure);
        let source = scene(&scoped, if pure == "absent" { "" } else { SET });
        for (contract, handoff) in [
            (CONTRACT_V7, handoff::admit_v7(&source).unwrap()),
            (CONTRACT_V7_LIVE, handoff::admit_v7_live(&source).unwrap()),
        ] {
            assert_eq!(handoff.contract(), contract);
            let add = &handoff.parsed().scene.interactions[0];
            let decl = add.scoped.as_ref().expect("scoped block");
            assert_eq!(decl.unit, "scoped/goya_action_add.c");
            assert_eq!(decl.entry, "goya_action_add");
            assert_eq!(decl.sha256, EMPTY);
            let expected = if pure == "absent" {
                PureLogic::Absent
            } else {
                PureLogic::Equivalent
            };
            assert_eq!(decl.pure, expected);
            assert_eq!(text(&source, decl.range), scoped);
        }
        // Admission is deterministic.
        let a = parse_strict_gssh7(&source).unwrap();
        let b = parse_strict_gssh7(&source).unwrap();
        assert_eq!(
            a.scene.interactions[0].scoped,
            b.scene.interactions[0].scoped
        );
    }
    // Every GSSH/4 scene is a GSSH/7 scene.
    let plain = scene("", SET);
    assert!(parse_strict_gssh7(&plain).is_ok());
    assert!(parse_strict_gssh7_live(&plain).is_ok());
}

#[test]
fn malformed_blocks_are_gssh7_admission_errors_at_the_block() {
    let long_entry = format!("e{}", "x".repeat(63));
    let ok_entry = format!("e{}", "x".repeat(62));
    // Rule 1: unit, entry and sha256 shapes.
    let shapes = [
        block_with("../x.c", "e", EMPTY, "equivalent"),
        block_with("/abs.c", "e", EMPTY, "equivalent"),
        block_with("scoped/x.h", "e", EMPTY, "equivalent"),
        block_with("scoped//x.c", "e", EMPTY, "equivalent"),
        block_with("./x.c", "e", EMPTY, "equivalent"),
        block_with("scoped/a b.c", "e", EMPTY, "equivalent"),
        block_with("scoped\\\\x.c", "e", EMPTY, "equivalent"),
        block_with(".c", "e", EMPTY, "equivalent"),
        block_with("x.c", "9bad", EMPTY, "equivalent"),
        block_with("x.c", "has-dash", EMPTY, "equivalent"),
        block_with("x.c", "", EMPTY, "equivalent"),
        block_with("x.c", &long_entry, EMPTY, "equivalent"),
        block_with("x.c", "e", &EMPTY.to_uppercase(), "equivalent"),
        block_with("x.c", "e", &EMPTY[..63], "equivalent"),
        block_with("x.c", "e", &format!("{}g", &EMPTY[..63]), "equivalent"),
    ];
    for scoped in &shapes {
        let source = scene(scoped, SET);
        assert_refused_at(parse_strict_gssh7(&source), &source, "GY-E1027", scoped);
        assert_refused_at(
            parse_strict_gssh7_live(&source),
            &source,
            "GY-E1027",
            scoped,
        );
    }
    // The limits themselves are admitted.
    let edge = block_with("a.c", &ok_entry, EMPTY, "equivalent");
    assert!(parse_strict_gssh7(&scene(&edge, SET)).is_ok());

    // Rule 3: only int and bool keys.
    let scoped = block("equivalent");
    let source = scene(&scoped, SET).replace("amount: int from", "amount: text from");
    assert_refused_at(parse_strict_gssh7(&source), &source, "GY-E1027", &scoped);

    // Rule 4: the pure marker agrees with the set statements, and this is
    // reported as GY-E1027, not as the D1 compiler's GY-E1004.
    for (pure, sets) in [("absent", SET), ("equivalent", "")] {
        let scoped = block(pure);
        let source = scene(&scoped, sets);
        assert_refused_at(parse_strict_gssh7(&source), &source, "GY-E1027", &scoped);
    }

    // Rule 5: no two interactions share a unit or an entry. The second
    // block is the one refused.
    for (unit, entry) in [
        ("scoped/goya_action_add.c", "other"),
        ("scoped/other.c", "goya_action_add"),
    ] {
        let second = block_with(unit, entry, EMPTY, "equivalent");
        let source = scene(&block("equivalent"), SET).replace(
            "\n  @interaction add",
            &format!(
                "\n  @interaction again {{ id: \"action.again\"; trigger: button.add.activate; class: D1; \
                 state {{ read count: int; write count: int; }} input {{ }} {second} set count = state.count + 1; }}\n  \
                 @interaction add"
            ),
        );
        let error = parse_strict_gssh7(&source).expect_err("duplicate unit or entry");
        assert_eq!(error.code, "GY-E1027", "{error}");
        let range = text(&source, error.range);
        assert!(range == second || range == block("equivalent"), "{range}");
    }
}

#[test]
fn key_set_and_order_are_syntax() {
    let cases = [
        // reordered
        format!("scoped c {{ entry: \"e\"; unit: \"a.c\"; sha256: \"{EMPTY}\"; pure: equivalent; }}"),
        // missing pure
        format!("scoped c {{ unit: \"a.c\"; entry: \"e\"; sha256: \"{EMPTY}\"; }}"),
        // extra key
        format!("scoped c {{ unit: \"a.c\"; entry: \"e\"; sha256: \"{EMPTY}\"; pure: equivalent; abi: \"x\"; }}"),
        // unknown pure marker
        format!("scoped c {{ unit: \"a.c\"; entry: \"e\"; sha256: \"{EMPTY}\"; pure: maybe; }}"),
        // another language
        format!("scoped rust {{ unit: \"a.c\"; entry: \"e\"; sha256: \"{EMPTY}\"; pure: equivalent; }}"),
    ];
    for scoped in &cases {
        let source = scene(scoped, SET);
        let error = parse_strict_gssh7(&source).expect_err(scoped);
        assert_eq!(error.code, "GY-E1000", "{scoped}: {error}");
        assert!(error.range.end <= source.len());
    }
}

#[test]
fn the_selection_table_holds_for_every_platform() {
    let sources = [
        ("none", scene("", SET)),
        ("equivalent", scene(&block("equivalent"), SET)),
        ("absent", scene(&block("absent"), "")),
    ];
    for platform in PLATFORMS {
        let native = !matches!(platform, "browser" | "webos");
        assert_eq!(
            platform_admits_scoped_c(platform),
            Some(native),
            "{platform}"
        );
        for prefer in [Preference::Pure, Preference::Scoped] {
            let target = TargetLogic::for_platform(platform, prefer).unwrap();
            assert_eq!(target.scoped_c, native);
            for (declaration, source) in &sources {
                let parsed = parse_strict_gssh7(source).unwrap();
                let add = &parsed.scene.interactions[0];
                let got = select_logic_set(add, target);
                let context = format!("{platform} {prefer:?} {declaration}");
                match (*declaration, native, prefer) {
                    ("none", _, _)
                    | ("equivalent", false, _)
                    | ("equivalent", true, Preference::Pure) => {
                        assert!(
                            matches!(got, Ok(LogicSet::Pure(s)) if s.len() == 1),
                            "{context}"
                        )
                    }
                    ("equivalent", true, Preference::Scoped) | ("absent", true, _) => {
                        assert!(
                            matches!(got, Ok(LogicSet::ScopedC(d)) if d.entry == "goya_action_add"),
                            "{context}"
                        )
                    }
                    ("absent", false, _) => {
                        assert_eq!(got.unwrap_err().code(), "GY-E1028", "{context}")
                    }
                    _ => unreachable!(),
                }
            }
        }
    }
    // Names outside the table are not GSSH platforms; hosts never widen it.
    for name in ["", "Linux", "wasm", "amiga", "android-tv"] {
        assert_eq!(platform_admits_scoped_c(name), None, "{name}");
        assert_eq!(TargetLogic::for_platform(name, Preference::Scoped), None);
    }
}

#[test]
fn pure_only_consumers_fail_closed_on_absent_pure_logic() {
    let absent = parse_strict_gssh7(&scene(&block("absent"), "")).unwrap();
    assert_eq!(
        compile_d1_interactions(&absent.scene).unwrap_err(),
        TransitionError::PureLogicAbsent
    );
    let equivalent = parse_strict_gssh7(&scene(&block("equivalent"), SET)).unwrap();
    assert_eq!(compile_d1_interactions(&equivalent.scene).unwrap().len(), 1);
}

#[test]
fn units_are_verified_by_their_exact_bytes() {
    let unit = b"#include <stdint.h>\n";
    let digest = "fe8c4b9e8d3ed3e01d0b1a6c5e7a3f1e1aa0d7ee5d4a3c5f3d4c1f0a9b8e7d6c";
    let parsed = parse_strict_gssh7(&scene(&block("equivalent"), SET)).unwrap();
    let add = &parsed.scene.interactions[0];
    let decl = add.scoped.as_ref().unwrap();
    assert!(verify_scoped_unit(add, decl, b"").is_ok());
    for bytes in [&unit[..], b" ", b"\n", b"\0"] {
        let refusal = verify_scoped_unit(add, decl, bytes).unwrap_err();
        assert_eq!(refusal.code(), "GY-E1029");
        let message = refusal.to_string();
        assert!(
            message.contains(EMPTY) && message.contains("scoped/goya_action_add.c"),
            "{message}"
        );
    }
    // A declared digest is compared, never recomputed from the declaration.
    let other = block_with(
        "scoped/goya_action_add.c",
        "goya_action_add",
        digest,
        "equivalent",
    );
    let parsed = parse_strict_gssh7(&scene(&other, SET)).unwrap();
    let add = &parsed.scene.interactions[0];
    assert_eq!(
        verify_scoped_unit(add, add.scoped.as_ref().unwrap(), b"")
            .unwrap_err()
            .code(),
        "GY-E1029"
    );
}

#[test]
fn live_bindings_need_gssh7_live() {
    let scoped = block("equivalent");
    let source = scene(&scoped, SET).replace(
        "@button add { id: \"add\"; text: \"Add\"; }",
        "@button add { id: \"add\"; text: \"Add\"; } @cell shown { id: \"shown\"; text-from: state.count; }",
    );
    if let Err(error) = parse_strict_gssh7_live(&source) {
        panic!("{error} at {:?}", text(&source, error.range));
    }
    let error = parse_strict_gssh7(&source).expect_err("text-from is live surface");
    assert_ne!(error.code, "GY-E1026");
    assert_ne!(error.code, "GY-E1027");
}

#[test]
fn byte_deletions_in_the_block_are_deterministic_and_in_bounds() {
    let scoped = block("equivalent");
    let source = scene(&scoped, SET);
    let start = source.find(&scoped).unwrap();
    for (offset, ch) in scoped.char_indices() {
        let at = start + offset;
        let mut mutant = source.clone();
        mutant.replace_range(at..at + ch.len_utf8(), "");
        for admit in [parse_strict_gssh7 as Admit, parse_strict_gssh7_live] {
            let first = admit(&mutant);
            let second = admit(&mutant);
            match (&first, &second) {
                (Ok(a), Ok(b)) => assert_eq!(
                    a.scene.interactions[0].scoped,
                    b.scene.interactions[0].scoped
                ),
                (Err(a), Err(b)) => {
                    assert_eq!(
                        (a.code, a.range.start, a.range.end),
                        (b.code, b.range.start, b.range.end)
                    );
                    assert!(
                        a.range.start <= a.range.end && a.range.end <= mutant.len(),
                        "{a}"
                    );
                    assert!(
                        mutant.is_char_boundary(a.range.start)
                            && mutant.is_char_boundary(a.range.end)
                    );
                }
                _ => panic!("nondeterministic admission after deleting byte {at}"),
            }
        }
    }
}
