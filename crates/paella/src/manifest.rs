//! `paella.toml`, the versioned project manifest (schema `paella-manifest/1`,
//! `schemas/manifest-1.schema.json`).

use serde::{Deserialize, Serialize};
use std::fs;
use std::path::{Path, PathBuf};

pub const MANIFEST_SCHEMA: &str = "paella-manifest/1";
pub const MANIFEST_FILE: &str = "paella.toml";
pub const IDENTITY_LOCK: &str = "paella-identity.lock";
pub const PS4_ABI: &str = "x86_64-pc-freebsd12-elf";
pub const STATIC_PROFILE: &str = "pollo-static/1";

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Manifest {
    pub schema: String,
    pub app: App,
    pub source: Source,
    #[serde(default)]
    pub runtime: Option<Runtime>,
    pub target: Targets,
    #[serde(default)]
    pub assets: Assets,
    #[serde(default)]
    pub budgets: Budgets,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct App {
    pub name: String,
    pub package_name: String,
    pub title_id: String,
    pub content_id: String,
    pub version: String,
    pub category: String,
    pub author: String,
    pub license: String,
    pub icon: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum SourceKind {
    /// A Goya scene, compiled to a Pollo bundle.
    Gscene,
    /// Paella's own native control program: a toolchain reference, not a
    /// Goya application.
    NativeControl,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Source {
    pub kind: SourceKind,
    pub entry: String,
    #[serde(default)]
    pub revision: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Runtime {
    pub pollo: String,
    pub profile: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Targets {
    pub ps4: Option<Ps4Target>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Ps4Target {
    pub abi: String,
    /// Intended firmware; `unknown` is allowed for experimental builds.
    pub firmware: String,
    /// Intended homebrew loader or environment; `unknown` allowed.
    pub loader: String,
    /// Program authority ID passed to create-fself.
    pub paid: String,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Assets {
    #[serde(default)]
    pub font: Option<PinnedFile>,
    /// Extra files copied to `assets/` in the package, relative to the
    /// manifest's directory.
    #[serde(default)]
    pub files: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PinnedFile {
    pub path: String,
    pub sha256: String,
    pub license: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Budgets {
    #[serde(default = "default_pkg_budget")]
    pub max_package_bytes: u64,
    #[serde(default = "default_bundle_budget")]
    pub max_bundle_bytes: u64,
    /// Exceeding a hard budget fails the build; a soft one is reported.
    #[serde(default = "yes")]
    pub hard: bool,
}

impl Default for Budgets {
    fn default() -> Self {
        Budgets {
            max_package_bytes: default_pkg_budget(),
            max_bundle_bytes: default_bundle_budget(),
            hard: true,
        }
    }
}

fn default_pkg_budget() -> u64 {
    256 << 20
}
fn default_bundle_budget() -> u64 {
    64 << 20
}
fn yes() -> bool {
    true
}

/// A problem with one named manifest field.
#[derive(Debug, Clone, PartialEq)]
pub struct FieldError {
    pub field: String,
    pub observed: String,
    pub expected: String,
}

pub struct Loaded {
    pub manifest: Manifest,
    pub path: PathBuf,
    pub dir: PathBuf,
    pub sha256: String,
}

/// Read and parse `paella.toml` from `app` (a directory or the manifest
/// itself). Errors are messages for PAELLA-CONFIG.
pub fn load(app: &Path) -> Result<Loaded, String> {
    let path = if app.is_dir() {
        app.join(MANIFEST_FILE)
    } else {
        app.to_path_buf()
    };
    let bytes = fs::read(&path).map_err(|e| format!("{}: {e}", path.display()))?;
    if bytes.len() > 1 << 20 {
        return Err(format!(
            "{} is {} bytes; manifests are limited to 1 MiB",
            path.display(),
            bytes.len()
        ));
    }
    let text =
        std::str::from_utf8(&bytes).map_err(|_| format!("{} is not UTF-8", path.display()))?;
    let manifest: Manifest =
        toml::from_str(text).map_err(|e| format!("{}: {e}", path.display()))?;
    let path = path
        .canonicalize()
        .map_err(|e| format!("{}: {e}", path.display()))?;
    let dir = path.parent().expect("a file has a parent").to_path_buf();
    Ok(Loaded {
        manifest,
        path,
        dir,
        sha256: crate::util::sha256_bytes(&bytes),
    })
}

fn is_upper_alnum(s: &str) -> bool {
    s.chars()
        .all(|c| c.is_ascii_uppercase() || c.is_ascii_digit())
}

/// Validate every field that the PS4 tools or Paella constrain. Returns all
/// field errors, not just the first.
pub fn validate(m: &Manifest) -> Vec<FieldError> {
    let mut errs = Vec::new();
    let mut bad = |field: &str, observed: &str, expected: &str| {
        errs.push(FieldError {
            field: field.into(),
            observed: observed.into(),
            expected: expected.into(),
        })
    };
    if m.schema != MANIFEST_SCHEMA {
        bad("schema", &m.schema, MANIFEST_SCHEMA);
    }
    let a = &m.app;
    if a.name.trim().is_empty() || a.name.len() > 127 || a.name.chars().any(char::is_control) {
        bad(
            "app.name",
            &a.name,
            "1-127 bytes of printable UTF-8 (SFO TITLE max 128 with NUL)",
        );
    }
    if a.package_name.is_empty()
        || a.package_name.len() > 40
        || !a
            .package_name
            .chars()
            .all(|c| c.is_ascii_uppercase() || c.is_ascii_digit() || c == '-')
        || a.package_name.starts_with('-')
    {
        bad(
            "app.package_name",
            &a.package_name,
            "1-40 characters of [A-Z0-9-], not starting with '-'",
        );
    }
    let tid_ok = a.title_id.len() == 9
        && a.title_id[..4].chars().all(|c| c.is_ascii_uppercase())
        && a.title_id[4..].chars().all(|c| c.is_ascii_digit());
    if !tid_ok {
        bad(
            "app.title_id",
            &a.title_id,
            "four uppercase letters and five digits, e.g. ABCD12345",
        );
    }
    // XXYYYY-TITLEID_00-LABEL (36 characters): 2 letters + 4 digits, the
    // title ID, `_00`, and a 16-character [A-Z0-9] label.
    let cid = &a.content_id;
    let cid_ok = cid.len() == 36
        && cid.is_ascii()
        && cid[..2].chars().all(|c| c.is_ascii_uppercase())
        && cid[2..6].chars().all(|c| c.is_ascii_digit())
        && &cid[6..7] == "-"
        && &cid[16..20] == "_00-"
        && is_upper_alnum(&cid[20..]);
    if !cid_ok {
        bad("app.content_id", cid, "XXYYYY-<TITLE_ID>_00-<16 chars A-Z0-9>, 36 characters (e.g. IV0000-ABCD12345_00-ABCDEFGHIJKLMNOP)");
    } else if cid[7..16] != a.title_id {
        bad(
            "app.content_id",
            cid,
            &format!(
                "title part `{}` to equal app.title_id `{}`",
                &cid[7..16],
                a.title_id
            ),
        );
    }
    let v = &a.version;
    if !(v.len() == 5
        && v[..2].chars().all(|c| c.is_ascii_digit())
        && &v[2..3] == "."
        && v[3..].chars().all(|c| c.is_ascii_digit()))
    {
        bad("app.version", v, "NN.NN (SFO APP_VER/VERSION), e.g. 01.00");
    }
    if a.category != "gd" {
        bad(
            "app.category",
            &a.category,
            "gd (application); other categories are not supported by this backend",
        );
    }
    if a.author.trim().is_empty() {
        bad("app.author", &a.author, "a non-empty author");
    }
    if a.license.trim().is_empty() {
        bad("app.license", &a.license, "a non-empty license name");
    }
    if crate::util::safe_rel(&a.icon).is_err() {
        bad(
            "app.icon",
            &a.icon,
            "a relative path inside the app directory",
        );
    }
    if crate::util::safe_rel(&m.source.entry).is_err() {
        bad(
            "source.entry",
            &m.source.entry,
            "a relative path inside the app directory",
        );
    }
    match m.source.kind {
        SourceKind::Gscene => match &m.runtime {
            None => bad(
                "runtime",
                "absent",
                "[runtime] with pollo and profile for a gscene source",
            ),
            Some(r) => {
                if r.pollo != crate::POLLO_VERSION {
                    bad("runtime.pollo", &r.pollo, crate::POLLO_VERSION);
                }
                if r.profile != STATIC_PROFILE {
                    bad(
                        "runtime.profile",
                        &r.profile,
                        &format!("{STATIC_PROFILE} (the only profile this Pollo implements)"),
                    );
                }
            }
        },
        SourceKind::NativeControl => {
            if m.runtime.is_some() {
                bad(
                    "runtime",
                    "present",
                    "no [runtime] for a native-control source",
                );
            }
        }
    }
    if m.source.kind == SourceKind::Gscene {
        match &m.assets.font {
            None => bad(
                "assets.font",
                "absent",
                "a pinned font (path, sha256, license) for host text rasterization",
            ),
            Some(f) => {
                if f.sha256.len() != 64 || !f.sha256.chars().all(|c| c.is_ascii_hexdigit()) {
                    bad("assets.font.sha256", &f.sha256, "64 hex digits");
                }
                if f.license.trim().is_empty() {
                    bad("assets.font.license", &f.license, "the font's license");
                }
            }
        }
    }
    for (i, f) in m.assets.files.iter().enumerate() {
        if crate::util::safe_rel(f).is_err() {
            bad(
                &format!("assets.files[{i}]"),
                f,
                "a relative path inside the app directory",
            );
        }
    }
    if let Some(p) = &m.target.ps4 {
        if p.abi != PS4_ABI {
            bad("target.ps4.abi", &p.abi, PS4_ABI);
        }
        let paid_ok = p.paid.len() == 18
            && p.paid.starts_with("0x")
            && p.paid[2..].chars().all(|c| c.is_ascii_hexdigit());
        if !paid_ok {
            bad("target.ps4.paid", &p.paid, "0x followed by 16 hex digits");
        }
        for (field, val) in [
            ("target.ps4.firmware", &p.firmware),
            ("target.ps4.loader", &p.loader),
        ] {
            if val.trim().is_empty() {
                bad(field, val, "a value, or `unknown`");
            }
        }
    }
    if m.budgets.max_package_bytes == 0 || m.budgets.max_bundle_bytes == 0 {
        bad("budgets", "0", "positive byte budgets");
    }
    errs
}

/// The persistent identity a project has published under.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct IdentityLock {
    pub schema: String,
    pub content_id: String,
    pub title_id: String,
    pub first_build_id: String,
    pub recorded_at: String,
}

pub fn read_identity(dir: &Path) -> Result<Option<IdentityLock>, String> {
    let p = dir.join(IDENTITY_LOCK);
    match fs::read_to_string(&p) {
        Ok(s) => toml::from_str(&s)
            .map(Some)
            .map_err(|e| format!("{}: {e}", p.display())),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(None),
        Err(e) => Err(format!("{}: {e}", p.display())),
    }
}

pub fn write_identity(dir: &Path, lock: &IdentityLock) -> Result<(), String> {
    let p = dir.join(IDENTITY_LOCK);
    let text = format!(
        "# Written by paella on first publication. Identity changes need\n# `paella build --migrate-identity`; never edit this to dodge the check.\n{}",
        toml::to_string(lock).map_err(|e| e.to_string())?
    );
    crate::util::write_atomic(&p, text.as_bytes()).map_err(|e| format!("{}: {e}", p.display()))
}

/// Title IDs used by the admitted toolchain's samples, which a project may
/// not reuse.
pub fn sample_title_ids(toolchain_root: &Path) -> Vec<String> {
    let mut ids = Vec::new();
    let Ok(rd) = fs::read_dir(toolchain_root.join("samples")) else {
        return ids;
    };
    for e in rd.flatten() {
        if let Ok(mk) = fs::read_to_string(e.path().join("Makefile")) {
            for line in mk.lines() {
                let l = line.trim();
                if let Some(rest) = l.strip_prefix("TITLE_ID") {
                    if let Some(v) = rest.split(":=").nth(1) {
                        ids.push(v.trim().to_string());
                    }
                }
            }
        }
    }
    ids.sort();
    ids.dedup();
    ids
}

#[cfg(test)]
mod tests {
    use super::*;

    pub fn sample() -> Manifest {
        toml::from_str(
            r#"
schema = "paella-manifest/1"
[app]
name = "Paella Minimal"
package_name = "PAELLA-MINIMAL"
title_id = "PAEL00001"
content_id = "IV0000-PAEL00001_00-PAELLAMINIMAL000"
version = "01.00"
category = "gd"
author = "Goya project"
license = "MIT OR Apache-2.0"
icon = "icon0.png"
[source]
kind = "gscene"
entry = "app.gscene"
[runtime]
pollo = "0.1.0"
profile = "pollo-static/1"
[target.ps4]
abi = "x86_64-pc-freebsd12-elf"
firmware = "unknown"
loader = "unknown"
paid = "0x3800000000000011"
[assets.font]
path = "/usr/share/fonts/truetype/dejavu/DejaVuSans.ttf"
sha256 = "0000000000000000000000000000000000000000000000000000000000000000"
license = "Bitstream Vera"
"#,
        )
        .unwrap()
    }

    #[test]
    fn sample_manifest_is_valid() {
        assert_eq!(validate(&sample()), vec![]);
    }

    #[test]
    fn identity_rules() {
        let mut m = sample();
        m.app.content_id = "IV0000-ABCD12345_00-PAELLAMINIMAL000".into();
        let e = validate(&m);
        assert_eq!(e.len(), 1);
        assert_eq!(e[0].field, "app.content_id");
        for bad in [
            "IV0000-PAEL00001_00-short",
            "iv0000-PAEL00001_00-PAELLAMINIMAL000",
            "IV0000-PAEL00001_01-PAELLAMINIMAL000",
        ] {
            let mut m = sample();
            m.app.content_id = bad.into();
            assert!(
                validate(&m).iter().any(|e| e.field == "app.content_id"),
                "{bad}"
            );
        }
        let mut m = sample();
        m.app.title_id = "PAEL0001".into();
        assert!(validate(&m).iter().any(|e| e.field == "app.title_id"));
        let mut m = sample();
        m.app.version = "1.00".into();
        assert!(validate(&m).iter().any(|e| e.field == "app.version"));
    }

    #[test]
    fn unknown_fields_are_refused() {
        let text = toml::to_string(&sample())
            .unwrap()
            .replace("[app]", "[app]\nsurprise = 1");
        assert!(toml::from_str::<Manifest>(&text).is_err());
    }

    #[test]
    fn unsafe_paths_are_refused() {
        let mut m = sample();
        m.app.icon = "../../etc/passwd".into();
        m.assets.files = vec!["/etc/shadow".into()];
        let fields: Vec<_> = validate(&m).into_iter().map(|e| e.field).collect();
        assert!(fields.contains(&"app.icon".to_string()));
        assert!(fields.contains(&"assets.files[0]".to_string()));
    }
}
