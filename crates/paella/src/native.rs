//! S04–S10 for the PS4 target, written so that both `paella build` and the
//! `doctor` probe run exactly the same steps.

use crate::exec::{self, Cmd, Ran};
use crate::formats;
use crate::report::{CommandRecord, Confidence, Diagnostic, Evidence, ExitClass, StageId};
use crate::toolchain::Toolchain;
use crate::util::{inventory, sha256_bytes, sha256_file, TreeFile};
use std::fs;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant, SystemTime};

/// A stage failure: its class and diagnostics (the first is the root).
#[derive(Debug)]
pub struct Failure {
    pub class: ExitClass,
    pub diagnostics: Vec<Diagnostic>,
}

impl Failure {
    pub fn one(class: ExitClass, d: Diagnostic) -> Self {
        Failure {
            class,
            diagnostics: vec![d],
        }
    }
}

/// Collects what a stage did, for its report record.
#[derive(Default)]
pub struct Trace {
    pub commands: Vec<CommandRecord>,
    pub evidence: Vec<Evidence>,
}

impl Trace {
    pub fn note(&mut self, kind: &str, detail: impl Into<String>, path: Option<&Path>) {
        let sha256 = path.and_then(|p| sha256_file(p).ok());
        self.evidence.push(Evidence {
            kind: kind.into(),
            detail: detail.into(),
            path: path.map(|p| p.display().to_string()),
            sha256,
        });
    }
}

/// Everything a PS4 build needs to know about its identity.
#[derive(Debug, Clone)]
pub struct Identity {
    pub title: String,
    pub title_id: String,
    pub content_id: String,
    pub version: String,
    pub category: String,
    pub paid: String,
}

pub struct Ctx<'a> {
    pub tc: &'a Toolchain,
    pub work: PathBuf,
    pub logs: PathBuf,
    pub evidence: PathBuf,
    /// Absolute deadline for the current stage.
    pub deadline: Instant,
    pub jobs: usize,
}

impl Ctx<'_> {
    fn remaining(&self) -> Duration {
        self.deadline
            .saturating_duration_since(Instant::now())
            .max(Duration::from_millis(1))
    }

    /// Run a command; timeouts and cancellations become failures here, so no
    /// caller can mistake them for tool results.
    pub fn run(&self, stage: StageId, cmd: Cmd, trace: &mut Trace) -> Result<Ran, Failure> {
        let mut cmd = cmd;
        cmd.timeout = cmd.timeout.min(self.remaining());
        let ran = exec::run(&cmd, &self.logs).map_err(|e| {
            Failure::one(
                ExitClass::Internal,
                Diagnostic::new(
                    ExitClass::Internal,
                    stage,
                    1,
                    format!("could not run {}: {e}", cmd.program.display()),
                )
                .fix("Check the scratch directory and report this as a Paella bug if it persists.")
                .confidence(Confidence::Likely),
            )
        })?;
        trace.commands.push(ran.record.clone());
        if ran.record.cancelled {
            return Err(Failure::one(
                ExitClass::Cancel,
                Diagnostic::new(ExitClass::Cancel, stage, 1, "build cancelled")
                    .observed(format!("cancelled while running {}", cmd.label))
                    .fix("Re-run the build when ready; nothing was published.")
                    .retryable(),
            ));
        }
        if ran.record.timed_out {
            return Err(Failure::one(ExitClass::Timeout, Diagnostic::new(ExitClass::Timeout, stage, 1, format!("{} exceeded the {:?} stage deadline", cmd.label, stage))
                .observed(format!("last progress: {}", if ran.record.stderr_excerpt.is_empty() { "no output".into() } else { ran.record.stderr_excerpt.lines().last().unwrap_or_default().to_string() }))
                .fix("Raise --stage-timeout if the host is slow, or investigate the hung tool in the stage log.")
                .confidence(Confidence::Confirmed)));
        }
        Ok(ran)
    }
}

fn spawn_failed(r: &Ran) -> bool {
    r.record.exit_code.is_none() && r.record.signal.is_none()
}

fn tool_failure(class: ExitClass, stage: StageId, n: u32, what: &str, r: &Ran) -> Failure {
    let observed = if spawn_failed(r) {
        r.record.stderr_excerpt.clone()
    } else {
        format!(
            "exit {:?} signal {:?}: {}",
            r.record.exit_code, r.record.signal, r.record.stderr_excerpt
        )
    };
    let class = if spawn_failed(r) {
        ExitClass::Toolchain
    } else {
        class
    };
    Failure::one(
        class,
        Diagnostic::new(class, stage, n, format!("{what} failed"))
            .observed(observed)
            .expected("exit 0 with the expected output")
            .fix(if spawn_failed(r) {
                "The tool could not start: run `paella doctor --target ps4`.".to_string()
            } else {
                format!(
                    "Read {} for the tool's full output.",
                    r.record.stderr_log.clone().unwrap_or_default()
                )
            })
            .evidence(r.record.stderr_log.clone().unwrap_or_default()),
    )
}

// ------------------------------------------------------------------ S04 ---

pub fn compile_flags(tc: &Toolchain, cxx: bool, release: bool, work: &Path) -> Vec<String> {
    let root = tc.root.display().to_string();
    let mut f = vec![
        format!("--target={}", tc.pins.target),
        "-fPIC".into(),
        "-funwind-tables".into(),
        "-c".into(),
        "-isysroot".into(),
        root.clone(),
        "-isystem".into(),
        format!("{root}/include"),
    ];
    if cxx {
        // gnu++17, as the toolchain samples use: strict c++17 defines
        // __STRICT_ANSI__, which hides the POSIX declarations libc++ needs.
        f.extend([
            "-isystem".into(),
            format!("{root}/include/c++/v1"),
            "-std=gnu++17".into(),
        ]);
    }
    f.extend(["-Wall".into(), "-Wextra".into(), "-DPOLLO_PS4=1".into()]);
    // Host paths (the build's work directory, where the toolchain is
    // installed) stay out of objects and debug info.
    f.push(format!("-ffile-prefix-map={}=/paella", work.display()));
    f.push(format!("-ffile-prefix-map={root}=/openorbis"));
    if release {
        f.extend(["-O2".into(), "-DNDEBUG".into()]);
    } else {
        f.extend(["-O0".into(), "-g".into()]);
    }
    f
}

/// Compile `sources` (paths under `ctx.work`) to objects, `ctx.jobs` at a time.
pub fn compile(
    ctx: &Ctx,
    sources: &[PathBuf],
    include: &[PathBuf],
    release: bool,
    trace: &mut Trace,
) -> Result<Vec<PathBuf>, Failure> {
    let obj_dir = ctx.work.join("obj");
    fs::create_dir_all(&obj_dir).map_err(|e| internal(StageId::S04, e))?;
    let mut jobs = Vec::new();
    for src in sources {
        let cxx = src.extension().is_some_and(|e| e == "cpp");
        let stem = src.file_stem().unwrap().to_string_lossy().to_string();
        let obj = obj_dir.join(format!("{stem}.o"));
        let compiler = if cxx { &ctx.tc.clangxx } else { &ctx.tc.clang };
        let mut cmd = Cmd::new(
            compiler,
            &ctx.work,
            &format!("S04-cc-{stem}"),
            Duration::from_secs(600),
        )
        .args(compile_flags(ctx.tc, cxx, release, &ctx.work));
        for inc in include {
            cmd = cmd.arg("-I").arg(inc.as_os_str());
        }
        cmd = cmd.arg("-o").arg(obj.as_os_str()).arg(src.as_os_str());
        jobs.push((src.clone(), obj, cmd));
    }
    let mut results: Vec<Option<Result<Ran, Failure>>> = (0..jobs.len()).map(|_| None).collect();
    for chunk in (0..jobs.len()).collect::<Vec<_>>().chunks(ctx.jobs.max(1)) {
        std::thread::scope(|s| {
            let handles: Vec<_> = chunk
                .iter()
                .map(|&i| {
                    let cmd = jobs[i].2.clone();
                    (
                        i,
                        s.spawn(move || {
                            let mut t = Trace::default();
                            ctx.run(StageId::S04, cmd, &mut t)
                        }),
                    )
                })
                .collect();
            for (i, h) in handles {
                results[i] =
                    Some(h.join().unwrap_or_else(|_| {
                        Err(internal(StageId::S04, "compile thread panicked"))
                    }));
            }
        });
    }
    let mut objs = Vec::new();
    let mut first_err: Option<Failure> = None;
    for (k, r) in results.into_iter().enumerate() {
        let (src, obj, _) = &jobs[k];
        match r.expect("every job ran") {
            Err(f) => {
                first_err.get_or_insert(f);
            }
            Ok(ran) => {
                trace.commands.push(ran.record.clone());
                if !ran.ok() {
                    // The first causal compiler diagnostic: the first `error:` line.
                    let first = ran
                        .stderr
                        .lines()
                        .find(|l| l.contains("error:"))
                        .unwrap_or("")
                        .to_string();
                    let rel = src.strip_prefix(&ctx.work).unwrap_or(src);
                    let f = tool_failure(
                        ExitClass::Compile,
                        StageId::S04,
                        1,
                        &format!("compiling {}", rel.display()),
                        &ran,
                    );
                    let f = Failure {
                        class: f.class,
                        diagnostics: f
                            .diagnostics
                            .into_iter()
                            .map(|d| {
                                if first.is_empty() {
                                    d
                                } else {
                                    d.observed(first.clone())
                                }
                            })
                            .collect(),
                    };
                    first_err.get_or_insert(f);
                    continue;
                }
                match fs::read(obj)
                    .map_err(|e| e.to_string())
                    .and_then(|b| formats::read_elf(&b))
                {
                    Ok(e) if e.etype == 1 && e.machine == 62 && e.osabi == 9 => {
                        trace.note(
                            "object",
                            format!("{} ELF64 REL x86-64 FreeBSD ABI", obj.display()),
                            Some(obj),
                        );
                        objs.push(obj.clone());
                    }
                    Ok(e) => {
                        first_err.get_or_insert(Failure::one(ExitClass::Compile, Diagnostic::new(ExitClass::Compile, StageId::S04, 2, "object has the wrong ABI")
                        .observed(format!("{}: type {} machine {} osabi {}", obj.display(), e.etype, e.machine, e.osabi))
                        .expected("ELF64 relocatable, x86-64 (62), FreeBSD OS/ABI (9)")
                        .fix("The compiler is not targeting x86_64-pc-freebsd12-elf; check the toolchain profile.")));
                    }
                    Err(e) => {
                        first_err.get_or_insert(Failure::one(
                            ExitClass::Compile,
                            Diagnostic::new(
                                ExitClass::Compile,
                                StageId::S04,
                                3,
                                "compiler reported success without a valid object",
                            )
                            .observed(format!("{}: {e}", obj.display()))
                            .expected("an ELF object")
                            .fix("Inspect the compiler; this is a toolchain defect."),
                        ));
                    }
                }
            }
        }
    }
    match first_err {
        Some(f) => Err(f),
        None => Ok(objs),
    }
}

fn internal(stage: StageId, e: impl std::fmt::Display) -> Failure {
    Failure::one(
        ExitClass::Internal,
        Diagnostic::new(
            ExitClass::Internal,
            stage,
            1,
            format!("internal error: {e}"),
        )
        .confidence(Confidence::Unknown)
        .fix("Report this with the build directory attached."),
    )
}

pub fn io(stage: StageId, class: ExitClass, what: &str, e: impl std::fmt::Display) -> Failure {
    Failure::one(
        class,
        Diagnostic::new(class, stage, 90, format!("{what}: {e}"))
            .fix("Check permissions and free space of the output root."),
    )
}

// ------------------------------------------------------------------ S05 ---

pub const POLLO_LIBS: &[&str] = &[
    "-lc",
    "-lkernel",
    "-lc++",
    "-lSceUserService",
    "-lSceVideoOut",
    "-lSceAudioOut",
    "-lScePad",
    "-lSceSysmodule",
    "-lSDL2",
];
pub const CONTROL_LIBS: &[&str] = &["-lc", "-lkernel", "-lc++"];

pub fn link(
    ctx: &Ctx,
    objs: &[PathBuf],
    libs: &[&str],
    trace: &mut Trace,
) -> Result<PathBuf, Failure> {
    let elf = ctx.work.join("app.elf");
    let root = &ctx.tc.root;
    let cmd = Cmd::new(
        &ctx.tc.ld_lld,
        &ctx.work,
        "S05-link",
        Duration::from_secs(600),
    )
    .args(objs.iter().map(|o| o.as_os_str().to_owned()))
    .arg("-o")
    .arg(elf.as_os_str())
    .args(["-m", "elf_x86_64", "-pie", "--script"])
    .arg(root.join("link.x").as_os_str())
    .arg("--eh-frame-hdr")
    .arg(format!("-L{}", root.join("lib").display()))
    .args(libs.iter().copied())
    .arg(root.join("lib/crt1.o").as_os_str());
    let ran = ctx.run(StageId::S05, cmd, trace)?;
    if !ran.ok() {
        let undefined: Vec<String> = ran
            .stderr
            .lines()
            .filter_map(|l| l.split("undefined symbol: ").nth(1))
            .map(str::to_string)
            .collect();
        let mut f = tool_failure(ExitClass::Link, StageId::S05, 1, "linking", &ran);
        if !undefined.is_empty() {
            f.diagnostics[0] = f.diagnostics[0].clone().observed(format!("undefined symbols: {}", undefined.join(", ")))
                .fix("Provide the missing symbols: add the library that defines them, or remove the call.");
        }
        return Err(f);
    }
    let bytes = fs::read(&elf).map_err(|e| {
        Failure::one(
            ExitClass::Link,
            Diagnostic::new(
                ExitClass::Link,
                StageId::S05,
                2,
                "linker reported success without an ELF",
            )
            .observed(format!("{}: {e}", elf.display()))
            .fix("Inspect the linker; this is a toolchain defect."),
        )
    })?;
    check_target_elf(&bytes, &root.join("lib")).map_err(|why| Failure::one(ExitClass::Link, Diagnostic::new(ExitClass::Link, StageId::S05, 3, "linked ELF is not a PS4 target executable")
        .observed(why).expected("ELF64 x86-64 PIE (ET_DYN), no PT_INTERP, DT_NEEDED only toolchain stub libraries, no host loader")
        .fix("Check the link flags and that no host library leaked into the link.")))?;
    trace.note("elf", "ELF64 x86-64 ET_DYN; no PT_INTERP; DT_NEEDED limited to OpenOrbis stubs; no host loader string", Some(&elf));
    Ok(elf)
}

/// Cross-platform isolation: refuse anything that would only run on a host.
pub fn check_target_elf(b: &[u8], stub_dir: &Path) -> Result<(), String> {
    let e = formats::read_elf(b)?;
    if e.machine != 62 || e.etype != 3 {
        return Err(format!("machine {} type {}", e.machine, e.etype));
    }
    if let Some(i) = &e.interp {
        return Err(format!("PT_INTERP {i} (a host loader)"));
    }
    for n in &e.needed {
        if !n.starts_with("lib") || !n.ends_with(".so") || !stub_dir.join(n).is_file() {
            return Err(format!("DT_NEEDED {n} is not an OpenOrbis stub library"));
        }
    }
    for host in [
        &b"/lib64/ld-linux"[..],
        b"ld-linux-x86-64.so",
        b"libc.so.6",
        b"libstdc++.so.6",
        b"libSDL2-2.0.so",
    ] {
        if b.windows(host.len()).any(|w| w == host) {
            return Err(format!(
                "contains the host-only reference `{}`",
                String::from_utf8_lossy(host)
            ));
        }
    }
    Ok(())
}

// ------------------------------------------------------------------ S06 ---

pub fn convert(ctx: &Ctx, elf: &Path, paid: &str, trace: &mut Trace) -> Result<PathBuf, Failure> {
    let oelf = ctx.work.join("app.oelf");
    let eboot = ctx.work.join("eboot.bin");
    let _ = fs::remove_file(&eboot);
    // create-fself records its -in path inside the SELF; relative paths from
    // the work directory keep the build ID (and the host's layout) out of
    // the executable, so clean builds reproduce byte for byte.
    let rel = |p: &Path| {
        p.strip_prefix(&ctx.work)
            .map(Path::to_path_buf)
            .unwrap_or_else(|_| p.to_path_buf())
    };
    let cmd = ctx
        .tc
        .fself_env(Cmd::new(
            &ctx.tc.create_fself,
            &ctx.work,
            "S06-create-fself",
            Duration::from_secs(300),
        ))
        .arg(format!("-in={}", rel(elf).display()))
        .arg(format!("-out={}", rel(&oelf).display()))
        .arg("--eboot")
        .arg(rel(&eboot).as_os_str())
        .arg("--paid")
        .arg(paid);
    let ran = ctx.run(StageId::S06, cmd, trace)?;
    if !ran.ok() {
        return Err(tool_failure(
            ExitClass::Exec,
            StageId::S06,
            1,
            "create-fself",
            &ran,
        ));
    }
    let bytes = match fs::read(&eboot) {
        Ok(b) if !b.is_empty() => b,
        Ok(_) | Err(_) => {
            return Err(Failure::one(
                ExitClass::Exec,
                Diagnostic::new(
                    ExitClass::Exec,
                    StageId::S06,
                    2,
                    "create-fself returned success without eboot.bin",
                )
                .observed(format!("{} missing or empty", eboot.display()))
                .expected("a non-empty eboot.bin")
                .fix("Run create-fself by hand with the logged arguments; the tool misbehaved."),
            ))
        }
    };
    let s = formats::read_self(&bytes).map_err(|why| {
        Failure::one(
            ExitClass::Exec,
            Diagnostic::new(
                ExitClass::Exec,
                StageId::S06,
                3,
                "eboot.bin is not a valid SELF",
            )
            .observed(why)
            .expected("SELF magic 4F153D1D, consistent size, embedded x86-64 ELF")
            .fix("Do not package this file; inspect create-fself."),
        )
    })?;
    if s.elf_machine != 62 {
        return Err(Failure::one(
            ExitClass::Exec,
            Diagnostic::new(
                ExitClass::Exec,
                StageId::S06,
                4,
                "eboot.bin embeds a non-x86-64 ELF",
            )
            .observed(format!("machine {}", s.elf_machine))
            .fix("Inspect the input ELF."),
        ));
    }
    // Second opinion from the toolchain's own reader.
    let ro = ctx.run(
        StageId::S06,
        Cmd::new(
            &ctx.tc.readoelf,
            &ctx.work,
            "S06-readoelf",
            Duration::from_secs(120),
        )
        .arg("-a")
        .arg(oelf.as_os_str()),
        trace,
    )?;
    if !ro.ok() {
        return Err(tool_failure(
            ExitClass::Exec,
            StageId::S06,
            5,
            "readoelf on the converted OELF",
            &ro,
        ));
    }
    let sce_type = ro
        .stdout
        .lines()
        .any(|l| l.trim_start().starts_with("Type:") && l.contains("SCE Executable"));
    let x86 = ro
        .stdout
        .lines()
        .any(|l| l.trim_start().starts_with("Machine:") && l.contains("EM_X86_64"));
    let kernel = ro.stdout.contains("SCE_NEEDED_MODULE") && ro.stdout.contains("[libkernel]");
    if !(sce_type && x86 && kernel) {
        return Err(Failure::one(ExitClass::Exec, Diagnostic::new(ExitClass::Exec, StageId::S06, 6, "converted OELF is not an SCE executable per readoelf")
            .observed(format!("SCE executable type: {sce_type}; EM_X86_64: {x86}; SCE_NEEDED_MODULE libkernel: {kernel}"))
            .expected("Type SCE Executable, Machine EM_X86_64, SCE_NEEDED_MODULE [libkernel]")
            .fix("Inspect create-fself output; see evidence/readoelf.txt.")));
    }
    fs::write(ctx.evidence.join("readoelf.txt"), &ro.stdout)
        .map_err(|e| io(StageId::S06, ExitClass::Exec, "writing evidence", e))?;
    trace.note("eboot", format!("SELF, {} segments, embedded ELF type {:#06x} machine {}; readoelf output in evidence/readoelf.txt", s.segments, s.elf_type, s.elf_machine), Some(&eboot));
    Ok(eboot)
}

// ------------------------------------------------------------------ S07 ---

/// Files a package carries besides the executable.
pub struct Payload {
    /// (package-relative path, source path, allowed to be executable)
    pub files: Vec<(String, PathBuf, bool)>,
}

pub const MODULES: &[(&str, &str)] = &[
    (
        "sce_module/libc.prx",
        "samples/hello_world/sce_module/libc.prx",
    ),
    (
        "sce_module/libSceFios2.prx",
        "samples/hello_world/sce_module/libSceFios2.prx",
    ),
    (
        "sce_sys/about/right.sprx",
        "samples/hello_world/sce_sys/about/right.sprx",
    ),
];

fn sfo_entries(id: &Identity) -> Vec<(&'static str, &'static str, &'static str, String)> {
    vec![
        ("APP_TYPE", "Integer", "4", "1".into()),
        ("APP_VER", "Utf8", "8", id.version.clone()),
        ("ATTRIBUTE", "Integer", "4", "0".into()),
        ("CATEGORY", "Utf8", "4", id.category.clone()),
        ("CONTENT_ID", "Utf8", "48", id.content_id.clone()),
        ("DOWNLOAD_DATA_SIZE", "Integer", "4", "0".into()),
        ("SYSTEM_VER", "Integer", "4", "0".into()),
        ("TITLE", "Utf8", "128", id.title.clone()),
        ("TITLE_ID", "Utf8", "12", id.title_id.clone()),
        ("VERSION", "Utf8", "8", id.version.clone()),
    ]
}

pub fn stage_tree(
    ctx: &Ctx,
    id: &Identity,
    eboot: &Path,
    icon: &Path,
    payload: &Payload,
    trace: &mut Trace,
) -> Result<(PathBuf, Vec<TreeFile>), Failure> {
    let st = StageId::S07;
    let bad = |n: u32, msg: String, observed: String| {
        Failure::one(
            ExitClass::Stage,
            Diagnostic::new(ExitClass::Stage, st, n, msg).observed(observed),
        )
    };
    let root = ctx.work.join("pkgroot");
    if root.exists() {
        fs::remove_dir_all(&root).map_err(|e| io(st, ExitClass::Stage, "clearing pkgroot", e))?;
    }
    fs::create_dir_all(root.join("sce_sys/about"))
        .map_err(|e| io(st, ExitClass::Stage, "pkgroot", e))?;
    fs::create_dir_all(root.join("sce_module"))
        .map_err(|e| io(st, ExitClass::Stage, "pkgroot", e))?;
    let icon_bytes = fs::read(icon).map_err(|e| {
        bad(
            1,
            "icon unreadable".into(),
            format!("{}: {e}", icon.display()),
        )
    })?;
    match formats::png_size(&icon_bytes) {
        Ok((512, 512)) => {}
        Ok((w, h)) => {
            return Err(bad(
                2,
                "icon must be 512x512".into(),
                format!("{}: {w}x{h}", icon.display()),
            ))
        }
        Err(e) => {
            return Err(bad(
                3,
                "icon is not a PNG".into(),
                format!("{}: {e}", icon.display()),
            ))
        }
    }
    let mut copies: Vec<(String, PathBuf)> = vec![
        ("eboot.bin".into(), eboot.to_path_buf()),
        ("sce_sys/icon0.png".into(), icon.to_path_buf()),
    ];
    for (rel, src) in MODULES {
        let p = ctx.tc.root.join(src);
        let want = &ctx.tc.pins.files[*src];
        let got = sha256_file(&p).map_err(|e| {
            bad(
                4,
                "toolchain module unreadable".into(),
                format!("{}: {e}", p.display()),
            )
        })?;
        if &got != want {
            return Err(bad(
                5,
                "toolchain module changed since admission".into(),
                format!("{src}: {got}, pinned {want}"),
            ));
        }
        copies.push((rel.to_string(), p));
    }
    for (rel, src, _) in &payload.files {
        copies.push((rel.clone(), src.clone()));
    }
    let mut lower_seen = std::collections::BTreeSet::new();
    for (rel, src) in &copies {
        crate::util::safe_rel(rel).map_err(|e| bad(6, "unsafe package path".into(), e))?;
        if !lower_seen.insert(rel.to_ascii_lowercase()) {
            return Err(bad(
                7,
                "duplicate package path".into(),
                format!("{rel} collides with another file after case normalization"),
            ));
        }
        let dst = root.join(rel);
        if let Some(parent) = dst.parent() {
            fs::create_dir_all(parent).map_err(|e| io(st, ExitClass::Stage, "pkgroot", e))?;
        }
        let meta = fs::symlink_metadata(src).map_err(|e| {
            bad(
                8,
                "staged input missing".into(),
                format!("{}: {e}", src.display()),
            )
        })?;
        if !meta.is_file() {
            return Err(bad(
                9,
                "staged input is not a regular file".into(),
                src.display().to_string(),
            ));
        }
        fs::copy(src, &dst).map_err(|e| io(st, ExitClass::Stage, "copying into pkgroot", e))?;
    }
    // param.sfo through the packaging tool, then read back independently.
    let sfo = root.join("sce_sys/param.sfo");
    let t = Duration::from_secs(120);
    let ran = ctx.run(
        st,
        ctx.tc
            .pkgtool_env(Cmd::new(&ctx.tc.pkgtool, &root, "S07-sfo_new", t))
            .arg("sfo_new")
            .arg("sce_sys/param.sfo"),
        trace,
    )?;
    if !ran.ok() {
        return Err(tool_failure(
            ExitClass::Stage,
            st,
            10,
            "PkgTool sfo_new",
            &ran,
        ));
    }
    for (key, ty, max, value) in sfo_entries(id) {
        let ran = ctx.run(
            st,
            ctx.tc
                .pkgtool_env(Cmd::new(
                    &ctx.tc.pkgtool,
                    &root,
                    &format!("S07-sfo-{key}"),
                    t,
                ))
                .args([
                    "sfo_setentry",
                    "sce_sys/param.sfo",
                    key,
                    "--type",
                    ty,
                    "--maxsize",
                    max,
                    "--value",
                ])
                .arg(&value),
            trace,
        )?;
        if !ran.ok() {
            return Err(tool_failure(
                ExitClass::Stage,
                st,
                11,
                &format!("PkgTool sfo_setentry {key}"),
                &ran,
            ));
        }
    }
    let parsed = formats::parse_sfo(
        &fs::read(&sfo).map_err(|e| io(st, ExitClass::Stage, "reading param.sfo", e))?,
    )
    .map_err(|e| bad(12, "param.sfo does not parse".into(), e))?;
    for (key, ty, _, value) in sfo_entries(id) {
        let ok = match (parsed.get(key), ty) {
            (Some(formats::SfoValue::Int(n)), "Integer") => n.to_string() == value,
            (Some(formats::SfoValue::Text(s)), "Utf8") => *s == value,
            _ => false,
        };
        if !ok {
            return Err(bad(
                13,
                "param.sfo field differs from the manifest".into(),
                format!("{key}: {:?}, expected {value}", parsed.get(key)),
            ));
        }
    }
    let inv = inventory(&root).map_err(|e| bad(14, "package tree check failed".into(), e))?;
    // Executable formats only where expected; no secrets.
    for f in &inv {
        let bytes = fs::read(root.join(&f.path))
            .map_err(|e| io(st, ExitClass::Stage, "reading staged file", e))?;
        let is_exec = bytes.starts_with(b"\x7fELF") || bytes.starts_with(&formats::SELF_MAGIC);
        let allowed = f.path == "eboot.bin"
            || MODULES.iter().any(|m| m.0 == f.path)
            || payload.files.iter().any(|p| p.0 == f.path && p.2);
        if is_exec && !allowed {
            return Err(bad(
                15,
                "unexpected executable in the package tree".into(),
                f.path.clone(),
            ));
        }
        let name = f.path.rsplit('/').next().unwrap_or("");
        let secret_name = [".env", "id_rsa", "id_ed25519", ".netrc", "credentials.json"]
            .contains(&name)
            || name.ends_with(".pem")
            || name.ends_with(".key");
        let secret_body = bytes
            .windows(17)
            .any(|w| w == b"PRIVATE KEY-----\n" || w == b"PRIVATE KEY-----\r");
        if secret_name || secret_body {
            return Err(bad(
                16,
                "possible secret in the package tree".into(),
                f.path.clone(),
            ));
        }
    }
    trace.note(
        "pkgroot",
        format!("{} files; param.sfo read back field by field", inv.len()),
        None,
    );
    Ok((root, inv))
}

// ------------------------------------------------------------------ S08 ---

pub fn gp4(
    ctx: &Ctx,
    id: &Identity,
    root: &Path,
    inv: &[TreeFile],
    trace: &mut Trace,
) -> Result<PathBuf, Failure> {
    let st = StageId::S08;
    // LibOrbisPkg resolves orig_path against the project file's directory, so
    // the project sits beside the files it lists (unlisted, so never packed;
    // S10 confirms the extracted tree).
    let gp4 = root.join("pkg.gp4");
    let _ = fs::remove_file(&gp4);
    let list: Vec<&str> = inv.iter().map(|f| f.path.as_str()).collect();
    let ran = ctx.run(
        st,
        Cmd::new(
            &ctx.tc.create_gp4,
            root,
            "S08-create-gp4",
            Duration::from_secs(120),
        )
        .arg("-out")
        .arg("pkg.gp4")
        .arg(format!("--content-id={}", id.content_id))
        .arg("--files")
        .arg(list.join(" ")),
        trace,
    )?;
    if !ran.ok() {
        return Err(tool_failure(ExitClass::Gp4, st, 1, "create-gp4", &ran));
    }
    let text = fs::read_to_string(&gp4).map_err(|e| {
        Failure::one(
            ExitClass::Gp4,
            Diagnostic::new(
                ExitClass::Gp4,
                st,
                2,
                "create-gp4 returned success without a project",
            )
            .observed(format!("{}: {e}", gp4.display()))
            .fix("Inspect create-gp4."),
        )
    })?;
    // Pin the project timestamp when the caller asks for reproducible builds.
    let text = match std::env::var("SOURCE_DATE_EPOCH")
        .ok()
        .and_then(|s| s.parse::<u64>().ok())
    {
        Some(epoch) => {
            let ts = crate::util::rfc3339(SystemTime::UNIX_EPOCH + Duration::from_secs(epoch));
            let ts = format!("{} {}", &ts[..10], &ts[11..19]);
            let re_start = text.find("<volume_ts>");
            let re_end = text.find("</volume_ts>");
            match (re_start, re_end) {
                (Some(a), Some(b)) => {
                    let t = format!("{}<volume_ts>{ts}{}", &text[..a], &text[b..]);
                    fs::write(&gp4, &t)
                        .map_err(|e| io(st, ExitClass::Gp4, "pinning volume_ts", e))?;
                    trace.note(
                        "gp4-timestamp",
                        format!("volume_ts pinned to {ts} from SOURCE_DATE_EPOCH"),
                        None,
                    );
                    t
                }
                _ => text,
            }
        }
        None => {
            trace.note("gp4-timestamp", "volume_ts is the build time (SOURCE_DATE_EPOCH unset): the package bytes differ between otherwise identical builds; set SOURCE_DATE_EPOCH for byte-identical output".to_string(), None);
            text
        }
    };
    let g = formats::read_gp4(&text).map_err(|e| {
        Failure::one(
            ExitClass::Gp4,
            Diagnostic::new(ExitClass::Gp4, st, 3, "GP4 project does not parse")
                .observed(e)
                .fix("Inspect create-gp4."),
        )
    })?;
    if g.content_id != id.content_id {
        return Err(Failure::one(
            ExitClass::Gp4,
            Diagnostic::new(
                ExitClass::Gp4,
                st,
                4,
                "GP4 content ID differs from the manifest",
            )
            .observed(g.content_id)
            .expected(id.content_id.clone())
            .fix("Inspect create-gp4; never patch the ID by hand."),
        ));
    }
    let mut want: Vec<String> = list.iter().map(|s| s.to_string()).collect();
    let mut got: Vec<String> = g
        .files
        .iter()
        .filter(|(t, o)| t == o)
        .map(|(t, _)| t.clone())
        .collect();
    want.sort();
    got.sort();
    if want != got || g.files.len() != got.len() {
        let missing: Vec<_> = want.iter().filter(|w| !got.contains(w)).cloned().collect();
        let extra: Vec<_> = g
            .files
            .iter()
            .map(|f| f.0.clone())
            .filter(|t| !want.contains(t))
            .collect();
        return Err(Failure::one(
            ExitClass::Gp4,
            Diagnostic::new(
                ExitClass::Gp4,
                st,
                5,
                "GP4 file list differs from the staged tree",
            )
            .observed(format!("missing {missing:?}, unexpected {extra:?}"))
            .fix("Inspect create-gp4 and the staged tree."),
        ));
    }
    // LibOrbisPkg resolves each file's directory in the declared <rootdir>
    // tree and aborts on an undeclared one; refuse that here, by name.
    let undeclared: Vec<String> = got
        .iter()
        .filter_map(|f| f.rsplit_once('/').map(|(d, _)| d.to_string()))
        .filter(|d| !g.dirs.contains(d))
        .collect::<std::collections::BTreeSet<_>>()
        .into_iter()
        .collect();
    if !undeclared.is_empty() {
        return Err(Failure::one(
            ExitClass::Gp4,
            Diagnostic::new(
                ExitClass::Gp4,
                st,
                5,
                "staged files sit in directories the GP4 project does not declare",
            )
            .observed(format!("undeclared: {}", undeclared.join(", ")))
            .expected(format!(
                "one of the declared directories: {}",
                g.dirs.join(", ")
            ))
            .fix("Place package content in a directory create-gp4 declares (e.g. assets/misc)."),
        ));
    }
    trace.note(
        "gp4",
        format!(
            "content ID {} and {} files match the staged tree; {} directories declared",
            g.content_id,
            got.len(),
            g.dirs.len()
        ),
        Some(&gp4),
    );
    Ok(gp4)
}

// ------------------------------------------------------------------ S09 ---

pub fn build_pkg(
    ctx: &Ctx,
    id: &Identity,
    gp4: &Path,
    pkgroot: &Path,
    trace: &mut Trace,
) -> Result<PathBuf, Failure> {
    let st = StageId::S09;
    let cand = ctx.work.join("candidate");
    if cand.exists() {
        fs::remove_dir_all(&cand)
            .map_err(|e| io(st, ExitClass::Pkg, "clearing candidate dir", e))?;
    }
    fs::create_dir_all(&cand).map_err(|e| io(st, ExitClass::Pkg, "candidate dir", e))?;
    let started = SystemTime::now();
    let ran = ctx.run(
        st,
        ctx.tc
            .pkgtool_env(Cmd::new(
                &ctx.tc.pkgtool,
                pkgroot,
                "S09-pkg_build",
                Duration::from_secs(1800),
            ))
            .arg("pkg_build")
            .arg(gp4.as_os_str())
            .arg(cand.as_os_str()),
        trace,
    )?;
    if !ran.ok() {
        return Err(tool_failure(
            ExitClass::Pkg,
            st,
            1,
            "PkgTool pkg_build",
            &ran,
        ));
    }
    let names: Vec<String> = fs::read_dir(&cand)
        .map_err(|e| io(st, ExitClass::Pkg, "listing candidate dir", e))?
        .flatten()
        .map(|e| e.file_name().to_string_lossy().into_owned())
        .collect();
    let want = format!("{}.pkg", id.content_id);
    if names != [want.clone()] {
        return Err(Failure::one(
            ExitClass::Pkg,
            Diagnostic::new(
                ExitClass::Pkg,
                st,
                2,
                "PkgTool returned success without the expected package",
            )
            .observed(format!("candidate directory holds {names:?}"))
            .expected(want)
            .fix("Read the pkg_build log; the tool exited 0 but emitted nothing usable."),
        ));
    }
    let pkg = cand.join(&want);
    let meta = fs::metadata(&pkg).map_err(|e| io(st, ExitClass::Pkg, "stat candidate", e))?;
    if meta.len() == 0 || meta.modified().map(|m| m < started).unwrap_or(true) {
        return Err(Failure::one(
            ExitClass::Pkg,
            Diagnostic::new(
                ExitClass::Pkg,
                st,
                3,
                "candidate package is empty or not newly written",
            )
            .observed(format!("{} bytes", meta.len()))
            .fix("Read the pkg_build log."),
        ));
    }
    trace.note(
        "candidate",
        format!("{} bytes, private to this build", meta.len()),
        Some(&pkg),
    );
    Ok(pkg)
}

// ------------------------------------------------------------------ S10 ---

#[derive(serde::Serialize)]
pub struct Verification {
    pub own_reader: Vec<(String, bool, String)>,
    pub sfo: Vec<(String, String)>,
    pub icon_matches: bool,
    pub pkgtool_validate: String,
    pub extracted: Vec<TreeFile>,
    pub extracted_matches: bool,
    pub shared_failure_modes: Vec<String>,
}

pub fn verify(
    ctx: &Ctx,
    id: &Identity,
    pkg: &Path,
    staged_root: &Path,
    staged: &[TreeFile],
    trace: &mut Trace,
) -> Result<Verification, Failure> {
    let st = StageId::S10;
    let fail = |n: u32, msg: &str, observed: String| {
        Failure::one(ExitClass::Verify, Diagnostic::new(ExitClass::Verify, st, n, msg.to_string())
        .observed(observed).fix("Do not install this candidate. Read evidence/verification.json, fix the cause, rebuild."))
    };
    let bytes = fs::read(pkg).map_err(|e| fail(1, "candidate unreadable", e.to_string()))?;
    // 1. Paella's own reader: container, digests, identity, SFO, icon.
    let own =
        formats::read_pkg(&bytes).map_err(|e| fail(2, "candidate is not a readable PKG", e))?;
    let mut problems = own.failures();
    if own.content_id != id.content_id {
        problems.push(format!(
            "header content ID {} differs from {}",
            own.content_id, id.content_id
        ));
    }
    let mut sfo_seen = Vec::new();
    for (key, ty, _, value) in sfo_entries(id) {
        let got = match own.sfo.get(key) {
            Some(formats::SfoValue::Int(n)) if ty == "Integer" => n.to_string(),
            Some(formats::SfoValue::Text(s)) if ty == "Utf8" => s.clone(),
            other => format!("{other:?}"),
        };
        if got != value {
            problems.push(format!("PARAM_SFO {key}: {got}, expected {value}"));
        }
        sfo_seen.push((key.to_string(), got));
    }
    let icon_staged = fs::read(staged_root.join("sce_sys/icon0.png")).unwrap_or_default();
    let icon_matches = !own.icon.is_empty() && own.icon == icon_staged;
    if !icon_matches {
        problems.push("ICON0_PNG entry differs from the staged icon".into());
    }
    // 2. LibOrbisPkg's validator (a different implementation).
    let t = Duration::from_secs(900);
    let val = ctx.run(
        st,
        ctx.tc
            .pkgtool_env(Cmd::new(&ctx.tc.pkgtool, &ctx.work, "S10-pkg_validate", t))
            .arg("pkg_validate")
            .arg("--verbose")
            .arg(pkg.as_os_str()),
        trace,
    )?;
    let val_lines: Vec<&str> = val.stdout.lines().filter(|l| l.starts_with('[')).collect();
    let val_bad: Vec<&str> = val_lines
        .iter()
        .copied()
        .filter(|l| !l.starts_with("[OK]"))
        .collect();
    if !val.ok() || val_lines.is_empty() || !val_bad.is_empty() {
        problems.push(format!(
            "PkgTool pkg_validate: exit {:?}, {} checks, not OK: {:?}",
            val.record.exit_code,
            val_lines.len(),
            val_bad
        ));
    }
    // 3. Extract with the fake-package passcode and compare every byte.
    let ex = ctx.work.join("extracted");
    let _ = fs::remove_dir_all(&ex);
    let xr = ctx.run(
        st,
        ctx.tc
            .pkgtool_env(Cmd::new(&ctx.tc.pkgtool, &ctx.work, "S10-pkg_extract", t))
            .args([
                "pkg_extract",
                "--passcode",
                "00000000000000000000000000000000",
            ])
            .arg(pkg.as_os_str())
            .arg(ex.as_os_str()),
        trace,
    )?;
    let mut extracted = Vec::new();
    let mut extracted_matches = false;
    if !xr.ok() {
        problems.push(format!(
            "PkgTool pkg_extract: exit {:?}: {}",
            xr.record.exit_code, xr.record.stderr_excerpt
        ));
    } else {
        match inventory(&ex.join("uroot")) {
            Err(e) => problems.push(format!("extracted tree: {e}")),
            Ok(inv) => {
                // param.sfo and icon0.png travel as PKG entries (checked above);
                // keystone is generated by the packager.
                let entry_only = ["sce_sys/param.sfo", "sce_sys/icon0.png"];
                let want: Vec<&TreeFile> = staged
                    .iter()
                    .filter(|f| !entry_only.contains(&f.path.as_str()))
                    .collect();
                let got: Vec<&TreeFile> = inv
                    .iter()
                    .filter(|f| f.path != "sce_sys/keystone")
                    .collect();
                let missing: Vec<_> = want
                    .iter()
                    .filter(|w| !got.iter().any(|g| g.path == w.path))
                    .map(|w| w.path.clone())
                    .collect();
                let unexpected: Vec<_> = got
                    .iter()
                    .filter(|g| !want.iter().any(|w| w.path == g.path))
                    .map(|g| g.path.clone())
                    .collect();
                let differs: Vec<_> = want
                    .iter()
                    .filter_map(|w| {
                        got.iter()
                            .find(|g| g.path == w.path)
                            .filter(|g| g.sha256 != w.sha256)
                            .map(|_| w.path.clone())
                    })
                    .collect();
                extracted_matches =
                    missing.is_empty() && unexpected.is_empty() && differs.is_empty();
                if !extracted_matches {
                    problems.push(format!("extracted tree: missing {missing:?}, unexpected {unexpected:?}, bytes differ {differs:?}"));
                }
                extracted = inv;
            }
        }
    }
    let v = Verification {
        own_reader: own.checks.clone(),
        sfo: sfo_seen,
        icon_matches,
        pkgtool_validate: val_lines.join("\n"),
        extracted,
        extracted_matches,
        shared_failure_modes: vec![
            "Container header, digests, entry table, PARAM_SFO and ICON0_PNG are checked by Paella's own reader, which shares no code with LibOrbisPkg.".into(),
            "The file tree inside the encrypted PFS is read back only through LibOrbisPkg (pkg_extract), the library that wrote it; a defect common to its writer and reader would not be caught there.".into(),
            "Neither reader checks console-key signatures; a fake package is valid only for homebrew environments that accept fake packages.".into(),
        ],
    };
    let vpath = ctx.evidence.join("verification.json");
    fs::write(&vpath, serde_json::to_string_pretty(&v).unwrap_or_default())
        .map_err(|e| io(st, ExitClass::Verify, "writing evidence", e))?;
    trace.note(
        "verification",
        format!(
            "own reader: {} checks; pkg_validate: {} lines; extracted files match: {}",
            own.checks.len(),
            v.pkgtool_validate.lines().count(),
            extracted_matches
        ),
        Some(&vpath),
    );
    if !problems.is_empty() {
        let mut d = Vec::new();
        for (i, p) in problems.iter().enumerate() {
            let mut x = Diagnostic::new(ExitClass::Verify, st, 10 + i as u32, "candidate failed verification").observed(p.clone())
                .fix("Do not install this candidate. Read evidence/verification.json, fix the cause, rebuild.");
            x.root_cause = i == 0;
            d.push(x);
        }
        return Err(Failure {
            class: ExitClass::Verify,
            diagnostics: d,
        });
    }
    let _ = fs::remove_dir_all(&ex);
    let _ = sha256_bytes;
    Ok(v)
}
