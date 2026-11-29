//! Phase 01 static APK evidence. Never executes application code.
pub mod android;
pub mod layout;
use serde::Serialize;
use sha2::{Digest, Sha256};
use std::{
    collections::BTreeSet,
    io::{Cursor, Read},
};

pub type Result<T> = std::result::Result<T, String>;
pub const PROFILE: &str = "INJERTO-APK/1";

#[derive(Clone, Debug, Serialize)]
pub struct Limits {
    pub max_apks: usize,
    pub max_archive_bytes: usize,
    pub max_entries: usize,
    pub max_entry_bytes: usize,
    pub max_total_bytes: usize,
}
impl Default for Limits {
    fn default() -> Self {
        Self {
            max_apks: 32,
            max_archive_bytes: 128 * 1024 * 1024,
            max_entries: 20000,
            max_entry_bytes: 64 * 1024 * 1024,
            max_total_bytes: 256 * 1024 * 1024,
        }
    }
}
#[derive(Debug, Serialize)]
pub struct Entry {
    pub path: String,
    pub kind: &'static str,
    pub size: usize,
    pub sha256: String,
    pub artifact: String,
    pub dex: Option<android::Dex>,
}
#[derive(Debug, Serialize)]
pub struct Apk {
    pub sha256: String,
    pub size: usize,
    pub manifest: android::Manifest,
    pub entries: Vec<Entry>,
}
#[derive(Debug, Serialize)]
pub struct Report {
    pub schema: &'static str,
    pub profile: &'static str,
    pub tool_version: &'static str,
    pub compatibility: &'static str,
    pub limits: Limits,
    pub apks: Vec<Apk>,
    pub external_types: BTreeSet<String>,
    pub native_libraries: BTreeSet<String>,
    pub unresolved: Vec<String>,
}
pub struct Analysis {
    pub report: Report,
    pub artifacts: Vec<(String, Vec<u8>)>,
}
pub fn hash(bytes: &[u8]) -> String {
    format!("{:x}", Sha256::digest(bytes))
}

// Check ordinary EOCD before ZipArchive allocates its central-directory index.
// ZIP64 is deliberately outside this bounded mobile-APK profile.
fn preflight(bytes: &[u8], budget: usize) -> Result<()> {
    let start = bytes.len().saturating_sub(65557);
    let eocd = (start..bytes.len().saturating_sub(21))
        .rev()
        .find(|&p| {
            bytes.get(p..p + 4) == Some(b"PK\x05\x06")
                && p + 22 + u16::from_le_bytes([bytes[p + 20], bytes[p + 21]]) as usize
                    == bytes.len()
        })
        .ok_or("INJ-E102: missing ordinary ZIP end record")?;
    let read = |off| u16::from_le_bytes([bytes[eocd + off], bytes[eocd + off + 1]]) as usize;
    let count = read(10);
    if count == 65535 || count > budget || read(4) != 0 || read(6) != 0 || read(8) != count {
        return Err("INJ-E100: ZIP64, multi-disk archive or entry count budget".into());
    }
    Ok(())
}

fn safe_name(raw: &[u8], directory: bool) -> Result<String> {
    let s = std::str::from_utf8(raw).map_err(|_| "INJ-E101: non-UTF8 ZIP name")?;
    let name = if directory {
        s.strip_suffix('/').unwrap_or(s)
    } else {
        s
    };
    if name.is_empty()
        || name.len() > 1024
        || name.contains(['\\', ':'])
        || name.chars().any(|c| c.is_control() || !c.is_ascii())
        || name
            .split('/')
            .any(|p| p.is_empty() || p == "." || p == ".." || p.ends_with([' ', '.']))
    {
        return Err(format!("INJ-E101: unsafe archive path {s:?}"));
    }
    Ok(name.into())
}
fn kind(p: &str) -> &'static str {
    if p == "AndroidManifest.xml" {
        "manifest"
    } else if p.ends_with(".dex") {
        "dex"
    } else if p == "resources.arsc" {
        "resource_table"
    } else if p.starts_with("res/") {
        "resource"
    } else if p.starts_with("assets/") {
        "asset"
    } else if p.starts_with("lib/") && p.ends_with(".so") {
        "native_library"
    } else if p.starts_with("META-INF/") {
        "metadata"
    } else {
        "other"
    }
}

/// Input order does not affect the report: APKs and entries are canonically sorted.
/// Budgets apply to the entire supplied set; raw artifacts retain exact input bytes.
pub fn analyse(inputs: &[Vec<u8>], limits: Limits) -> Result<Analysis> {
    if inputs.is_empty() || inputs.len() > limits.max_apks {
        return Err("INJ-E100: APK count budget".into());
    }
    let mut ordered: Vec<_> = inputs.iter().collect();
    ordered.sort_by_cached_key(|b| hash(b));
    let mut artifacts = Vec::new();
    let mut apks = Vec::new();
    let mut total = 0usize;
    let mut count = 0usize;
    let mut compressed = 0usize;
    for (apk_index, bytes) in ordered.into_iter().enumerate() {
        compressed = compressed
            .checked_add(bytes.len())
            .ok_or("INJ-E100: size overflow")?;
        if compressed > limits.max_archive_bytes {
            return Err("INJ-E100: archive byte budget".into());
        }
        preflight(bytes, limits.max_entries.saturating_sub(count))?;
        let mut zip =
            zip::ZipArchive::new(Cursor::new(bytes)).map_err(|e| format!("INJ-E102: ZIP: {e}"))?;
        count = count
            .checked_add(zip.len())
            .ok_or("INJ-E100: entry overflow")?;
        if count > limits.max_entries {
            return Err("INJ-E100: entry count budget".into());
        }
        let mut names = BTreeSet::new();
        let mut indices = Vec::new();
        for i in 0..zip.len() {
            let f = zip
                .by_index(i)
                .map_err(|e| format!("INJ-E102: ZIP entry: {e}"))?;
            let name = safe_name(f.name_raw(), f.is_dir())?;
            if !names.insert(name.to_ascii_lowercase()) {
                return Err("INJ-E101: duplicate or case-colliding path".into());
            }
            if f.encrypted() {
                return Err("INJ-E102: encrypted ZIP entry".into());
            }
            let mode = f.unix_mode().unwrap_or(0) & 0o170000;
            if mode != 0 && mode != 0o100000 && mode != 0o040000 {
                return Err("INJ-E101: symlink or special ZIP entry".into());
            }
            if f.size() > limits.max_entry_bytes as u64 {
                return Err("INJ-E100: entry byte budget".into());
            }
            if f.is_dir() && f.size() != 0 {
                return Err("INJ-E101: directory has payload".into());
            }
            if !f.is_dir() {
                indices.push((name, i));
            }
        }
        indices.sort();
        let mut entries = Vec::new();
        let mut manifest = None;
        for (entry_index, (path, index)) in indices.into_iter().enumerate() {
            let mut f = zip.by_index(index).map_err(|e| format!("INJ-E102: {e}"))?;
            let remaining = limits
                .max_total_bytes
                .checked_sub(total)
                .ok_or("INJ-E100: total byte budget")?;
            let cap = remaining.min(limits.max_entry_bytes);
            if f.size() > cap as u64 {
                return Err("INJ-E100: total byte budget".into());
            }
            let mut data = Vec::new();
            (&mut f)
                .take(cap as u64 + 1)
                .read_to_end(&mut data)
                .map_err(|e| format!("INJ-E102: {path}: {e}"))?;
            if data.len() > cap || data.len() as u64 != f.size() {
                return Err("INJ-E100: inflated size mismatch or budget".into());
            }
            total += data.len();
            let category = kind(&path);
            if category == "manifest" {
                manifest = Some(android::manifest(&data).map_err(|e| format!("INJ-E103: {e}"))?);
            }
            let dex = if category == "dex" {
                Some(android::dex(&data).map_err(|e| format!("INJ-E104: {path}: {e}"))?)
            } else {
                None
            };
            let artifact = format!("apk-{apk_index:03}-entry-{entry_index:05}.bin");
            entries.push(Entry {
                path,
                kind: category,
                size: data.len(),
                sha256: hash(&data),
                artifact: artifact.clone(),
                dex,
            });
            artifacts.push((artifact, data));
        }
        apks.push(Apk {
            sha256: hash(bytes),
            size: bytes.len(),
            manifest: manifest.ok_or("INJ-E103: missing AndroidManifest.xml")?,
            entries,
        });
    }
    let base = apks
        .iter()
        .find(|a| a.manifest.split.is_none())
        .ok_or("INJ-E105: supply a base APK")?;
    let mut splits = BTreeSet::new();
    for a in &apks {
        if a.manifest.package != base.manifest.package
            || a.manifest.version_code != base.manifest.version_code
            || a.manifest.version_code_major != base.manifest.version_code_major
        {
            return Err("INJ-E105: inconsistent package/version across APKs".into());
        }
        if !splits.insert(a.manifest.split.clone()) {
            return Err("INJ-E105: duplicate base or split".into());
        }
    }
    let mut defined = BTreeSet::new();
    let mut external_types = BTreeSet::new();
    let mut native_libraries = BTreeSet::new();
    for a in &apks {
        for e in &a.entries {
            if let Some(d) = &e.dex {
                defined.extend(d.defined_types.iter().cloned());
                external_types.extend(d.referenced_types.iter().cloned());
            }
            if e.kind == "native_library" {
                native_libraries.insert(e.path.clone());
            }
        }
    }
    external_types.retain(|t| {
        let component = t.trim_start_matches('[');
        component.starts_with('L') && !defined.contains(component)
    });
    let mut unresolved=vec![
        "Analysis alone does not establish executable logic, scene reconstruction, a compatibility class or certification.".into(),
        "APK signatures, signing identity agreement, DEX checksums and bytecode semantics are not verified.".into(),
        "External type references are evidence, not resolved Maven/Gradle dependencies or an SBOM.".into(),
        "Resource table values, dynamic loading/reflection, JNI dependencies and runtime capabilities remain unresolved.".into(),
        "Split completeness is not established; supply the complete authorised APK set.".into(),
    ];
    for a in &apks {
        for required in &a.manifest.uses_splits {
            if !splits.contains(&Some(required.clone())) {
                unresolved.push(format!("Missing declared split: {required}"));
            }
        }
    }
    unresolved.sort();
    unresolved.dedup();
    Ok(Analysis {
        report: Report {
            schema: "INJERTO-ANALYSIS/1",
            profile: PROFILE,
            tool_version: env!("CARGO_PKG_VERSION"),
            compatibility: "not_assessed",
            limits,
            apks,
            external_types,
            native_libraries,
            unresolved,
        },
        artifacts,
    })
}
