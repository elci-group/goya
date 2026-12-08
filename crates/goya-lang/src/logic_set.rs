//! Logic-set selection for GSSH/7 interactions (decision D21, approved 2 December 2026).
//!
//! A GSSH/7 interaction may carry two logic sets: the pure `set`
//! statements, which every target can run on the D1 VM, and a scoped C
//! unit, which only targets that compile C can use. A target compiler calls
//! [`select`] once per interaction with its own [`TargetLogic`] and
//! lowers the set it gets back, or refuses the scene with `GY-E1028` when
//! no set fits. A unit it loads must pass [`verify_unit`] first
//! (`GY-E1029`). Selection never inspects the host: it is a function of the
//! declaration and the target's fixed eligibility.

use crate::scene::{InteractionDecl, PureLogic, ScopedLogicDecl, StateAssignment};
use sha2::{Digest, Sha256};
use std::fmt;

/// The calling convention a scoped C unit implements (`docs/gssh/GSSH-7.md`).
pub const SCOPED_C_ABI: &str = "GY-SCOPED-C/0";

/// Which set a target takes when an interaction carries both.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Preference {
    /// Run the pure set on the D1 VM. The default: it is portable and its
    /// outcome is hashed and replayable.
    Pure,
    /// Link the scoped C unit.
    Scoped,
}

/// What one target can run.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TargetLogic {
    /// The target compiles and links C units.
    pub scoped_c: bool,
    pub prefer: Preference,
}

impl TargetLogic {
    /// The fixed eligibility of a GSSH platform, with a preference. `None`
    /// for a name that is not a GSSH platform.
    pub fn for_platform(platform: &str, prefer: Preference) -> Option<Self> {
        platform_admits_scoped_c(platform).map(|scoped_c| Self { scoped_c, prefer })
    }
}

/// Whether a GSSH platform may use scoped C (D21 eligibility table).
///
/// Native platforms have a C toolchain in their build (the Android NDK,
/// Xcode, MSVC or clang, GCC). `browser` and `webos` run Goya as web
/// content and have none; compiling units to WebAssembly would be a
/// separate decision. `None` for a name that is not a GSSH platform.
pub fn platform_admits_scoped_c(platform: &str) -> Option<bool> {
    match platform {
        "android" | "android_tv" | "ios" | "tvos" | "macos" | "windows" | "linux" => Some(true),
        "browser" | "webos" => Some(false),
        _ => None,
    }
}

/// The logic set a target lowers for one interaction.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LogicSet<'a> {
    /// The pure `set` statements, for the D1 VM.
    Pure(&'a [StateAssignment]),
    /// The scoped C unit.
    ScopedC(&'a ScopedLogicDecl),
}

/// Why a target cannot run an interaction.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum LogicSetRefusal {
    /// `GY-E1028`: the interaction has only scoped C logic and the target
    /// cannot use scoped C.
    NoUsableSet { interaction: String },
    /// `GY-E1029`: the loaded unit's bytes do not match the declared digest.
    UnitMismatch {
        interaction: String,
        unit: String,
        expected: String,
        found: String,
    },
}

impl LogicSetRefusal {
    pub fn code(&self) -> &'static str {
        match self {
            Self::NoUsableSet { .. } => "GY-E1028",
            Self::UnitMismatch { .. } => "GY-E1029",
        }
    }
}

impl fmt::Display for LogicSetRefusal {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::NoUsableSet { interaction } => write!(
                f,
                "GY-E1028: no logic set for this target '{interaction}': only scoped C, and the target cannot use it"
            ),
            Self::UnitMismatch {
                interaction,
                unit,
                expected,
                found,
            } => write!(
                f,
                "GY-E1029: scoped unit '{unit}' of '{interaction}' has sha256 {found}, declared {expected}"
            ),
        }
    }
}

impl std::error::Error for LogicSetRefusal {}

/// Selects the logic set `target` lowers for `interaction`.
///
/// * No scoped block: the pure set.
/// * `pure: equivalent`: the scoped unit when the target can use it and
///   prefers it, otherwise the pure set.
/// * `pure: absent`: the scoped unit when the target can use it, otherwise
///   `GY-E1028`.
pub fn select<'a>(
    interaction: &'a InteractionDecl,
    target: TargetLogic,
) -> Result<LogicSet<'a>, LogicSetRefusal> {
    let pure = LogicSet::Pure(&interaction.assignments);
    let Some(scoped) = &interaction.scoped else {
        return Ok(pure);
    };
    match scoped.pure {
        PureLogic::Equivalent if target.scoped_c && target.prefer == Preference::Scoped => {
            Ok(LogicSet::ScopedC(scoped))
        }
        PureLogic::Equivalent => Ok(pure),
        PureLogic::Absent if target.scoped_c => Ok(LogicSet::ScopedC(scoped)),
        PureLogic::Absent => Err(LogicSetRefusal::NoUsableSet {
            interaction: interaction.name.clone(),
        }),
    }
}

/// Checks a loaded unit against its declaration. A target must call this
/// before compiling a unit it selected.
pub fn verify_unit(
    interaction: &InteractionDecl,
    scoped: &ScopedLogicDecl,
    bytes: &[u8],
) -> Result<(), LogicSetRefusal> {
    let found: String = Sha256::digest(bytes)
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect();
    if found == scoped.sha256 {
        Ok(())
    } else {
        Err(LogicSetRefusal::UnitMismatch {
            interaction: interaction.name.clone(),
            unit: scoped.unit.clone(),
            expected: scoped.sha256.clone(),
            found,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::handoff::{admit_v4, admit_v7};
    use crate::{
        compile_d1_interactions, parse, parse_strict_gssh4_live, parse_strict_gssh7,
        parse_strict_gssh7_live, TransitionError,
    };

    const EMPTY: &str = "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855";

    fn scene(scoped: &str, sets: &str) -> String {
        format!(
            "@ontology app {{ @state {{ count: int = 0 session; }} \
             @cell root {{ id: \"root\"; @input amount {{ id: \"amount\"; text: \"1\"; \
             @iden {{ label: \"Amount\"; }} }} @button add {{ id: \"add\"; text: \"Add\"; }} }} \
             @interaction add {{ id: \"action.add\"; trigger: button.add.activate; class: D1; \
             state {{ read count: int; write count: int; }} input {{ amount: int from \"amount\"; }} \
             {scoped} {sets} }} }}"
        )
    }

    fn block(pure: &str) -> String {
        format!(
            "scoped c {{ unit: \"scoped/action_add.c\"; entry: \"goya_action_add\"; sha256: \"{EMPTY}\"; pure: {pure}; }}"
        )
    }

    const SET: &str = "set count = state.count + input.amount;";

    #[test]
    fn earlier_profiles_and_the_compatibility_parser_refuse_scoped_logic() {
        let source = scene(&block("equivalent"), SET);
        assert_eq!(admit_v4(&source).unwrap_err().code, "GY-E1026");
        assert_eq!(
            parse_strict_gssh4_live(&source).unwrap_err().code,
            "GY-E1026"
        );
        assert!(parse(&source).is_err());
        assert!(admit_v7(&source).is_ok());
        assert!(parse_strict_gssh7_live(&source).is_ok());
    }

    #[test]
    fn selection_follows_the_target() {
        let parsed = parse_strict_gssh7(&scene(&block("equivalent"), SET)).unwrap();
        let add = &parsed.scene.interactions[0];
        let linux = TargetLogic::for_platform("linux", Preference::Scoped).unwrap();
        let browser = TargetLogic::for_platform("browser", Preference::Scoped).unwrap();
        let pure_linux = TargetLogic::for_platform("linux", Preference::Pure).unwrap();
        assert!(matches!(select(add, linux), Ok(LogicSet::ScopedC(_))));
        assert!(matches!(select(add, browser), Ok(LogicSet::Pure(s)) if s.len() == 1));
        assert!(matches!(select(add, pure_linux), Ok(LogicSet::Pure(_))));
        // The pure set still compiles for D1 targets.
        assert_eq!(compile_d1_interactions(&parsed.scene).unwrap().len(), 1);

        let parsed = parse_strict_gssh7(&scene(&block("absent"), "")).unwrap();
        let add = &parsed.scene.interactions[0];
        assert!(matches!(select(add, linux), Ok(LogicSet::ScopedC(_))));
        assert!(matches!(select(add, pure_linux), Ok(LogicSet::ScopedC(_))));
        let refusal = select(add, browser).unwrap_err();
        assert_eq!(refusal.code(), "GY-E1028");
        // A D1-only consumer refuses the scene instead of running a no-op.
        assert_eq!(
            compile_d1_interactions(&parsed.scene).unwrap_err(),
            TransitionError::PureLogicAbsent
        );
        assert_eq!(TargetLogic::for_platform("amiga", Preference::Pure), None);
    }

    #[test]
    fn units_are_verified_by_digest() {
        let parsed = parse_strict_gssh7(&scene(&block("equivalent"), SET)).unwrap();
        let add = &parsed.scene.interactions[0];
        let scoped = add.scoped.as_ref().unwrap();
        assert!(verify_unit(add, scoped, b"").is_ok());
        assert_eq!(
            verify_unit(add, scoped, b"x").unwrap_err().code(),
            "GY-E1029"
        );
    }

    #[test]
    fn malformed_blocks_are_refused() {
        let cases = [
            (block("absent"), SET),
            (block("equivalent"), ""),
            (
                block("equivalent").replace("scoped/action_add.c", "../x.c"),
                SET,
            ),
            (
                block("equivalent").replace("scoped/action_add.c", "/abs.c"),
                SET,
            ),
            (
                block("equivalent").replace("scoped/action_add.c", "x.h"),
                SET,
            ),
            (block("equivalent").replace("goya_action_add", "9bad"), SET),
            (
                block("equivalent").replace(EMPTY, &EMPTY.to_uppercase()),
                SET,
            ),
            (block("equivalent").replace(EMPTY, "abc"), SET),
        ];
        for (scoped, sets) in cases {
            let error = parse_strict_gssh7(&scene(&scoped, sets)).unwrap_err();
            assert_eq!(error.code, "GY-E1027", "{scoped} {sets}: {error}");
        }
        let text =
            scene(&block("equivalent"), SET).replace("amount: int from", "amount: text from");
        assert_eq!(parse_strict_gssh7(&text).unwrap_err().code, "GY-E1027");
        // Fixed key order: anything else is a syntax error.
        let reordered = scene(
            &format!(
                "scoped c {{ entry: \"e\"; unit: \"a.c\"; sha256: \"{EMPTY}\"; pure: absent; }}"
            ),
            "",
        );
        assert_eq!(parse_strict_gssh7(&reordered).unwrap_err().code, "GY-E1000");
    }
}
