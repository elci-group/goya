//! Toolchain admission (PAELLA-001 §4). A toolchain is a *profile* naming
//! local paths, checked against *pins* compiled into Paella. Nothing is
//! downloaded here: a missing or mismatched file is a PAELLA-TOOLCHAIN
//! failure that names the file.

use crate::exec::{self, Cmd};
use crate::util::{sha256_bytes, sha256_file};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::fs;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::time::Duration;

pub const PROFILE_SCHEMA: &str = "paella-toolchain/1";
pub const PINS: &[(&str, &str)] = &[(
    "openorbis-v0.5.4",
    include_str!("../pins/openorbis-v0.5.4.toml"),
)];

#[derive(Debug, Clone, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Pins {
    pub schema: String,
    pub id: String,
    pub release: String,
    pub archive: String,
    pub archive_sha256: String,
    pub source: String,
    pub archive_root: String,
    pub license: String,
    pub clang_major: u32,
    pub lld_major: u32,
    pub target: String,
    pub files: BTreeMap<String, String>,
}

pub fn pins(id: &str) -> Result<Pins, String> {
    let (_, text) = PINS.iter().find(|(k, _)| *k == id).ok_or_else(|| {
        format!(
            "no pins named `{id}`; this Paella admits: {}",
            PINS.iter().map(|p| p.0).collect::<Vec<_>>().join(", ")
        )
    })?;
    toml::from_str(text).map_err(|e| format!("embedded pins {id}: {e}"))
}

/// Where the admitted tools live on this host.
#[derive(Debug, Clone, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Profile {
    pub schema: String,
    pub pins: String,
    pub openorbis_root: PathBuf,
    pub clang: PathBuf,
    pub clangxx: PathBuf,
    pub ld_lld: PathBuf,
    /// OpenSSL 1.1 for PkgTool.Core, whose bundled .NET Core 3.0 runtime
    /// cannot load OpenSSL 3. Given to PkgTool only, via LD_LIBRARY_PATH.
    pub openssl11_lib_dir: PathBuf,
}

/// Where the profile came from, for the report.
#[derive(Debug, Clone, Serialize)]
pub struct ProfileSource {
    pub path: Option<String>,
    pub how: String,
}

pub fn default_profile_path() -> Option<PathBuf> {
    let base = std::env::var_os("XDG_CONFIG_HOME")
        .map(PathBuf::from)
        .or_else(|| std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".config")))?;
    Some(base.join("paella").join("toolchain-ps4.toml"))
}

pub fn cache_dir() -> PathBuf {
    std::env::var_os("PAELLA_CACHE_DIR")
        .map(PathBuf::from)
        .or_else(|| std::env::var_os("XDG_CACHE_HOME").map(|p| PathBuf::from(p).join("paella")))
        .or_else(|| {
            std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".cache").join("paella"))
        })
        .unwrap_or_else(|| std::env::temp_dir().join("paella-cache"))
}

/// Resolve the profile: `--toolchain-profile`, then `$PAELLA_TOOLCHAIN_PROFILE`,
/// then the per-user default file. `$OO_PS4_TOOLCHAIN` alone is not enough:
/// it names no compiler, linker or OpenSSL 1.1, so it is reported, not guessed from.
pub fn resolve_profile(explicit: Option<&Path>) -> Result<(Profile, ProfileSource), Check> {
    let (path, how) = if let Some(p) = explicit {
        (p.to_path_buf(), "--toolchain-profile".to_string())
    } else if let Some(p) = std::env::var_os("PAELLA_TOOLCHAIN_PROFILE") {
        (PathBuf::from(p), "$PAELLA_TOOLCHAIN_PROFILE".to_string())
    } else if let Some(p) = default_profile_path().filter(|p| p.exists()) {
        (p, "per-user default".to_string())
    } else {
        let oo = std::env::var("OO_PS4_TOOLCHAIN").ok();
        return Err(Check::fail(
            "toolchain-profile",
            match &oo {
                Some(v) => format!("no Paella toolchain profile; OO_PS4_TOOLCHAIN={v} is set but names no clang, ld.lld or OpenSSL 1.1"),
                None => "no Paella toolchain profile and OO_PS4_TOOLCHAIN not set".to_string(),
            },
            format!("a `{PROFILE_SCHEMA}` profile at --toolchain-profile, $PAELLA_TOOLCHAIN_PROFILE or {}",
                default_profile_path().map(|p| p.display().to_string()).unwrap_or_else(|| "~/.config/paella/toolchain-ps4.toml".into())),
            "Install the pinned OpenOrbis release (crates/paella/docs/SETUP.md), write the profile, then run `paella doctor --target ps4`.",
        ));
    };
    let text = fs::read_to_string(&path).map_err(|e| {
        Check::fail(
            "toolchain-profile",
            format!("{}: {e}", path.display()),
            "a readable profile file",
            "Fix the path or permissions.",
        )
    })?;
    let p: Profile = toml::from_str(&text).map_err(|e| {
        Check::fail(
            "toolchain-profile",
            format!("{}: {e}", path.display()),
            format!("a valid `{PROFILE_SCHEMA}` profile"),
            "Correct the named field.",
        )
    })?;
    if p.schema != PROFILE_SCHEMA {
        return Err(Check::fail(
            "toolchain-profile",
            p.schema.clone(),
            PROFILE_SCHEMA,
            "Use the current profile schema.",
        ));
    }
    Ok((
        p,
        ProfileSource {
            path: Some(path.display().to_string()),
            how,
        },
    ))
}

/// One admission check, as reported by `doctor` and S01.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct Check {
    pub name: String,
    pub ok: bool,
    pub observed: String,
    pub expected: String,
    pub remediation: String,
}

impl Check {
    pub fn pass(name: &str, observed: impl Into<String>) -> Self {
        Check {
            name: name.into(),
            ok: true,
            observed: observed.into(),
            expected: String::new(),
            remediation: String::new(),
        }
    }
    pub fn fail(
        name: &str,
        observed: impl Into<String>,
        expected: impl Into<String>,
        remediation: impl Into<String>,
    ) -> Self {
        Check {
            name: name.into(),
            ok: false,
            observed: observed.into(),
            expected: expected.into(),
            remediation: remediation.into(),
        }
    }
}

/// An admitted toolchain: every path below passed its check.
#[derive(Debug, Clone, Serialize)]
pub struct Toolchain {
    pub pins: Pins,
    pub root: PathBuf,
    pub clang: PathBuf,
    pub clangxx: PathBuf,
    pub ld_lld: PathBuf,
    pub create_fself: PathBuf,
    pub create_gp4: PathBuf,
    pub pkgtool: PathBuf,
    pub readoelf: PathBuf,
    pub openssl11_lib_dir: PathBuf,
    pub clang_version: String,
    pub lld_version: String,
    /// SHA-256 over every file and version that decides the output.
    pub fingerprint: String,
    pub components: BTreeMap<String, String>,
    pub profile_source: ProfileSource,
}

impl Toolchain {
    /// Environment for create-fself, which reads the toolchain root.
    pub fn fself_env(&self, c: Cmd) -> Cmd {
        c.env("OO_PS4_TOOLCHAIN", self.root.as_os_str())
    }

    /// Environment for PkgTool.Core: invariant globalization (no ICU), the
    /// pinned OpenSSL 1.1, and a Paella-owned extraction directory so the
    /// single-file .NET bundle does not unpack into the user's home.
    pub fn pkgtool_env(&self, c: Cmd) -> Cmd {
        let base = cache_dir().join("dotnet-bundle");
        let _ = fs::create_dir_all(&base);
        c.env("DOTNET_SYSTEM_GLOBALIZATION_INVARIANT", "1")
            .env("DOTNET_BUNDLE_EXTRACT_BASE_DIR", base.as_os_str())
            .env("HOME", base.as_os_str())
            .env("DOTNET_CLI_TELEMETRY_OPTOUT", "1")
            .env("LD_LIBRARY_PATH", self.openssl11_lib_dir.as_os_str())
    }

    pub fn summary(&self) -> serde_json::Value {
        serde_json::json!({
            "pins": self.pins.id,
            "release": self.pins.release,
            "archive_sha256": self.pins.archive_sha256,
            "source": self.pins.source,
            "license": self.pins.license,
            "root": self.root.display().to_string(),
            "clang": self.clang.display().to_string(),
            "clang_version": self.clang_version,
            "ld_lld": self.ld_lld.display().to_string(),
            "lld_version": self.lld_version,
            "openssl11_lib_dir": self.openssl11_lib_dir.display().to_string(),
            "fingerprint": self.fingerprint,
            "components": self.components,
            "profile": self.profile_source,
        })
    }
}

fn elf_x86_64(path: &Path) -> Result<(), String> {
    let mut head = [0u8; 20];
    use std::io::Read;
    fs::File::open(path)
        .and_then(|mut f| f.read_exact(&mut head))
        .map_err(|e| format!("{}: {e}", path.display()))?;
    if &head[..4] != b"\x7fELF" {
        return Err(format!("{} is not an ELF executable", path.display()));
    }
    if head[4] != 2 || u16::from_le_bytes([head[18], head[19]]) != 62 {
        return Err(format!(
            "{} is not an x86-64 ELF64 executable",
            path.display()
        ));
    }
    Ok(())
}

fn executable(path: &Path) -> Result<(), String> {
    let meta = fs::metadata(path).map_err(|e| format!("{}: {e}", path.display()))?;
    if !meta.is_file() {
        return Err(format!("{} is not a file", path.display()));
    }
    if meta.permissions().mode() & 0o111 == 0 {
        return Err(format!(
            "{} is not executable (mode {:o})",
            path.display(),
            meta.permissions().mode() & 0o777
        ));
    }
    Ok(())
}

/// Run every admission check. Returns the toolchain only when all pass.
pub fn admit(
    profile: &Profile,
    source: ProfileSource,
    scratch: &Path,
) -> (Option<Toolchain>, Vec<Check>) {
    let mut checks = Vec::new();
    let mut components = BTreeMap::new();
    if std::env::consts::OS != "linux" || std::env::consts::ARCH != "x86_64" {
        checks.push(Check::fail("host", format!("{}/{}", std::env::consts::OS, std::env::consts::ARCH), "linux/x86_64",
            "Run Paella's PS4 backend on an x86-64 Linux host; the pinned tools are Linux x86-64 binaries."));
        return (None, checks);
    }
    checks.push(Check::pass("host", "linux/x86_64"));
    let pins = match pins(&profile.pins) {
        Ok(p) => p,
        Err(e) => {
            checks.push(Check::fail(
                "pins",
                e,
                "a pins id this Paella embeds",
                "Set `pins` in the profile to an admitted release.",
            ));
            return (None, checks);
        }
    };
    let root = &profile.openorbis_root;
    if !root.join("link.x").is_file()
        || !root.join("lib").is_dir()
        || !root.join("include").is_dir()
    {
        checks.push(Check::fail(
            "openorbis-root",
            format!("{} lacks link.x, lib/ or include/", root.display()),
            format!(
                "a complete OpenOrbis {} installation (the release archive, not a source checkout)",
                pins.release
            ),
            format!(
                "Unpack {} (sha256 {}) and point openorbis_root at its {} directory.",
                pins.archive, pins.archive_sha256, pins.archive_root
            ),
        ));
        return (None, checks);
    }
    checks.push(Check::pass("openorbis-root", root.display().to_string()));
    let mut mismatched = Vec::new();
    for (rel, want) in &pins.files {
        let p = root.join(rel);
        match sha256_file(&p) {
            Ok(got) if &got == want => {
                components.insert(format!("openorbis:{rel}"), got);
            }
            Ok(got) => mismatched.push(format!("{rel}: sha256 {got}, pinned {want}")),
            Err(e) => mismatched.push(format!("{rel}: {e}")),
        }
    }
    if mismatched.is_empty() {
        checks.push(Check::pass(
            "openorbis-pins",
            format!("{} files match {}", pins.files.len(), pins.id),
        ));
    } else {
        checks.push(Check::fail("openorbis-pins", mismatched.join("; "), format!("every file pinned by {}", pins.id),
            "Reinstall the pinned release from its verified archive. Do not edit the pins to match a different build."));
    }
    let tool = |name: &str| root.join("bin/linux").join(name);
    for name in ["create-fself", "create-gp4", "PkgTool.Core", "readoelf"] {
        let p = tool(name);
        match executable(&p).and_then(|_| elf_x86_64(&p)) {
            Ok(()) => checks.push(Check::pass(
                &format!("tool:{name}"),
                p.display().to_string(),
            )),
            Err(e) => checks.push(Check::fail(
                &format!("tool:{name}"),
                e,
                "an executable x86-64 ELF",
                "Restore the file from the pinned archive with its execute bit.",
            )),
        }
    }
    let logs = scratch.join("doctor-logs");
    let probe = |_label: &str, c: Cmd| exec::run(&c, &logs).map_err(|e| e.to_string());
    let t = Duration::from_secs(60);

    // clang and clang++
    let mut clang_version = String::new();
    for (label, path) in [("clang", &profile.clang), ("clang++", &profile.clangxx)] {
        match executable(path) {
            Err(e) => checks.push(Check::fail(
                label,
                e,
                format!("clang {}", pins.clang_major),
                "Install LLVM/clang 18 and set the profile path.",
            )),
            Ok(()) => match probe(
                label,
                Cmd::new(path, scratch, &format!("doctor-{label}-version"), t).arg("--version"),
            ) {
                Ok(r)
                    if r.ok()
                        && r.stdout
                            .contains(&format!("clang version {}.", pins.clang_major)) =>
                {
                    clang_version = r.stdout.lines().next().unwrap_or_default().to_string();
                    checks.push(Check::pass(label, clang_version.clone()));
                }
                Ok(r) => checks.push(Check::fail(
                    label,
                    format!(
                        "{} {}",
                        r.stdout.lines().next().unwrap_or_default(),
                        r.record.stderr_excerpt
                    ),
                    format!("clang version {}.x", pins.clang_major),
                    "Point the profile at clang 18.",
                )),
                Err(e) => checks.push(Check::fail(
                    label,
                    e,
                    "a runnable clang",
                    "Fix the clang path.",
                )),
            },
        }
    }
    if let Ok(real) = fs::canonicalize(&profile.clang) {
        if let Ok(h) = sha256_file(&real) {
            components.insert("clang".into(), h);
        }
        if let Some(lib) = real
            .parent()
            .and_then(|b| b.parent())
            .map(|p| p.join("lib"))
        {
            for so in ["libclang-cpp.so.18.1", "libLLVM.so.18.1"] {
                if let Ok(h) = sha256_file(&lib.join(so)) {
                    components.insert(format!("clang-lib:{so}"), h);
                }
            }
        }
    }
    let mut lld_version = String::new();
    match executable(&profile.ld_lld) {
        Err(e) => checks.push(Check::fail(
            "ld.lld",
            e,
            format!("LLD {}", pins.lld_major),
            "Install lld 18 and set ld_lld.",
        )),
        Ok(()) => match probe(
            "ld.lld",
            Cmd::new(&profile.ld_lld, scratch, "doctor-lld-version", t).arg("--version"),
        ) {
            Ok(r) if r.ok() && r.stdout.contains(&format!("LLD {}.", pins.lld_major)) => {
                lld_version = r.stdout.trim().to_string();
                if let Ok(h) = fs::canonicalize(&profile.ld_lld).and_then(|p| sha256_file(&p)) {
                    components.insert("ld.lld".into(), h);
                }
                checks.push(Check::pass("ld.lld", lld_version.clone()));
            }
            Ok(r) => checks.push(Check::fail(
                "ld.lld",
                format!("{} {}", r.stdout.trim(), r.record.stderr_excerpt),
                format!("LLD {}.x", pins.lld_major),
                "Point ld_lld at LLD 18.",
            )),
            Err(e) => checks.push(Check::fail(
                "ld.lld",
                e,
                "a runnable ld.lld",
                "Fix the ld_lld path.",
            )),
        },
    }
    let ssl = &profile.openssl11_lib_dir;
    let mut ssl_ok = true;
    for so in ["libssl.so.1.1", "libcrypto.so.1.1"] {
        match sha256_file(&ssl.join(so)) {
            Ok(h) => {
                components.insert(format!("openssl11:{so}"), h);
            }
            Err(e) => {
                ssl_ok = false;
                checks.push(Check::fail("openssl-1.1", format!("{}: {e}", ssl.join(so).display()),
                    "libssl.so.1.1 and libcrypto.so.1.1 (PkgTool.Core bundles .NET Core 3.0, which cannot load OpenSSL 3)",
                    "Extract a signature-verified libssl1.1 package into openssl11_lib_dir (docs/SETUP.md)."));
            }
        }
    }
    if ssl_ok {
        checks.push(Check::pass("openssl-1.1", ssl.display().to_string()));
    }
    let partial = Toolchain {
        pins: pins.clone(),
        root: root.clone(),
        clang: profile.clang.clone(),
        clangxx: profile.clangxx.clone(),
        ld_lld: profile.ld_lld.clone(),
        create_fself: tool("create-fself"),
        create_gp4: tool("create-gp4"),
        pkgtool: tool("PkgTool.Core"),
        readoelf: tool("readoelf"),
        openssl11_lib_dir: ssl.clone(),
        clang_version,
        lld_version,
        fingerprint: String::new(),
        components: BTreeMap::new(),
        profile_source: source,
    };
    // Invocation behaviour, not just presence: each tool must start under the
    // exact environment Paella gives it.
    let usage = |label: &str, c: Cmd, needle: &str| -> Check {
        match probe(label, c) {
            Ok(r) if r.stdout.contains(needle) || r.stderr.contains(needle) => Check::pass(&format!("invoke:{label}"), format!("prints `{needle}`")),
            Ok(r) => Check::fail(&format!("invoke:{label}"), format!("exit {:?}: {}", r.record.exit_code, r.record.stderr_excerpt), format!("output containing `{needle}`"),
                "Check the tool's runtime prerequisites (for PkgTool.Core: OpenSSL 1.1, writable extraction directory)."),
            Err(e) => Check::fail(&format!("invoke:{label}"), e, "a runnable tool", "Restore the tool."),
        }
    };
    if ssl_ok {
        checks.push(usage(
            "PkgTool.Core",
            partial.pkgtool_env(Cmd::new(
                &partial.pkgtool,
                scratch,
                "doctor-pkgtool-usage",
                t,
            )),
            "pkg_build",
        ));
    }
    checks.push(usage(
        "create-gp4",
        Cmd::new(&partial.create_gp4, scratch, "doctor-gp4-usage", t).arg("-h"),
        "-content-id",
    ));
    checks.push(usage(
        "readoelf",
        Cmd::new(&partial.readoelf, scratch, "doctor-readoelf-usage", t).arg("-h"),
        "No ELF file given",
    ));
    // Fingerprint: everything that decides the bytes Paella emits.
    let mut fp = String::new();
    fp.push_str(&format!(
        "paella={}\npins={}\nclang={}\nlld={}\n",
        env!("CARGO_PKG_VERSION"),
        pins.id,
        partial.clang_version,
        partial.lld_version
    ));
    for (k, v) in &components {
        fp.push_str(&format!("{k}={v}\n"));
    }
    let fingerprint = sha256_bytes(fp.as_bytes());
    if checks.iter().all(|c| c.ok) {
        let tc = Toolchain {
            fingerprint,
            components,
            ..partial
        };
        (Some(tc), checks)
    } else {
        (None, checks)
    }
}

/// Host resources: writable output and scratch, free disk, memory.
pub fn host_checks(out_root: &Path, scratch: &Path, min_disk: u64, min_mem: u64) -> Vec<Check> {
    let mut checks = Vec::new();
    for (name, dir) in [("output-writable", out_root), ("scratch-writable", scratch)] {
        let probe = dir.join(format!(
            ".paella-write-probe-{}",
            crate::util::new_build_id()
        ));
        match fs::create_dir_all(dir)
            .and_then(|_| fs::write(&probe, b"x"))
            .and_then(|_| fs::remove_file(&probe))
        {
            Ok(()) => checks.push(Check::pass(name, dir.display().to_string())),
            Err(e) => checks.push(Check::fail(
                name,
                format!("{}: {e}", dir.display()),
                "a writable directory",
                "Choose a writable --out directory or fix its permissions.",
            )),
        }
        match crate::util::free_bytes(dir) {
            Some(free) if free >= min_disk => checks.push(Check::pass(
                &format!("{name}:free-disk"),
                format!("{} MiB free", free >> 20),
            )),
            Some(free) => checks.push(Check::fail(
                &format!("{name}:free-disk"),
                format!("{} MiB free at {}", free >> 20, dir.display()),
                format!("at least {} MiB", min_disk >> 20),
                "Free disk space or choose another output root.",
            )),
            None => {}
        }
    }
    match crate::util::mem_available() {
        Some(m) if m >= min_mem => {
            checks.push(Check::pass("memory", format!("{} MiB available", m >> 20)))
        }
        Some(m) => checks.push(Check::fail(
            "memory",
            format!("{} MiB available", m >> 20),
            format!("at least {} MiB", min_mem >> 20),
            "Close other work or lower --min-memory-mib.",
        )),
        None => checks.push(Check::fail(
            "memory",
            "/proc/meminfo unreadable",
            "MemAvailable",
            "Run on Linux with /proc mounted.",
        )),
    }
    checks
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn embedded_pins_parse() {
        let p = pins("openorbis-v0.5.4").unwrap();
        assert_eq!(p.release, "v0.5.4");
        assert!(p.files.len() >= 20);
        assert!(p.files.values().all(|h| h.len() == 64));
        assert!(pins("nope").is_err());
    }

    #[test]
    fn a_header_only_tree_is_not_admitted() {
        let d = std::env::temp_dir().join(format!("paella-tc-headers-{}", std::process::id()));
        let _ = fs::remove_dir_all(&d);
        fs::create_dir_all(d.join("include/orbis")).unwrap();
        let profile = Profile {
            schema: PROFILE_SCHEMA.into(),
            pins: "openorbis-v0.5.4".into(),
            openorbis_root: d.clone(),
            clang: "/nonexistent/clang".into(),
            clangxx: "/nonexistent/clang++".into(),
            ld_lld: "/nonexistent/ld.lld".into(),
            openssl11_lib_dir: "/nonexistent".into(),
        };
        let (tc, checks) = admit(
            &profile,
            ProfileSource {
                path: None,
                how: "test".into(),
            },
            &d,
        );
        assert!(tc.is_none());
        let root = checks.iter().find(|c| c.name == "openorbis-root").unwrap();
        assert!(!root.ok);
        assert!(root.expected.contains("release archive"));
    }
}
