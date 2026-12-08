//! `goya-vatican reconstruct <app-dir> <out-dir> [--name <n>] [--clang <path>]
//! [--compile-db <path>] [-- <clang flags>]`
//!
//! Extracts the C program with goya-disparate-c, reconstructs it, and
//! writes `<out-dir>/<name>.gscene`, `<out-dir>/scoped/*.c` and
//! `<out-dir>/<name>.notes.txt`. Nothing from the program is executed.

use goya_disparate_c::{extract_with_logic, Flags, Options};
use std::path::PathBuf;
use std::process::ExitCode;

fn main() -> ExitCode {
    match run(std::env::args().skip(1).collect()) {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("goya-vatican: {e}");
            ExitCode::FAILURE
        }
    }
}

fn run(args: Vec<String>) -> Result<(), String> {
    const USAGE: &str = "usage: goya-vatican reconstruct <app-dir> <out-dir> [--name <n>] [--clang <path>] [--compile-db <path>] [-- <clang flags>]";
    let (head, flags) = match args.iter().position(|a| a == "--") {
        Some(i) => (&args[..i], &args[i + 1..]),
        None => (&args[..], &[][..]),
    };
    let [cmd, app, out, rest @ ..] = head else {
        return Err(USAGE.into());
    };
    if cmd != "reconstruct" {
        return Err(USAGE.into());
    }
    let mut opts = Options {
        flags: Flags::parse(flags).map_err(|e| format!("clang flags: {e}"))?,
        ..Options::default()
    };
    let app = PathBuf::from(app);
    let mut name = None;
    let mut it = rest.iter();
    while let Some(a) = it.next() {
        let mut value = || {
            it.next()
                .cloned()
                .ok_or_else(|| format!("{a} needs a value"))
        };
        match a.as_str() {
            "--name" => name = Some(value()?),
            "--clang" => opts.clang = PathBuf::from(value()?),
            "--compile-db" => opts.compile_db = Some(PathBuf::from(value()?)),
            _ => return Err(USAGE.into()),
        }
    }
    let name = match name.or_else(|| app.file_name().and_then(|n| n.to_str()).map(str::to_string)) {
        Some(n) => n,
        None => return Err(format!("{}: no directory name; pass --name", app.display())),
    };
    // The display name is also an output filename component. Validate it
    // before extraction and before creating any output directory.
    if name.trim().is_empty()
        || name == "."
        || name == ".."
        || name
            .chars()
            .any(|c| c.is_control() || matches!(c, '/' | '\\' | ':'))
    {
        return Err(
            "name must be a single filename component without separators or control characters"
                .into(),
        );
    }
    let extraction = extract_with_logic(&app, &name, &opts).map_err(|e| e.to_string())?;
    let r = goya_vatican::reconstruct(&extraction, &name).map_err(|e| e.to_string())?;
    let out = PathBuf::from(out);
    let write = |path: PathBuf, text: &str| -> Result<(), String> {
        if let Some(dir) = path.parent() {
            std::fs::create_dir_all(dir).map_err(|e| format!("{}: {e}", dir.display()))?;
        }
        std::fs::write(&path, text).map_err(|e| format!("{}: {e}", path.display()))?;
        println!("written: {}", path.display());
        Ok(())
    };
    write(out.join(format!("{name}.gscene")), &r.scene)?;
    for (path, source) in &r.units {
        write(out.join(path), source)?;
    }
    let notes: String = r
        .notes
        .iter()
        .map(|n| format!("{}: {}\n", n.element, n.what))
        .collect();
    write(out.join(format!("{name}.notes.txt")), &notes)?;
    println!("interactions: {}  notes: {}", r.units.len(), r.notes.len());
    Ok(())
}
