//! The C++ Pollo core against the Rust reference: frame parity, parser
//! agreement on mutated bundles (under ASan/UBSan), action traces and
//! transactional reload. These are host tests: they say nothing about a
//! console.

use paella::bundle::{Bundle, Button, Op, Sprite, NONE};
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::OnceLock;

fn crate_dir() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
}

fn scratch(name: &str) -> PathBuf {
    let d = PathBuf::from(env!("CARGO_TARGET_TMPDIR"))
        .join("pollo-host")
        .join(name);
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(&d).unwrap();
    d
}

/// pollo-host built once with g++ and the sanitizers.
fn host() -> &'static Path {
    static EXE: OnceLock<PathBuf> = OnceLock::new();
    EXE.get_or_init(|| {
        let dir = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("pollo-host-bin");
        std::fs::create_dir_all(&dir).unwrap();
        let info = dir.join("build_info.cpp");
        std::fs::write(&info, "#include \"pollo.hpp\"\nnamespace pollo {\nconst char* const kInputsId = \"test\";\nconst char* const kTitle = \"test\";\nconst char* const kBundleSha256 = \"\";\nconst unsigned long kBundleSize = 0UL;\n}\n").unwrap();
        let exe = dir.join("pollo-host-asan");
        let p = crate_dir().join("pollo");
        let st = Command::new("c++")
            .args(["-std=c++17", "-Wall", "-Wextra", "-Werror", "-O1", "-g", "-fno-omit-frame-pointer", "-fsanitize=address,undefined", "-fno-sanitize-recover=all"])
            .arg("-I").arg(p.join("core"))
            .args(["core/bundle.cpp", "core/compose.cpp", "core/runtime.cpp", "core/sha256.cpp", "host/host_main.cpp"].iter().map(|s| p.join(s)))
            .arg(&info).arg("-o").arg(&exe)
            .status().expect("c++ must be installed for the host tests");
        assert!(st.success(), "pollo-host did not compile");
        exe
    })
}

fn run(args: &[&str]) -> (i32, String, String) {
    let out = Command::new(host())
        .args(args)
        .env("ASAN_OPTIONS", "detect_leaks=1:abort_on_error=0")
        .output()
        .unwrap();
    (
        out.status.code().unwrap_or(-1),
        String::from_utf8_lossy(&out.stdout).into_owned(),
        String::from_utf8_lossy(&out.stderr).into_owned(),
    )
}

/// A small bundle exercising every record kind, fractional rect edges,
/// partial alpha and a sprite that hangs off the frame.
fn sample() -> Bundle {
    let ring = |w: u32, h: u32| {
        let mut px = vec![0u8; (w * h * 4) as usize];
        for y in 0..h {
            for x in 0..w {
                if x == 0 || y == 0 || x == w - 1 || y == h - 1 {
                    let i = ((y * w + x) * 4) as usize;
                    px[i..i + 4].copy_from_slice(&[255, 255, 255, 255]);
                }
            }
        }
        px
    };
    let glyph: Vec<u8> = (0..(5 * 3))
        .flat_map(|i| {
            let a = (i * 17 % 256) as u8;
            [a / 2, a / 3, 0, a]
        })
        .collect();
    Bundle {
        width: 96,
        height: 48,
        ops: vec![
            Op::Rect {
                rect: [0.0, 0.0, 96.0, 48.0],
                rgba: [24, 28, 40, 255],
            },
            Op::Rect {
                rect: [4.25, 4.5, 40.75, 30.0],
                rgba: [232, 170, 36, 255],
            },
            Op::Rect {
                rect: [50.5, 4.0, 90.0, 30.33],
                rgba: [196, 40, 32, 200],
            },
            Op::Sprite {
                index: 1,
                alpha: 0.75,
            },
            Op::Rect {
                rect: [-3.0, 40.0, 120.0, 60.0],
                rgba: [10, 200, 90, 77],
            },
            Op::Sprite {
                index: 2,
                alpha: 1.0,
            },
        ],
        sprites: vec![
            Sprite {
                x: 2,
                y: 2,
                w: 41,
                h: 30,
                pixels: ring(41, 30),
            },
            Sprite {
                x: 10,
                y: 10,
                w: 5,
                h: 3,
                pixels: glyph,
            },
            Sprite {
                x: 92,
                y: 44,
                w: 8,
                h: 8,
                pixels: ring(8, 8),
            },
        ],
        buttons: vec![
            Button {
                name: "left".into(),
                iden: Some("Left — first".into()),
                rect: [4, 4, 41, 30],
                focus_sprite: 0,
                focus_insert: 2,
                nav: [NONE, NONE, NONE, 1],
            },
            Button {
                name: "right".into(),
                iden: None,
                rect: [50, 4, 90, 30],
                focus_sprite: 0,
                focus_insert: 6,
                nav: [NONE, NONE, 0, NONE],
            },
        ],
        initial_focus: 0,
    }
}

fn frame(dir: &Path, bundle: &Path, events: &str) -> (Vec<u8>, i64) {
    let f = dir.join("frame.rgba");
    let (rc, out, err) = run(&[
        "--any-bundle",
        "--bundle",
        bundle.to_str().unwrap(),
        "--events",
        events,
        "--frame",
        f.to_str().unwrap(),
    ]);
    assert_eq!(rc, 0, "pollo-host failed: {err}");
    let last: serde_json::Value = serde_json::from_str(out.lines().last().unwrap()).unwrap();
    (
        std::fs::read(f).unwrap(),
        last["final_focus"].as_i64().unwrap(),
    )
}

#[test]
fn cxx_compose_is_bit_identical_to_the_rust_reference() {
    let dir = scratch("parity");
    let b = sample();
    let path = dir.join("s.pscn");
    std::fs::write(&path, b.encode().unwrap()).unwrap();
    for events in ["", "R", "R,L", "PD:60:10,PU:60:10"] {
        let (got, focus) = frame(&dir, &path, events);
        let want = b.compose(usize::try_from(focus).ok());
        assert_eq!(got.len(), want.len());
        let diff = got.iter().zip(&want).filter(|(a, b)| a != b).count();
        assert_eq!(diff, 0, "events {events:?}: {diff} bytes differ");
    }
}

#[test]
fn the_lowered_fixture_scene_matches_byte_for_byte() {
    // The real lowering path, on the packaged fixture: every focus state.
    let font = std::fs::read("/usr/share/fonts/truetype/dejavu/DejaVuSans.ttf")
        .expect("fixture font (fonts-dejavu-core) must be installed");
    let src =
        std::fs::read_to_string(crate_dir().join("fixtures/minimal-scene/app.gscene")).unwrap();
    let admitted = paella::frontend::admit("app.gscene", &src).unwrap();
    let lowered = paella::lower::lower(&admitted, &font).unwrap();
    let b = Bundle::decode(&lowered.bytes).unwrap();
    let dir = scratch("fixture");
    let path = dir.join("scene.pscn");
    std::fs::write(&path, &lowered.bytes).unwrap();
    let mut seen = std::collections::BTreeSet::new();
    for events in ["", "R", "R,R", "D", "R,R,D,U"] {
        let (got, focus) = frame(&dir, &path, events);
        seen.insert(focus);
        let want = b.compose(usize::try_from(focus).ok());
        assert!(got == want, "events {events:?}: frames differ");
    }
    assert_eq!(seen.len(), 4, "every button was focused: {seen:?}");
}

/// Deterministic xorshift, so a failure reproduces.
struct Rng(u64);
impl Rng {
    fn next(&mut self) -> u64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        self.0
    }
}

#[test]
fn both_parsers_agree_on_mutated_bundles_and_never_fault() {
    let dir = scratch("fuzz");
    let good = sample().encode().unwrap();
    let mut rng = Rng(0x5eed_9a11a);
    let mut files = Vec::new();
    let mut want = String::new();
    let mut push = |bytes: Vec<u8>, files: &mut Vec<PathBuf>| {
        let p = dir.join(format!("m{:04}.pscn", files.len()));
        want.push(if Bundle::decode(&bytes).is_ok() {
            'A'
        } else {
            'R'
        });
        std::fs::write(&p, bytes).unwrap();
        files.push(p);
    };
    push(good.clone(), &mut files);
    // Names that are not UTF-8 (lone continuation, overlong, surrogate, >U+10FFFF).
    for bad in [
        &[0x80u8][..],
        &[0xC0, 0xAF],
        &[0xED, 0xA0, 0x80],
        &[0xF4, 0x90, 0x80, 0x80],
        &[0xE2, 0x82],
    ] {
        let mut b = sample();
        b.buttons[0].name = String::new();
        let mut bytes = b.encode().unwrap();
        // Splice the raw bytes over the start of the iden string, same length.
        let st_off = u32::from_le_bytes(bytes[44..48].try_into().unwrap()) as usize;
        bytes[st_off..st_off + bad.len()].copy_from_slice(bad);
        push(bytes, &mut files);
    }
    for n in (0..good.len()).step_by(7) {
        push(good[..n].to_vec(), &mut files);
    }
    // Every header and record byte, flipped two ways; then random mutants.
    let records_end = good.len()
        - sample()
            .sprites
            .iter()
            .map(|s| s.pixels.len())
            .sum::<usize>();
    for i in 0..records_end {
        for x in [0x01u8, 0xff] {
            let mut m = good.clone();
            m[i] ^= x;
            push(m, &mut files);
        }
    }
    for _ in 0..1500 {
        let mut m = good.clone();
        for _ in 0..(1 + rng.next() % 4) {
            let i = (rng.next() as usize) % m.len();
            m[i] = rng.next() as u8;
        }
        if rng.next().is_multiple_of(5) {
            let at = (rng.next() as usize) % 64;
            m[at..at + 4].copy_from_slice(&u32::MAX.to_le_bytes()[..]);
        }
        push(m, &mut files);
    }
    let mut verdicts = String::new();
    for chunk in files.chunks(400) {
        let mut args: Vec<&str> = vec!["--parse-only"];
        args.extend(chunk.iter().map(|p| p.to_str().unwrap()));
        let (rc, out, err) = run(&args);
        assert_eq!(rc, 0, "sanitizer or crash: {err}");
        let v: serde_json::Value = serde_json::from_str(out.trim()).unwrap();
        verdicts.push_str(v["verdicts"].as_str().unwrap());
    }
    let disagreements: Vec<usize> = want
        .chars()
        .zip(verdicts.chars())
        .enumerate()
        .filter(|(_, (a, b))| a != b)
        .map(|(i, _)| i)
        .collect();
    assert!(
        disagreements.is_empty(),
        "Rust and C++ disagree on {} of {} inputs, first {:?}",
        disagreements.len(),
        files.len(),
        &disagreements[..disagreements.len().min(5)]
    );
    assert!(want.contains('A') && want.contains('R'));
}

fn traces(out: &str) -> Vec<serde_json::Value> {
    out.lines()
        .map(|l| serde_json::from_str(l).unwrap())
        .collect()
}

#[test]
fn pad_and_pointer_traces_follow_one_action_model() {
    let dir = scratch("trace");
    let path = dir.join("s.pscn");
    std::fs::write(&path, sample().encode().unwrap()).unwrap();
    let (rc, out, err) = run(&[
        "--any-bundle",
        "--bundle",
        path.to_str().unwrap(),
        "--events",
        "R,X,L,O,PD:60:10,PU:60:10,PD:10:10,PU:70:10,PD:60:10,PC,PU:60:10,PD:1:47,PU:1:47",
    ]);
    assert_eq!(rc, 0, "{err}");
    let t = traces(&out);
    let kinds: Vec<(String, String, String)> = t
        .iter()
        .filter_map(|v| {
            Some((
                v["kind"].as_str()?.to_string(),
                v["button"].as_str().unwrap_or("").to_string(),
                v["device"].as_str().unwrap_or("").to_string(),
            ))
        })
        .collect();
    let want: Vec<(String, String, String)> = [
        ("load", "", "loader"),
        ("focus", "right", "host-script"),
        ("activate", "right", "host-script"),
        ("focus", "left", "host-script"),
        ("cancel", "left", "host-script"),
        ("focus", "right", "pointer"),
        ("activate", "right", "pointer"), // tap on the right button
        ("focus", "left", "pointer"),
        ("cancel", "left", "pointer"), // pressed left, released on right
        ("focus", "right", "pointer"),
        ("cancel", "right", "pointer"), // pointer cancelled: no activation
                                        // a press on no button changes nothing and activates nothing
    ]
    .iter()
    .map(|(k, b, d)| (k.to_string(), b.to_string(), d.to_string()))
    .collect();
    assert_eq!(kinds, want, "trace was {out}");
    assert_eq!(t.last().unwrap()["final_focus"], 1);
}

#[test]
fn reload_is_transactional() {
    let dir = scratch("reload");
    let good = sample().encode().unwrap();
    let a = dir.join("a.pscn");
    std::fs::write(&a, &good).unwrap();
    let trunc = dir.join("trunc.pscn");
    std::fs::write(&trunc, &good[..good.len() / 2]).unwrap();
    let junk = dir.join("junk.pscn");
    std::fs::write(&junk, b"PSCN\x01\x00\x00\x00 not really").unwrap();
    let mut other = sample();
    other.buttons.truncate(1);
    other.buttons[0].nav = [NONE; 4];
    other.ops.truncate(3);
    let b = dir.join("b.pscn");
    std::fs::write(&b, other.encode().unwrap()).unwrap();
    let f = dir.join("frame.rgba");
    let mut args = vec![
        "--any-bundle",
        "--bundle",
        a.to_str().unwrap(),
        "--events",
        "R",
        "--frame",
        f.to_str().unwrap(),
    ];
    // 100 reloads: malformed ones must keep the scene, focus and generation.
    let names: Vec<String> = (0..100)
        .map(|i| {
            if i % 2 == 0 {
                trunc.display().to_string()
            } else {
                junk.display().to_string()
            }
        })
        .collect();
    for n in &names {
        args.push("--reload");
        args.push(n);
    }
    let (rc, out, err) = run(&args);
    assert_eq!(rc, 0, "{err}");
    let t = traces(&out);
    assert_eq!(
        t.iter().filter(|v| v["kind"] == "load-refused").count(),
        100
    );
    let last = t.last().unwrap();
    assert_eq!(
        (last["final_focus"].as_i64(), last["generation"].as_i64()),
        (Some(1), Some(1))
    );
    assert!(
        std::fs::read(&f).unwrap() == sample().compose(Some(1)),
        "the last valid scene is still shown"
    );
    // A valid reload replaces the scene and clamps focus into it.
    let (rc, out, _) = run(&[
        "--any-bundle",
        "--bundle",
        a.to_str().unwrap(),
        "--events",
        "R",
        "--reload",
        b.to_str().unwrap(),
        "--frame",
        f.to_str().unwrap(),
    ]);
    assert_eq!(rc, 0);
    let last = traces(&out).pop().unwrap();
    assert_eq!(last["generation"], 2);
    let focus = last["final_focus"].as_i64().unwrap();
    assert!(std::fs::read(&f).unwrap() == other.compose(usize::try_from(focus).ok()));
}

#[test]
fn a_bundle_that_does_not_match_the_build_is_refused() {
    let dir = scratch("binding");
    let path = dir.join("s.pscn");
    std::fs::write(&path, sample().encode().unwrap()).unwrap();
    // Without --any-bundle the build's own hash binding applies ("" here).
    let (rc, _, err) = run(&["--bundle", path.to_str().unwrap()]);
    assert_eq!(rc, 3, "{err}");
}
