use goya_sdk::{
    compile_android_scene, compile_nevada_project, emit_android_d1_runtime,
    emit_android_root_button_preview, emit_android_static_text_preview_named,
};
use std::{
    collections::{BTreeMap, HashSet},
    env, fs,
    io::Write,
    path::{Path, PathBuf},
    process,
};

const CLASS_NAME: &str = "GoyaStaticTextPreview";
const BUTTON_CLASS_NAME: &str = "GoyaRootButtonPreview";
const PACKAGE: &str = "dev.goya.preview";
const USAGE: &str = "usage: aragon-android-project <input.gscene> <output-directory> [--scene | --root-button [--initial key=int:value|text:value|bool:value ...] | --tv --profile <id>]";

// Locked Gradle wrapper and dependency checksums for the toolchain in
// docs/aragon/android-toolchain-lock.md. The wrapper jar is Gradle 8.9's
// official jar (SHA-256 498495...4f17); the properties pin the 8.9
// distribution by SHA-256; verification-metadata.xml pins every resolved
// plugin and build dependency by SHA-256.
const GRADLEW: &[u8] = include_bytes!("../../android-template/gradlew");
const GRADLEW_BAT: &[u8] = include_bytes!("../../android-template/gradlew.bat");
const WRAPPER_JAR: &[u8] =
    include_bytes!("../../android-template/gradle/wrapper/gradle-wrapper.jar");
const WRAPPER_PROPERTIES: &[u8] =
    include_bytes!("../../android-template/gradle/wrapper/gradle-wrapper.properties");
const VERIFICATION_METADATA: &[u8] =
    include_bytes!("../../android-template/gradle/verification-metadata.xml");

const ROOT_BUILD: &str = "plugins { id(\"com.android.application\") version \"8.7.3\" apply false; id(\"org.jetbrains.kotlin.android\") version \"2.0.21\" apply false }\n";
// `android.builder.sdkDownload=false`: AGP must fail rather than install SDK
// packages that are not in the lock.
const GRADLE_PROPERTIES: &str = "org.gradle.jvmargs=-Xmx2048m -Dfile.encoding=UTF-8\nandroid.useAndroidX=true\nandroid.builder.sdkDownload=false\nkotlin.code.style=official\n";
const APP_BUILD: &str = r#"plugins { id("com.android.application"); id("org.jetbrains.kotlin.android") }

android {
    namespace = "dev.goya.preview"
    compileSdk = 35
    buildToolsVersion = "34.0.0"
    defaultConfig { applicationId = "dev.goya.preview"; minSdk = 23; targetSdk = 35; versionCode = 1; versionName = "1.0" }
    compileOptions { sourceCompatibility = JavaVersion.VERSION_17; targetCompatibility = JavaVersion.VERSION_17 }
}

kotlin { compilerOptions { jvmTarget.set(org.jetbrains.kotlin.gradle.dsl.JvmTarget.JVM_17) } }
"#;
fn usage() -> ! {
    eprintln!("{USAGE}");
    process::exit(2);
}

fn validate_layout(files: &[(&str, Vec<u8>)]) -> Result<(), (PathBuf, std::io::Error)> {
    let mut paths = HashSet::new();
    for (relative, _) in files {
        let relative = Path::new(relative);
        let valid = !relative.as_os_str().is_empty()
            && relative
                .components()
                .all(|component| matches!(component, std::path::Component::Normal(_)));
        if !valid {
            return Err((
                relative.to_path_buf(),
                std::io::Error::new(
                    std::io::ErrorKind::InvalidInput,
                    "generated paths must be non-empty relative paths without dot segments",
                ),
            ));
        }
        // Android projects may be generated on Windows, where the filesystem
        // folds ASCII path case. Reject those collisions on every host so the
        // same generated layout is either accepted or refused everywhere.
        let key = layout_path_key(relative);
        if paths.contains(&key)
            || paths.iter().any(|path: &String| {
                path.starts_with(&key) && path.as_bytes().get(key.len()) == Some(&b'/')
            })
        {
            return Err((
                relative.to_path_buf(),
                std::io::Error::new(
                    std::io::ErrorKind::InvalidInput,
                    "generated file paths conflict",
                ),
            ));
        }
        if let Some(parent) = relative.parent() {
            if paths.contains(&layout_path_key(parent)) {
                return Err((
                    relative.to_path_buf(),
                    std::io::Error::new(
                        std::io::ErrorKind::InvalidInput,
                        "generated file path conflicts with an earlier file's parent directory",
                    ),
                ));
            }
        }
        paths.insert(key);
    }
    Ok(())
}

fn layout_path_key(path: &Path) -> String {
    path.components()
        .filter_map(|component| match component {
            std::path::Component::Normal(part) => Some(part.to_string_lossy().to_ascii_lowercase()),
            _ => None,
        })
        .collect::<Vec<_>>()
        .join("/")
}

fn create_project(root: &Path, files: &[(&str, Vec<u8>)]) -> Result<(), (PathBuf, std::io::Error)> {
    validate_layout(files)?;
    fs::create_dir(root).map_err(|error| (root.to_path_buf(), error))?;

    for (relative, contents) in files {
        let path = root.join(relative);
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent).map_err(|error| (parent.to_path_buf(), error))?;
        }
        let mut file = fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&path)
            .map_err(|error| (path.clone(), error))?;
        file.write_all(contents)
            .map_err(|error| (path.clone(), error))?;
        if *relative == "gradlew" {
            make_executable(&file).map_err(|error| (path.clone(), error))?;
        }
    }
    Ok(())
}

#[cfg(unix)]
fn make_executable(file: &fs::File) -> std::io::Result<()> {
    use std::os::unix::fs::PermissionsExt;
    file.set_permissions(fs::Permissions::from_mode(0o755))
}

#[cfg(not(unix))]
fn make_executable(_file: &fs::File) -> std::io::Result<()> {
    Ok(())
}

fn main() {
    let args: Vec<_> = env::args_os().skip(1).collect();
    if args.len() == 1 && (args[0] == "--help" || args[0] == "-h") {
        println!("{USAGE}");
        println!("Generate an Android app project. Use --scene for a GSSH/4 scene, --tv for Nevada Android TV, or --root-button for a D1 preview. The default is a GSSH/1 static-text preview.");
        process::exit(0);
    }
    if args.len() < 2 {
        usage();
    }
    if args.len() == 3 && args[2] == "--scene" {
        generate_scene(&args[0], Path::new(&args[1]));
        return;
    }
    if args.len() == 5 && args[2] == "--tv" && args[3] == "--profile" {
        let profile = args[4].to_str().unwrap_or_else(|| usage());
        generate_tv(&args[0], Path::new(&args[1]), profile);
        return;
    }

    let mut root_button = false;
    let mut initial = BTreeMap::new();
    let mut i = 2;
    while i < args.len() {
        if args[i] == "--root-button" && !root_button {
            root_button = true;
            i += 1;
        } else if args[i] == "--initial" && root_button && i + 1 < args.len() {
            let specification = args[i + 1].to_str().unwrap_or_else(|| {
                eprintln!("initial state must be UTF-8");
                process::exit(2);
            });
            let (key, value) = specification.split_once('=').unwrap_or_else(|| {
                eprintln!("invalid initial state {specification:?}; expected key=type:value");
                process::exit(2);
            });
            let (kind, value) = value.split_once(':').unwrap_or_else(|| {
                eprintln!("invalid initial state {specification:?}; expected key=type:value");
                process::exit(2);
            });
            if key.is_empty() {
                eprintln!("initial state key must not be empty");
                process::exit(2);
            }
            let parsed = match kind {
                "int" => value
                    .parse::<i64>()
                    .map(|value| {
                        if value == i64::MIN {
                            "IntValue(Long.MIN_VALUE)".to_owned()
                        } else {
                            format!("IntValue({value}L)")
                        }
                    })
                    .map_err(|_| "integer initial state must fit signed 64-bit".to_owned()),
                "text" => Ok(format!("TextValue({})", kotlin_string_literal(value))),
                "bool" if value == "true" || value == "false" => Ok(format!("BoolValue({value})")),
                "bool" => Err("boolean initial state must be true or false".to_owned()),
                _ => Err("initial state type must be int, text, or bool".to_owned()),
            }
            .unwrap_or_else(|message| {
                eprintln!("invalid initial state {specification:?}: {message}");
                process::exit(2);
            });
            if initial.insert(key.to_owned(), parsed).is_some() {
                eprintln!("duplicate initial state key {key:?}");
                process::exit(2);
            }
            i += 2;
        } else {
            usage();
        }
    }
    if !root_button && !initial.is_empty() {
        usage();
    }

    let source = fs::read_to_string(&args[0]).unwrap_or_else(|error| {
        eprintln!(
            "could not read scene {}: {error}",
            args[0].to_string_lossy()
        );
        process::exit(1);
    });
    let (preview, runtime, main_activity) = if root_button {
        let preview = emit_android_root_button_preview(&source).unwrap_or_else(|error| {
            eprintln!("scene rejected: {error}");
            process::exit(1);
        });
        let runtime = emit_android_d1_runtime(&source).unwrap_or_else(|error| {
            eprintln!("D1 runtime rejected: {error}");
            process::exit(1);
        });
        validate_initial_state(&source, &initial).unwrap_or_else(|error| {
            eprintln!("initial state rejected: {error}");
            process::exit(1);
        });
        let initial_entries = initial
            .iter()
            .map(|(key, value)| {
                format!(
                    "{} to GoyaD1Runtime.Value.{value}",
                    kotlin_string_literal(key)
                )
            })
            .collect::<Vec<_>>()
            .join(", ");
        let main = format!(
            "package {PACKAGE}\n\nimport android.app.Activity\nimport android.os.Bundle\n\nclass MainActivity : Activity() {{\n    private lateinit var d1: GoyaD1Runtime\n\n    override fun onCreate(savedInstanceState: Bundle?) {{\n        super.onCreate(savedInstanceState)\n        d1 = GoyaD1Runtime(mapOf({initial_entries}))\n        setContentView({BUTTON_CLASS_NAME}(this) {{ actionId ->\n            d1.dispatch(actionId, emptyMap())\n        }})\n    }}\n}}\n"
        );
        (preview, runtime, main)
    } else {
        let preview =
            emit_android_static_text_preview_named(&source, CLASS_NAME).unwrap_or_else(|error| {
                eprintln!("scene rejected: {error}");
                process::exit(1);
            });
        let main = format!("package {PACKAGE}\n\nimport android.app.Activity\nimport android.os.Bundle\n\nclass MainActivity : Activity() {{\n    override fun onCreate(savedInstanceState: Bundle?) {{\n        super.onCreate(savedInstanceState)\n        setContentView({CLASS_NAME}(this))\n    }}\n}}\n");
        (preview, String::new(), main)
    };
    let root = Path::new(&args[1]);
    let preview_name = if root_button {
        BUTTON_CLASS_NAME
    } else {
        CLASS_NAME
    };
    let project_name = if root_button {
        "GoyaRootButtonD1"
    } else {
        "GoyaStaticTextPreview"
    };
    let preview_file = format!("app/src/main/java/dev/goya/preview/{preview_name}.kt");
    let mut files = base_files(project_name);
    files.push((
        preview_file,
        format!("package {PACKAGE}\n\n{preview}").into_bytes(),
    ));
    files.push((
        "app/src/main/java/dev/goya/preview/MainActivity.kt".to_owned(),
        main_activity.into_bytes(),
    ));
    if root_button {
        files.push((
            "app/src/main/java/dev/goya/preview/GoyaD1Runtime.kt".to_owned(),
            format!("package {PACKAGE}\n\n{runtime}").into_bytes(),
        ));
    }
    write_or_exit(root, &files);
}

fn write_or_exit(root: &Path, files: &[(String, Vec<u8>)]) {
    let files: Vec<(&str, Vec<u8>)> = files
        .iter()
        .map(|(path, bytes)| (path.as_str(), bytes.clone()))
        .collect();
    create_project(root, &files).unwrap_or_else(|(path, error)| {
        eprintln!(
            "could not create project output at {} (destination must not already exist): {error}",
            path.display()
        );
        process::exit(1);
    });
}

/// Gradle, wrapper and manifest files shared by every generated project.
fn base_files(project_name: &str) -> Vec<(String, Vec<u8>)> {
    base_files_themed(project_name, "Theme.Material.Light")
}

/// Scene projects use a theme without an action bar: the scene owns the
/// whole window inside the system bars.
fn base_files_themed(project_name: &str, theme: &str) -> Vec<(String, Vec<u8>)> {
    let manifest = format!("<manifest xmlns:android=\"http://schemas.android.com/apk/res/android\"><application android:theme=\"@android:style/{theme}\" android:label=\"Goya preview\" android:allowBackup=\"false\" android:usesCleartextTraffic=\"false\"><activity android:name=\"dev.goya.preview.MainActivity\" android:exported=\"true\"><intent-filter><action android:name=\"android.intent.action.MAIN\"/><category android:name=\"android.intent.category.LAUNCHER\"/></intent-filter></activity></application></manifest>\n");
    base_files_with_manifest(project_name, &manifest)
}

fn base_files_with_manifest(project_name: &str, manifest: &str) -> Vec<(String, Vec<u8>)> {
    vec![
        ("settings.gradle.kts".to_owned(), format!("pluginManagement {{ repositories {{ google(); mavenCentral(); gradlePluginPortal() }} }}\ndependencyResolutionManagement {{ repositoriesMode.set(RepositoriesMode.FAIL_ON_PROJECT_REPOS); repositories {{ google(); mavenCentral() }} }}\nrootProject.name = \"{project_name}\"\ninclude(\":app\")\n").into_bytes()),
        ("build.gradle.kts".to_owned(), ROOT_BUILD.as_bytes().to_vec()),
        ("gradle.properties".to_owned(), GRADLE_PROPERTIES.as_bytes().to_vec()),
        ("gradlew".to_owned(), GRADLEW.to_vec()),
        ("gradlew.bat".to_owned(), GRADLEW_BAT.to_vec()),
        ("gradle/wrapper/gradle-wrapper.jar".to_owned(), WRAPPER_JAR.to_vec()),
        ("gradle/wrapper/gradle-wrapper.properties".to_owned(), WRAPPER_PROPERTIES.to_vec()),
        ("gradle/verification-metadata.xml".to_owned(), VERIFICATION_METADATA.to_vec()),
        ("app/build.gradle.kts".to_owned(), APP_BUILD.as_bytes().to_vec()),
        ("app/src/main/AndroidManifest.xml".to_owned(), manifest.as_bytes().to_vec()),
    ]
}

fn generate_tv(input: &std::ffi::OsStr, root: &Path, profile: &str) {
    let source = fs::read_to_string(input).unwrap_or_else(|error| {
        eprintln!("could not read scene {}: {error}", input.to_string_lossy());
        process::exit(1);
    });
    let project = compile_nevada_project(&source, profile).unwrap_or_else(|error| {
        eprintln!("{error}");
        process::exit(1);
    });
    let mut files = base_files_with_manifest("GoyaNevada", project.manifest);
    files.extend(project.files.into_iter().map(|file| {
        (
            format!("app/src/main/java/dev/goya/preview/{}", file.name),
            file.text.into_bytes(),
        )
    }));
    files.extend([
        (
            "app/src/main/res/drawable-xhdpi/nevada_banner.png".to_owned(),
            project.banner.to_vec(),
        ),
        (
            "app/src/main/res/drawable/nevada_icon.xml".to_owned(),
            project.icon.as_bytes().to_vec(),
        ),
        (
            "aragon-source-map.json".to_owned(),
            project.source_map.to_json().into_bytes(),
        ),
        (
            "nevada-conformance.txt".to_owned(),
            project.conformance.into_bytes(),
        ),
    ]);
    write_or_exit(root, &files);
}

/// `--scene`: compile a GSSH/4 scene with the Aragon scene compiler.
fn generate_scene(input: &std::ffi::OsStr, root: &Path) {
    let source = fs::read_to_string(input).unwrap_or_else(|error| {
        eprintln!("could not read scene {}: {error}", input.to_string_lossy());
        process::exit(1);
    });
    let scene = compile_android_scene(&source).unwrap_or_else(|error| {
        eprintln!("scene rejected at bytes {error}");
        process::exit(1);
    });
    let mut files = base_files_themed("GoyaScene", "Theme.Material.Light.NoActionBar");
    for file in &scene.files {
        files.push((
            format!("app/src/main/java/dev/goya/preview/{}", file.name),
            file.text.clone().into_bytes(),
        ));
    }
    files.push((
        "app/src/main/java/dev/goya/preview/MainActivity.kt".to_owned(),
        format!("package {PACKAGE}\n\nimport android.app.Activity\nimport android.os.Bundle\nimport android.widget.Toast\n\nclass MainActivity : Activity() {{\n    override fun onCreate(savedInstanceState: Bundle?) {{\n        super.onCreate(savedInstanceState)\n        setContentView(GoyaSceneView(this) {{ message -> Toast.makeText(this, message, Toast.LENGTH_LONG).show() }})\n    }}\n}}\n").into_bytes(),
    ));
    files.push((
        "aragon-source-map.json".to_owned(),
        scene.source_map.to_json().into_bytes(),
    ));
    write_or_exit(root, &files);
    // ESCENE generation (GOYA-ESCENE-001 §6.2): on by default, failure is a
    // warning that never invalidates the project generation (ESC-INV-012).
    match goya_sdk::escene::generate_for_source(
        &source,
        Path::new(input),
        root,
        goya_sdk::escene::AragonTarget::Android,
        &goya_sdk::AndroidSceneOptions::default(),
        true,
    ) {
        Ok(goya_sdk::escene::EsceneGeneration::Generated(path)) => {
            println!("escene: {}", path.display());
        }
        Ok(goya_sdk::escene::EsceneGeneration::Skipped(_)) => {}
        Err(error) => {
            eprintln!("warning: escene generation failed (project unaffected): {error}")
        }
    }
}

fn kotlin_string_literal(value: &str) -> String {
    let mut output = String::from("\"");
    for character in value.chars() {
        match character {
            '"' => output.push_str("\\\""),
            '\\' => output.push_str("\\\\"),
            '$' => output.push_str("\\$"),
            '\n' => output.push_str("\\n"),
            '\r' => output.push_str("\\r"),
            '\t' => output.push_str("\\t"),
            c if c.is_control() || !c.is_ascii() => {
                let mut units = [0u16; 2];
                for unit in c.encode_utf16(&mut units).iter() {
                    output.push_str(&format!("\\u{unit:04x}"));
                }
            }
            c => output.push(c),
        }
    }
    output.push('"');
    output
}

fn validate_initial_state(source: &str, initial: &BTreeMap<String, String>) -> Result<(), String> {
    let scene = goya_lang::parse_strict(source)
        .map_err(|error| error.to_string())?
        .scene;
    let mut schema = BTreeMap::new();
    for declaration in &scene.interactions {
        for key in declaration
            .state_reads
            .iter()
            .chain(&declaration.state_writes)
        {
            if let Some(existing) = schema.insert(key.name.clone(), key.value_type) {
                if existing != key.value_type {
                    return Err(format!("conflicting state types for {:?}", key.name));
                }
            }
        }
    }
    if initial.len() != schema.len() {
        return Err(format!(
            "expected explicit values for exactly these state keys: {}",
            schema.keys().cloned().collect::<Vec<_>>().join(", ")
        ));
    }
    for (key, kind) in schema {
        let value = initial
            .get(&key)
            .ok_or_else(|| format!("missing explicit value for state key {key:?}"))?;
        let expected = match kind {
            goya_lang::InteractionType::Int => "IntValue(",
            goya_lang::InteractionType::Text => "TextValue(",
            goya_lang::InteractionType::Bool => "BoolValue(",
        };
        if !value.starts_with(expected) {
            return Err(format!("state key {key:?} requires type {kind:?}"));
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::create_project;
    use std::sync::atomic::{AtomicUsize, Ordering};

    static NEXT: AtomicUsize = AtomicUsize::new(0);

    #[test]
    fn rejects_conflicting_generated_paths_before_creating_output() {
        let root = std::env::temp_dir().join(format!(
            "goya-android-project-writer-{}-{}",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        ));
        let files = [
            ("first.txt", b"would be written".to_vec()),
            ("block", b"file".to_vec()),
            ("block/child.txt", b"conflicts with file".to_vec()),
        ];

        let result = create_project(&root, &files);
        assert!(result.is_err());
        assert!(!root.exists());
    }
}
