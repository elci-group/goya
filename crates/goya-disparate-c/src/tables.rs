//! Classification tables: which headers mean which framework, and which
//! calls into a framework or libc become elements of their own.
//!
//! A call is attributed to a framework by the header that declares the
//! callee, never by its name alone. A project function named `DrawText` is a
//! project function.

use goya_fair::ElementKind;

/// The framework a header belongs to, from its path as included or as
/// clang resolved it.
pub fn framework_of_header(path: &str) -> Option<&'static str> {
    let base = path.rsplit('/').next().unwrap_or(path);
    let has = |dir: &str| path.contains(&format!("{dir}/"));
    Some(match base {
        "raylib.h" | "rlgl.h" | "raymath.h" => "raylib",
        "raygui.h" => "raygui",
        _ if has("SDL3") => "sdl3",
        _ if has("SDL2") => "sdl2",
        "SDL.h" => "sdl",
        "cairo.h" => "cairo",
        "gtk.h" if has("gtk") => "gtk",
        "lvgl.h" => "lvgl",
        "obs.h" | "obs-module.h" => "libobs",
        "gl.h" if has("GL") => "opengl",
        "avcodec.h" | "avformat.h" | "avutil.h" | "swscale.h" => "ffmpeg",
        "windows.h" => "win32",
        _ => return None,
    })
}

/// What a call becomes: an element kind, and for `unknown`, the observed tag.
pub struct CallClass {
    pub kind: ElementKind,
    pub observed: Option<&'static str>,
    pub framework: &'static str,
}

const RAYLIB_WINDOW: &[&str] = &[
    "InitWindow",
    "CloseWindow",
    "WindowShouldClose",
    "IsWindowReady",
    "SetTargetFPS",
    "BeginDrawing",
    "EndDrawing",
    "SetWindowTitle",
    "SetWindowSize",
    "SetWindowPosition",
    "ToggleFullscreen",
    "SetConfigFlags",
    "SetExitKey",
    "GetScreenWidth",
    "GetScreenHeight",
];

const RAYLIB_FILES: &[&str] = &[
    "LoadFileData",
    "LoadFileText",
    "SaveFileData",
    "SaveFileText",
    "FileExists",
    "DirectoryExists",
    "LoadDirectoryFiles",
    "LoadTexture",
    "LoadImage",
    "LoadFont",
    "LoadFontEx",
    "LoadSound",
    "LoadMusicStream",
    "LoadWave",
    "LoadModel",
    "LoadShader",
    "ExportImage",
    "TakeScreenshot",
];

const LIBC_FILES: &[&str] = &[
    "fopen", "freopen", "fclose", "fread", "fwrite", "fgets", "fputs", "fgetc", "fputc", "fprintf",
    "fscanf", "fseek", "ftell", "remove", "rename", "tmpfile", "open", "openat", "read", "write",
    "close", "unlink", "mkdir", "rmdir", "opendir", "readdir", "closedir", "stat", "lstat",
];

const LIBC_PROCESSES: &[&str] = &[
    "system",
    "popen",
    "pclose",
    "fork",
    "vfork",
    "execv",
    "execve",
    "execvp",
    "execl",
    "execle",
    "execlp",
    "posix_spawn",
    "posix_spawnp",
    "CreateProcessA",
    "CreateProcessW",
];

const LIBC_OS: &[&str] = &["getenv", "setenv", "unsetenv", "putenv", "dlopen", "dlsym"];

/// Classifies a call to `name` declared in `header` (outside project source).
pub fn classify(name: &str, header: Option<&str>) -> Option<CallClass> {
    let framework = header.and_then(framework_of_header);
    let class = |kind, observed, framework| {
        Some(CallClass {
            kind,
            observed,
            framework,
        })
    };
    match framework {
        Some("raygui") if name.starts_with("Gui") => class(ElementKind::Component, None, "raygui"),
        Some(fw @ ("raylib" | "raygui")) => {
            if RAYLIB_WINDOW.contains(&name) {
                class(ElementKind::WindowLifecycle, None, fw)
            } else if RAYLIB_FILES.contains(&name) {
                class(ElementKind::FilesystemOperation, None, fw)
            } else if name.starts_with("Draw") || name == "ClearBackground" {
                class(ElementKind::Unknown, Some("raylib_draw_call"), fw)
            } else if [
                "IsKey",
                "IsMouse",
                "GetMouse",
                "GetKey",
                "GetChar",
                "IsGesture",
                "GetTouch",
                "IsGamepad",
            ]
            .iter()
            .any(|p| name.starts_with(p))
            {
                class(ElementKind::Unknown, Some("raylib_input_query"), fw)
            } else {
                class(ElementKind::Unknown, Some("raylib_call"), fw)
            }
        }
        Some(_) => None,
        None => {
            if LIBC_FILES.contains(&name) {
                class(ElementKind::FilesystemOperation, None, "libc")
            } else if LIBC_PROCESSES.contains(&name) {
                class(ElementKind::ChildProcess, None, "libc")
            } else if LIBC_OS.contains(&name) {
                class(ElementKind::OsApiCall, None, "libc")
            } else {
                None
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn headers() {
        assert_eq!(
            framework_of_header("../../c-sysroot/raylib.h"),
            Some("raylib")
        );
        assert_eq!(framework_of_header("SDL2/SDL.h"), Some("sdl2"));
        assert_eq!(framework_of_header("gtk/gtk.h"), Some("gtk"));
        assert_eq!(framework_of_header("gtk.h"), None);
        assert_eq!(framework_of_header("stdio.h"), None);
    }

    #[test]
    fn calls_are_classified_by_declaring_header() {
        let k = |n, h| classify(n, h).map(|c| (c.kind, c.observed));
        assert_eq!(
            k("DrawText", Some("raylib.h")),
            Some((ElementKind::Unknown, Some("raylib_draw_call")))
        );
        assert_eq!(
            k("GuiButton", Some("x/raygui.h")),
            Some((ElementKind::Component, None))
        );
        assert_eq!(
            k("InitWindow", Some("raylib.h")),
            Some((ElementKind::WindowLifecycle, None))
        );
        assert_eq!(
            k("IsKeyPressed", Some("raylib.h")),
            Some((ElementKind::Unknown, Some("raylib_input_query")))
        );
        assert_eq!(
            k("fopen", Some("/usr/include/stdio.h")),
            Some((ElementKind::FilesystemOperation, None))
        );
        assert_eq!(k("system", None), Some((ElementKind::ChildProcess, None)));
        assert!(k("DrawText", None).is_none());
        assert!(classify("SDL_Init", Some("SDL2/SDL.h")).is_none());
    }
}
