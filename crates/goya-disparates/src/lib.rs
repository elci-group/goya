//! GY-DISP-003 — translation orchestration for the Disparates programme.
//!
//! A thin, deterministic pipeline driver: the full extraction → assessment →
//! report flow as one API ([`Pipeline::run`]) and one CLI (`disparate run`).
//! The orchestrator adds no analysis policy of its own — the capability map is
//! passed through unchanged, extraction stays GY-DISP-001's, assessment stays
//! GY-COVERAGE/1's. Deterministic: identical inputs and map yield
//! byte-identical canonical output. Foreign code is never executed; no LLM
//! participates.

use goya_disparate_coverage::{CapabilityMap, DeficitReport};
use goya_fair::{FairDocument, RepresentabilityStatus};
use std::path::Path;

/// The C capability map, as data.
const C_MAP_JSON: &str = include_str!("../../goya-disparate-c/capability-map-c-v1.json");

/// Run failure modes, wrapping the underlying pipeline stages' errors.
#[derive(Debug)]
pub enum RunError {
    /// Extraction (GY-DISP-001) failed.
    Extraction(goya_disparate_electron::ExtractError),
    /// C extraction (`goya-disparate-c`, Vatican) failed.
    CExtraction(goya_disparate_c::ExtractError),
    /// Assessment or report derivation (GY-COVERAGE/1) failed.
    Assessment(String),
}

impl std::fmt::Display for RunError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Extraction(e) => write!(f, "extraction failed: {e}"),
            Self::CExtraction(e) => write!(f, "C extraction failed: {e}"),
            Self::Assessment(m) => write!(f, "assessment failed: {m}"),
        }
    }
}

impl std::error::Error for RunError {}

/// Output of one pipeline run, in pipeline order.
#[derive(Debug, Clone)]
pub struct RunOutput {
    /// Extracted FAIR document (pre-assessment), as produced by GY-DISP-001.
    pub fair: FairDocument,
    /// The same document after GY-COVERAGE/1 assessment.
    pub assessed: FairDocument,
    /// Derived capability-deficit report over the assessed document.
    pub deficit: DeficitReport,
    /// Elements that entered assessment as `extracted` and left with a
    /// classification (rule match, or the `NO_COVERAGE_RULE` fall-through).
    pub upgraded: usize,
    /// Elements that already carried a classification and were preserved
    /// unchanged (`upgraded + untouched` equals the element count).
    pub untouched: usize,
}

/// The Disparates pipeline: extraction → assessment → deficit reporting.
#[derive(Debug, Clone)]
pub struct Pipeline {
    map: CapabilityMap,
}

impl Pipeline {
    /// A pipeline over the default GY-COVERAGE/1 v1 capability map.
    pub fn default_map() -> Self {
        Self {
            map: goya_disparate_coverage::default_map(),
        }
    }

    /// A pipeline over a caller-supplied capability map. The map is data:
    /// assessment policy lives in the map, not in this driver.
    pub fn with_map(map: CapabilityMap) -> Self {
        Self { map }
    }

    /// A pipeline over the C capability map
    /// (`crates/goya-disparate-c/capability-map-c-v1.json`), which uses only
    /// registered reason codes and leaves every C construct without a
    /// registered mapping to `NO_COVERAGE_RULE`.
    pub fn c_map() -> Result<Self, String> {
        CapabilityMap::from_json(C_MAP_JSON).map(Self::with_map)
    }

    /// Run the full pipeline over the application rooted at `app_root`:
    /// extraction (GY-DISP-001), assessment (GY-COVERAGE/1), report
    /// derivation, in that order. Deterministic; foreign code is never
    /// executed.
    pub fn run(&self, app_root: &Path) -> Result<RunOutput, RunError> {
        let fair = goya_disparate_electron::extract_path(
            app_root,
            &app_root.display().to_string(),
            &goya_disparate_electron::material::Budgets::default(),
        )
        .map_err(RunError::Extraction)?;
        self.assess_document(fair)
    }

    /// The same pipeline over a C project: `goya-disparate-c` extraction,
    /// then GY-COVERAGE/1 assessment and report derivation, in that order.
    /// Clang is run as a parser only; foreign code is never executed.
    pub fn run_c(
        &self,
        app_root: &Path,
        options: &goya_disparate_c::Options,
    ) -> Result<RunOutput, RunError> {
        let fair = goya_disparate_c::extract(app_root, &app_root.display().to_string(), options)
            .map_err(RunError::CExtraction)?;
        self.assess_document(fair)
    }

    /// Assessment and report derivation over an already extracted document.
    fn assess_document(&self, fair: FairDocument) -> Result<RunOutput, RunError> {
        let assessment =
            goya_disparate_coverage::assess(&fair, &self.map).map_err(RunError::Assessment)?;
        let deficit = DeficitReport::derive(&assessment.document);
        // Counter bookkeeping is derived here, from pre-assessment statuses:
        // preserved classifications are `untouched`, everything that entered
        // assessment as `extracted` is `upgraded`. This keeps the exact
        // partition invariant even where the underlying counters overlap (the
        // `NO_COVERAGE_RULE` fall-through is both an upgrade and an
        // unmatched-element case).
        let untouched = fair
            .elements
            .iter()
            .filter(|e| e.representability.status != RepresentabilityStatus::Extracted)
            .count();
        let upgraded = fair.elements.len() - untouched;
        Ok(RunOutput {
            fair,
            assessed: assessment.document,
            deficit,
            upgraded,
            untouched,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;

    /// The existing extractor fixture app, referenced from this crate's
    /// manifest directory.
    fn fixture_app() -> PathBuf {
        Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../goya-disparate-electron/fixtures/sample-electron-app")
    }

    fn canonical_triple(output: &RunOutput) -> String {
        format!(
            "{}{}{}",
            output.fair.canonical_json(),
            output.assessed.canonical_json(),
            output.deficit.canonical_json()
        )
    }

    #[test]
    fn end_to_end_run_over_fixture() {
        let output = Pipeline::default_map().run(&fixture_app()).expect("run succeeds");
        assert_eq!(output.fair.validate(), Ok(()));
        assert_eq!(output.assessed.validate(), Ok(()));
        assert_eq!(output.deficit.elements, output.fair.elements.len());
        assert_eq!(output.deficit.contract, goya_disparate_coverage::COVERAGE_CONTRACT);
    }

    #[test]
    fn totals_sum_to_element_count() {
        let output = Pipeline::default_map().run(&fixture_app()).unwrap();
        let summed: usize = output.deficit.totals.values().sum();
        assert_eq!(summed, output.deficit.elements);
        assert_eq!(summed, output.fair.elements.len());
        assert_eq!(summed, output.assessed.elements.len());
    }

    #[test]
    fn upgraded_plus_untouched_equals_element_count() {
        let output = Pipeline::default_map().run(&fixture_app()).unwrap();
        assert_eq!(
            output.upgraded + output.untouched,
            output.fair.elements.len()
        );
    }

    #[test]
    fn run_is_deterministic() {
        let a = Pipeline::default_map().run(&fixture_app()).unwrap();
        let b = Pipeline::default_map().run(&fixture_app()).unwrap();
        assert_eq!(canonical_triple(&a), canonical_triple(&b));
    }

    #[test]
    fn custom_map_round_trips_through_json() {
        let json = serde_json::to_string(&goya_disparate_coverage::default_map())
            .expect("map serialises");
        let map = CapabilityMap::from_json(&json).expect("map round-trips");
        let output = Pipeline::with_map(map).run(&fixture_app()).unwrap();
        assert_eq!(output.fair.validate(), Ok(()));
        assert_eq!(output.assessed.validate(), Ok(()));
        assert_eq!(
            output.upgraded + output.untouched,
            output.fair.elements.len()
        );
    }

    #[test]
    fn missing_manifest_is_reported_as_extraction_error() {
        let empty = std::env::temp_dir().join(format!(
            "goya-disparates-empty-{}",
            std::process::id()
        ));
        std::fs::create_dir_all(&empty).unwrap();
        let err = Pipeline::default_map().run(&empty).expect_err("must fail");
        std::fs::remove_dir(&empty).ok();
        assert!(matches!(err, RunError::Extraction(_)));
        let displayed = err.to_string();
        assert!(displayed.starts_with("extraction failed:"), "{displayed}");
    }

    /// The C path, when clang 18 is present (the extractor's AST handling
    /// and golden file are pinned to it).
    fn clang_18() -> bool {
        match goya_disparate_c::probe_clang(Path::new("clang")) {
            Ok((v, _)) if v.starts_with("18.") => true,
            other => {
                eprintln!("SKIP: clang 18 not available ({other:?})");
                false
            }
        }
    }

    fn c_counter() -> RunOutput {
        let root = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../fixtures/disparates/c-raylib-counter/app");
        let options = goya_disparate_c::Options {
            flags: goya_disparate_c::Flags::parse(&["-isystem", "../../c-sysroot"]).unwrap(),
            ..Default::default()
        };
        Pipeline::c_map()
            .expect("C map validates")
            .run_c(&root, &options)
            .expect("run succeeds")
    }

    #[test]
    fn c_map_uses_only_registered_codes() {
        let map = goya_disparate_coverage::CapabilityMap::from_json(C_MAP_JSON).expect("validates");
        assert!(map
            .rules
            .iter()
            .all(|r| r.reason.as_deref().is_some_and(goya_fair::is_registered)));
    }

    #[test]
    fn c_environment_calls_are_goya_deficits() {
        if !clang_18() {
            return;
        }
        let root = std::env::temp_dir().join(format!("vatican-environment-{}", std::process::id()));
        std::fs::create_dir_all(&root).unwrap();
        std::fs::write(root.join("main.c"),
            "#include <stdlib.h>\n#include <dlfcn.h>\nvoid f(void) { (void)getenv(\"VATICAN_TEST\"); (void)dlopen(\"never-loaded.so\", RTLD_LAZY); }\n").unwrap();
        let output = Pipeline::c_map().unwrap()
            .run_c(&root, &goya_disparate_c::Options::default()).unwrap();
        let calls: Vec<_> = output.assessed.elements.iter()
            .filter(|e| e.kind == goya_fair::ElementKind::OsApiCall).collect();
        assert_eq!(calls.len(), 2);
        for call in calls {
            assert_eq!(call.representability.status, RepresentabilityStatus::Unrepresentable);
            let code = call.representability.reason.as_deref().unwrap();
            assert_eq!(code, "NO_GOYA_CAPABILITY_PROCESS_ENVIRONMENT");
            assert_eq!(goya_disparate_coverage::category_of(code), "goya-capability-deficit");
            assert_eq!(goya_disparate_coverage::blocking_side_of(code), "goya-side");
        }
        assert_eq!(output.assessed.validate(), Ok(()));
        std::fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn c_run_over_counter_fixture() {
        if !clang_18() {
            return;
        }
        let output = c_counter();
        assert_eq!(output.assessed.validate(), Ok(()));
        assert_eq!(
            output.upgraded + output.untouched,
            output.fair.elements.len()
        );
        let status = |id: &str| {
            let e = output
                .assessed
                .elements
                .iter()
                .find(|e| e.id == id)
                .unwrap();
            (
                e.representability.status,
                e.representability.reason.clone().unwrap_or_default(),
            )
        };
        assert_eq!(
            status("main.c#component.0001"),
            (
                RepresentabilityStatus::Representable,
                "MAPPED_TO_SCENE_DECLARATION".into()
            )
        );
        assert_eq!(
            status("main.c#window_lifecycle.0001"),
            (
                RepresentabilityStatus::Representable,
                "MAPPED_TO_NATIVE_WINDOW_HOST".into()
            )
        );
        // `static int count` widens to scene state (owner decision D20).
        assert_eq!(
            status("main.c#state_store.0001"),
            (
                RepresentabilityStatus::Representable,
                "MAPPED_TO_SCENE_STATE".into()
            )
        );
        // `add` is D1-shaped; `main` holds the frame loop and has no rule.
        assert_eq!(
            status("main.c#logic_unit.0001"),
            (
                RepresentabilityStatus::Representable,
                "MAPPED_TO_ACTION_DECLARATION".into()
            )
        );
        assert_eq!(
            status("main.c#logic_unit.0002"),
            (
                RepresentabilityStatus::Undetermined,
                "NO_COVERAGE_RULE".into()
            )
        );
        // Extractor classifications are preserved, never re-decided.
        assert_eq!(
            status("main.c#unknown.0001"),
            (RepresentabilityStatus::Undetermined, "NO_FAIR_KIND".into())
        );
    }

    #[test]
    fn c_run_is_deterministic() {
        if !clang_18() {
            return;
        }
        assert_eq!(
            canonical_triple(&c_counter()),
            canonical_triple(&c_counter())
        );
    }
}
