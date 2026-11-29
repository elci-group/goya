use goya_sdk::escene::{generate_for_source, AragonTarget, EsceneGeneration};
use goya_sdk::{emit_android_static_text_preview_named, AndroidSceneOptions};
use std::{env, fs, fs::OpenOptions, io::Write, path::PathBuf, process};

fn usage() -> ! {
    eprintln!(
        "usage: aragon-androidc [--escene-out <dir>] [--no-escene] <input.gscene> <output.kt> [KotlinClassName]"
    );
    process::exit(2);
}

/// Parse flag arguments, leaving the positional arguments in order.
fn parse_args(args: &[std::ffi::OsString]) -> (Vec<std::ffi::OsString>, Option<PathBuf>, bool) {
    let mut positional = Vec::new();
    let mut escene_out = None;
    let mut no_escene = false;
    let mut index = 0;
    while index < args.len() {
        match args[index].to_str() {
            Some("--no-escene") => no_escene = true,
            Some("--escene-out") => {
                index += 1;
                match args.get(index) {
                    Some(dir) => escene_out = Some(PathBuf::from(dir)),
                    None => usage(),
                }
            }
            _ => positional.push(args[index].clone()),
        }
        index += 1;
    }
    (positional, escene_out, no_escene)
}

/// Generate the `.escene` artefact for the Aragon compiler pipeline on this
/// source, treating generation failure as a non-fatal warning (ESC-INV-012).
fn escene_or_warn(source: &str, input: &std::ffi::OsStr, out_dir: &std::path::Path, enabled: bool) {
    let options = AndroidSceneOptions::default();
    match generate_for_source(
        source,
        std::path::Path::new(input),
        out_dir,
        AragonTarget::Android,
        &options,
        enabled,
    ) {
        Ok(EsceneGeneration::Generated(path)) => println!("escene: {}", path.display()),
        Ok(EsceneGeneration::Skipped(_)) => {}
        Err(error) => {
            eprintln!("warning: escene generation failed (compile unaffected): {error}")
        }
    }
}

fn main() {
    let argv: Vec<_> = env::args_os().skip(1).collect();
    if argv.len() == 1 && (argv[0] == "--help" || argv[0] == "-h") {
        println!("usage: aragon-androidc [--escene-out <dir>] [--no-escene] <input.gscene> <output.kt> [KotlinClassName]");
        println!("Compile the supported single-cell static-text preview to Kotlin.");
        println!("Generates <escene-out>/escene/<Scene>-android.escene by default.");
        process::exit(0);
    }
    let (args, escene_out, no_escene) = parse_args(&argv);
    if !(2..=3).contains(&args.len()) {
        usage();
    }

    let input = &args[0];
    let output = &args[1];
    let class_name = match args.get(2) {
        Some(arg) => arg.to_str().unwrap_or_else(|| {
            eprintln!("Kotlin class name must be UTF-8");
            process::exit(2);
        }),
        None => "GoyaStaticTextPreview",
    };
    let source = fs::read_to_string(input).unwrap_or_else(|error| {
        eprintln!("could not read scene {}: {error}", input.to_string_lossy());
        process::exit(1);
    });
    let escene_dir = escene_out.clone().unwrap_or_else(|| PathBuf::from("dist"));
    let kotlin =
        emit_android_static_text_preview_named(&source, class_name).unwrap_or_else(|error| {
            // §6.1: failed compilations still emit their partial artefact
            // where feasible; admission rejections skip generation.
            escene_or_warn(&source, input, &escene_dir, !no_escene);
            eprintln!("scene rejected: {error}");
            process::exit(1);
        });
    let mut generated = OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(output)
        .unwrap_or_else(|error| {
            eprintln!(
                "could not create Kotlin output {} (it must not already exist): {error}",
                output.to_string_lossy()
            );
            process::exit(1);
        });
    if let Err(error) = generated.write_all(kotlin.as_bytes()) {
        // The output was created exclusively by this invocation. Remove a
        // partial artifact so a failed compile cannot be mistaken for valid
        // generated Kotlin on a later build.
        drop(generated);
        let _ = fs::remove_file(output);
        eprintln!(
            "could not write Kotlin {}: {error}",
            output.to_string_lossy()
        );
        process::exit(1);
    }
    // ESCENE generation (GOYA-ESCENE-001 §6.2): on by default (ESC-INV-003),
    // opt-out with --no-escene, persisted under <escene-out>/escene.
    escene_or_warn(&source, input, &escene_dir, !no_escene);
}
