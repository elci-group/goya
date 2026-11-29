use goya_injerto::{analyse, Limits, Result};
use std::{
    fs::{File, OpenOptions},
    io::{Read, Write},
    path::PathBuf,
    process::ExitCode,
};

fn run() -> Result<()> {
    let args: Vec<_> = std::env::args_os().skip(1).collect();
    if args.is_empty() || args == ["--help"] || args == ["-h"] {
        println!("injerto analyse BASE.apk [SPLIT.apk ...] --output NEW_DIRECTORY\ninjerto preview-layout BASE.apk [SPLIT.apk ...] --layout res/layout/NAME.xml --output NEW_DIRECTORY\nOffline APK decomposition or static XML layout preview. Exit 0: report written; exit 4: refused or failed.\nRequires compiled binary Android XML. Does not execute application behavior or certify applications.");
        return Ok(());
    }
    if args == ["--version"] {
        println!(
            "injerto {} ({})",
            env!("CARGO_PKG_VERSION"),
            goya_injerto::PROFILE
        );
        return Ok(());
    }
    let preview_requested = args[0] == "preview-layout";
    if args[0] != "analyse" && !preview_requested {
        return Err("INJ-E001: only `analyse` and `preview-layout` are implemented".into());
    }
    let output_at = args
        .iter()
        .position(|s| s == "--output")
        .ok_or("INJ-E001: --output is required")?;
    if output_at < 2 || output_at + 2 != args.len() {
        return Err("INJ-E001: expected APK inputs followed by --output NEW_DIRECTORY".into());
    }
    let (input_end, layout_path) = if preview_requested {
        let at = args
            .iter()
            .position(|s| s == "--layout")
            .ok_or("INJ-E001: preview-layout requires --layout")?;
        if at < 2 || at + 2 != output_at {
            return Err(
                "INJ-E001: expected APK inputs, --layout PATH, then --output NEW_DIRECTORY".into(),
            );
        }
        (
            at,
            Some(
                args[at + 1]
                    .to_str()
                    .ok_or("INJ-E001: layout path must be UTF8")?,
            ),
        )
    } else {
        (output_at, None)
    };
    if args[1..input_end]
        .iter()
        .any(|s| s.to_string_lossy().starts_with("--"))
    {
        return Err("INJ-E001: unknown or misplaced option".into());
    }
    let output = PathBuf::from(&args[output_at + 1]);
    if output.symlink_metadata().is_ok() {
        return Err("INJ-E106: output already exists".into());
    }
    let limits = Limits::default();
    if input_end - 1 > limits.max_apks {
        return Err("INJ-E100: APK count budget".into());
    }
    let mut inputs = Vec::new();
    let mut remaining = limits.max_archive_bytes;
    for path in &args[1..input_end] {
        let mut options = OpenOptions::new();
        options.read(true);
        #[cfg(unix)]
        {
            use std::os::unix::fs::OpenOptionsExt;
            options.custom_flags(libc::O_NOFOLLOW | libc::O_NONBLOCK);
        }
        let f = options
            .open(path)
            .map_err(|e| format!("INJ-E002: input: {e}"))?;
        if !f.metadata().map_err(|e| e.to_string())?.is_file() {
            return Err("INJ-E002: input must be a regular file".into());
        }
        let mut bytes = Vec::new();
        f.take(remaining as u64 + 1)
            .read_to_end(&mut bytes)
            .map_err(|e| format!("INJ-E002: {e}"))?;
        remaining = remaining
            .checked_sub(bytes.len())
            .ok_or("INJ-E100: archive byte budget")?;
        inputs.push(bytes);
    }
    let analysis = analyse(&inputs, limits)?;
    let preview = layout_path
        .map(|path| goya_injerto::layout::preview(&analysis, path))
        .transpose()?;
    // Analyse everything before creating output. The caller controls and trusts the output parent.
    std::fs::create_dir(&output).map_err(|e| format!("INJ-E106: create output: {e}"))?;
    let write = |name: &str, bytes: &[u8]| -> Result<()> {
        let mut f = File::options()
            .write(true)
            .create_new(true)
            .open(output.join(name))
            .map_err(|e| format!("INJ-E106: {e}"))?;
        f.write_all(bytes)
            .and_then(|_| f.sync_all())
            .map_err(|e| format!("INJ-E106: {e}"))
    };
    for (name, bytes) in &analysis.artifacts {
        write(name, bytes)?;
    }
    if let Some(preview) = &preview {
        write("layout.gscene", preview.scene.as_bytes())?;
        let mut json = serde_json::to_vec_pretty(preview).map_err(|e| e.to_string())?;
        json.push(b'\n');
        write("layout-preview.json", &json)?;
    }
    let mut json = serde_json::to_vec_pretty(&analysis.report).map_err(|e| e.to_string())?;
    json.push(b'\n');
    // report.json is the completion record. A write failure leaves an incomplete, untrusted directory.
    write("report.json", &json)?;
    println!(
        "Analysed {} APK(s), {} artifacts. Compatibility: not_assessed. Report: {}",
        analysis.report.apks.len(),
        analysis.artifacts.len(),
        output.join("report.json").display()
    );
    if preview.is_some() {
        println!(
            "Static layout preview admitted under GSSH/3: {}",
            output.join("layout.gscene").display()
        );
    }
    Ok(())
}
fn main() -> ExitCode {
    match run() {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("{e}");
            ExitCode::from(4)
        }
    }
}
