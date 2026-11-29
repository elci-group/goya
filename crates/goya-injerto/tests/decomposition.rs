use goya_injerto::{analyse, android, hash, Limits};
use std::{
    io::{Cursor, Write},
    process::Command,
};

#[test]
fn utf16_string_pool() {
    let original = manifest(None, "demo.app");
    let pool_len = u32::from_le_bytes(original[12..16].try_into().unwrap()) as usize;
    let values = [
        "manifest",
        "package",
        "demo.app",
        "http://schemas.android.com/apk/res/android",
        "versionCode",
        "uses-permission",
        "name",
        "android.permission.INTERNET",
        "split",
    ];
    let start = 28 + values.len() * 4;
    let mut pool = chunk(1, 28, start);
    w32(&mut pool, 8, values.len());
    w32(&mut pool, 20, start);
    for (i, s) in values.iter().enumerate() {
        let offset = pool.len() - start;
        w32(&mut pool, 28 + i * 4, offset);
        let units: Vec<_> = s.encode_utf16().collect();
        pool.extend_from_slice(&(units.len() as u16).to_le_bytes());
        for unit in units {
            pool.extend_from_slice(&unit.to_le_bytes());
        }
        pool.extend_from_slice(&[0, 0]);
    }
    while !pool.len().is_multiple_of(4) {
        pool.push(0);
    }
    let len = pool.len();
    w32(&mut pool, 4, len);
    let mut xml = chunk(3, 8, 8);
    xml.extend(pool);
    xml.extend_from_slice(&original[8 + pool_len..]);
    let len = xml.len();
    w32(&mut xml, 4, len);
    let m = android::manifest(&xml).unwrap();
    assert_eq!(m.package, "demo.app");
    assert!(m.permissions.contains("android.permission.INTERNET"));
}

#[test]
fn malformed_inputs_do_not_panic() {
    let xml = manifest(None, "demo.app");
    let d = dex();
    // Fixed mutations are reproducible, with no fuzzer or random dependency.
    for sample in [&xml, &d] {
        for i in 0..sample.len() {
            let mut changed = sample.clone();
            changed[i] ^= 0xff;
            let _ = if sample.len() == xml.len() {
                android::manifest(&changed).map(|_| ())
            } else {
                android::dex(&changed).map(|_| ())
            };
        }
    }
}

#[test]
fn zip_end_record_budget_and_truncation() {
    let b = basic();
    for n in [0, 1, 10, b.len() - 1] {
        assert!(analyse(&[b[..n].to_vec()], Limits::default()).is_err());
    }
    let mut changed = b.clone();
    let eocd = changed.len() - 22;
    w16(&mut changed, eocd + 10, 65535);
    assert!(analyse(&[changed], Limits::default()).is_err());
}

fn w16(b: &mut [u8], p: usize, v: usize) {
    b[p..p + 2].copy_from_slice(&(v as u16).to_le_bytes());
}
fn w32(b: &mut [u8], p: usize, v: usize) {
    b[p..p + 4].copy_from_slice(&(v as u32).to_le_bytes());
}
fn chunk(t: usize, h: usize, n: usize) -> Vec<u8> {
    let mut b = vec![0; n];
    w16(&mut b, 0, t);
    w16(&mut b, 2, h);
    w32(&mut b, 4, n);
    b
}
// Independent wire-format fixtures; no Android application or build script is executed.
fn manifest(split: Option<&str>, package: &str) -> Vec<u8> {
    let mut pool = vec![
        "manifest",
        "package",
        package,
        "http://schemas.android.com/apk/res/android",
        "versionCode",
        "uses-permission",
        "name",
        "android.permission.INTERNET",
        "split",
    ];
    if let Some(s) = split {
        pool.push(s);
    }
    let start = 28 + pool.len() * 4;
    let mut sp = chunk(1, 28, start);
    w32(&mut sp, 8, pool.len());
    w32(&mut sp, 16, 0x100);
    w32(&mut sp, 20, start);
    for (i, s) in pool.iter().enumerate() {
        let off = sp.len() - start;
        w32(&mut sp, 28 + i * 4, off);
        sp.push(s.len() as u8);
        sp.push(s.len() as u8);
        sp.extend_from_slice(s.as_bytes());
        sp.push(0);
    }
    while !sp.len().is_multiple_of(4) {
        sp.push(0);
    }
    let len = sp.len();
    w32(&mut sp, 4, len);
    fn element(name: usize, attrs: &[(usize, usize, u8, usize)]) -> Vec<u8> {
        let mut b = chunk(0x102, 16, 36 + 20 * attrs.len());
        w32(&mut b, 16, 0xffffffff);
        w32(&mut b, 20, name);
        w16(&mut b, 24, 20);
        w16(&mut b, 26, 20);
        w16(&mut b, 28, attrs.len());
        for (i, (ns, name, t, data)) in attrs.iter().enumerate() {
            let a = 36 + i * 20;
            w32(&mut b, a, *ns);
            w32(&mut b, a + 4, *name);
            w32(&mut b, a + 8, 0xffffffff);
            w16(&mut b, a + 12, 8);
            b[a + 15] = *t;
            w32(&mut b, a + 16, *data);
        }
        b
    }
    fn end(name: usize) -> Vec<u8> {
        let mut b = chunk(0x103, 16, 24);
        w32(&mut b, 16, 0xffffffff);
        w32(&mut b, 20, name);
        b
    }
    let mut attrs = vec![(0xffffffff, 1, 3, 2), (3, 4, 0x10, 42)];
    if split.is_some() {
        attrs.push((0xffffffff, 8, 3, 9));
    }
    let mut xml = chunk(3, 8, 8);
    xml.extend(sp);
    xml.extend(element(0, &attrs));
    xml.extend(element(5, &[(3, 6, 3, 7)]));
    xml.extend(end(5));
    xml.extend(end(0));
    let n = xml.len();
    w32(&mut xml, 4, n);
    xml
}
fn dex() -> Vec<u8> {
    let names = ["Ldemo/Main;", "Ljava/lang/Object;"];
    let mut b = vec![0; 160];
    b[..8].copy_from_slice(b"dex\n035\0");
    w32(&mut b, 36, 112);
    w32(&mut b, 40, 0x12345678);
    w32(&mut b, 56, 2);
    w32(&mut b, 60, 112);
    w32(&mut b, 64, 2);
    w32(&mut b, 68, 120);
    w32(&mut b, 124, 1);
    w32(&mut b, 96, 1);
    w32(&mut b, 100, 128);
    for (i, s) in names.iter().enumerate() {
        let p = b.len();
        w32(&mut b, 112 + i * 4, p);
        b.push(s.len() as u8);
        b.extend_from_slice(s.as_bytes());
        b.push(0);
    }
    let n = b.len();
    w32(&mut b, 32, n);
    b
}
fn apk(entries: Vec<(&str, Vec<u8>)>) -> Vec<u8> {
    let mut w = zip::ZipWriter::new(Cursor::new(Vec::new()));
    for (name, bytes) in entries {
        w.start_file(
            name,
            zip::write::SimpleFileOptions::default()
                .compression_method(zip::CompressionMethod::Deflated),
        )
        .unwrap();
        w.write_all(&bytes).unwrap();
    }
    w.finish().unwrap().into_inner()
}
fn basic() -> Vec<u8> {
    apk(vec![
        ("AndroidManifest.xml", manifest(None, "demo.app")),
        ("classes.dex", dex()),
        ("resources.arsc", vec![2, 0, 12, 0]),
        ("res/layout/main.xml", vec![1, 2, 3]),
        ("lib/arm64-v8a/libdemo.so", vec![0x7f, b'E', b'L', b'F']),
    ])
}

#[test]
fn inventory_and_exact_artifacts() {
    let bytes = basic();
    let a = analyse(std::slice::from_ref(&bytes), Limits::default()).unwrap();
    let p = &a.report.apks[0];
    assert_eq!(p.sha256, hash(&bytes));
    assert_eq!(p.manifest.package, "demo.app");
    assert_eq!(p.manifest.version_code.as_deref(), Some("42"));
    assert!(p
        .manifest
        .permissions
        .contains("android.permission.INTERNET"));
    assert_eq!(a.report.compatibility, "not_assessed");
    assert!(a.report.external_types.contains("Ljava/lang/Object;"));
    assert!(!a.report.external_types.contains("Ldemo/Main;"));
    assert!(a
        .report
        .native_libraries
        .contains("lib/arm64-v8a/libdemo.so"));
    for e in &p.entries {
        let (_, bytes) = a
            .artifacts
            .iter()
            .find(|(name, _)| name == &e.artifact)
            .unwrap();
        assert_eq!(e.sha256, hash(bytes));
        assert_eq!(e.size, bytes.len());
    }
    assert_eq!(
        a.artifacts.iter().find(|(_, b)| b == &dex()).unwrap().1,
        dex()
    );
}
#[test]
fn split_set_and_order_determinism() {
    let base = basic();
    let split = apk(vec![(
        "AndroidManifest.xml",
        manifest(Some("config.en"), "demo.app"),
    )]);
    let a = analyse(&[base.clone(), split.clone()], Limits::default()).unwrap();
    let b = analyse(&[split.clone(), base.clone()], Limits::default()).unwrap();
    assert_eq!(
        serde_json::to_vec(&a.report).unwrap(),
        serde_json::to_vec(&b.report).unwrap()
    );
    assert_eq!(a.artifacts, b.artifacts);
    assert!(analyse(&[split], Limits::default())
        .unwrap_err_string()
        .contains("base"));
    assert!(analyse(&[base.clone(), base], Limits::default())
        .unwrap_err_string()
        .contains("duplicate"));
}
trait ErrorText {
    fn unwrap_err_string(self) -> String;
}
impl ErrorText for goya_injerto::Result<goya_injerto::Analysis> {
    fn unwrap_err_string(self) -> String {
        match self {
            Err(e) => e,
            Ok(_) => panic!("expected refusal"),
        }
    }
}
#[test]
fn reject_mismatched_splits() {
    let other = apk(vec![(
        "AndroidManifest.xml",
        manifest(Some("feature"), "other.app"),
    )]);
    assert!(analyse(&[basic(), other], Limits::default()).is_err());
}
#[test]
fn reject_traversal_and_case_collisions() {
    for path in [
        "../escape",
        "/absolute",
        "a/../b",
        "a\\b",
        "C:/escape",
        "a//b",
        "a/./b",
    ] {
        let b = apk(vec![
            ("AndroidManifest.xml", manifest(None, "demo.app")),
            (path, vec![]),
        ]);
        assert!(analyse(&[b], Limits::default()).is_err(), "{path}");
    }
    let b = apk(vec![
        ("AndroidManifest.xml", manifest(None, "demo.app")),
        ("assets/X", vec![]),
        ("assets/x", vec![]),
    ]);
    assert!(analyse(&[b], Limits::default()).is_err());
}
#[test]
fn enforce_budgets() {
    let b = basic();
    for l in [
        Limits {
            max_entries: 1,
            ..Limits::default()
        },
        Limits {
            max_entry_bytes: 10,
            ..Limits::default()
        },
        Limits {
            max_total_bytes: 10,
            ..Limits::default()
        },
        Limits {
            max_archive_bytes: 10,
            ..Limits::default()
        },
        Limits {
            max_apks: 0,
            ..Limits::default()
        },
    ] {
        assert!(analyse(std::slice::from_ref(&b), l).is_err());
    }
    let bomb = apk(vec![
        ("AndroidManifest.xml", manifest(None, "demo.app")),
        ("assets/bomb", vec![0; 1024 * 1024]),
    ]);
    assert!(analyse(
        &[bomb],
        Limits {
            max_entry_bytes: 10000,
            ..Limits::default()
        }
    )
    .is_err());
}
#[test]
fn refuse_missing_and_text_manifest() {
    for entries in [
        vec![("classes.dex", dex())],
        vec![(
            "AndroidManifest.xml",
            b"<manifest package='demo'/>".to_vec(),
        )],
    ] {
        assert!(analyse(&[apk(entries)], Limits::default()).is_err());
    }
}
#[test]
fn truncations_and_corrupt_offsets_never_panic() {
    let xml = manifest(None, "demo.app");
    let d = dex();
    for n in 0..xml.len() {
        assert!(android::manifest(&xml[..n]).is_err());
    }
    for n in 0..d.len() {
        assert!(android::dex(&d[..n]).is_err());
    }
    for at in [32, 36, 40, 56, 60, 64, 68, 96, 100, 112, 128] {
        let mut b = d.clone();
        w32(&mut b, at, 0xffffffff);
        assert!(android::dex(&b).is_err(), "{at}");
    }
    for at in [4, 12, 16, 28, 32, 36] {
        let mut b = xml.clone();
        w32(&mut b, at, 0xffffffff);
        assert!(android::manifest(&b).is_err(), "{at}");
    }
}
#[test]
fn reject_unknown_dex_version() {
    let mut b = dex();
    b[4..7].copy_from_slice(b"041");
    assert!(android::dex(&b).unwrap_err().contains("unsupported"));
}

#[test]
fn refuse_archive_links_and_integrity_failures() {
    let mut writer = zip::ZipWriter::new(Cursor::new(Vec::new()));
    writer
        .start_file(
            "AndroidManifest.xml",
            zip::write::SimpleFileOptions::default(),
        )
        .unwrap();
    writer.write_all(&manifest(None, "demo.app")).unwrap();
    writer
        .add_symlink(
            "assets/link",
            "../../escape",
            zip::write::SimpleFileOptions::default(),
        )
        .unwrap();
    assert!(analyse(&[writer.finish().unwrap().into_inner()], Limits::default()).is_err());
    let bytes = basic();
    let central = bytes.windows(4).position(|s| s == b"PK\x01\x02").unwrap();
    let mut bad = bytes.clone();
    bad[central + 16] ^= 1; // corrupted central-directory CRC
    assert!(analyse(&[bad], Limits::default()).is_err());
    let mut encrypted = bytes;
    encrypted[central + 8] |= 1;
    assert!(analyse(&[encrypted], Limits::default()).is_err());
}
#[test]
fn cli_output_and_refusals() {
    let root = std::env::temp_dir().join(format!("injerto-test-{}", std::process::id()));
    std::fs::create_dir(&root).unwrap();
    let input = root.join("fixture.apk");
    std::fs::write(&input, basic()).unwrap();
    let output = root.join("analysis");
    let bin = env!("CARGO_BIN_EXE_injerto");
    let first = Command::new(bin)
        .args(["analyse"])
        .arg(&input)
        .arg("--output")
        .arg(&output)
        .output()
        .unwrap();
    assert!(first.status.success(), "{:?}", first);
    let report = std::fs::read(output.join("report.json")).unwrap();
    let json: serde_json::Value = serde_json::from_slice(&report).unwrap();
    assert_eq!(json["compatibility"], "not_assessed");
    let again = Command::new(bin)
        .args(["analyse"])
        .arg(&input)
        .arg("--output")
        .arg(&output)
        .output()
        .unwrap();
    assert_eq!(again.status.code(), Some(4));
    assert_eq!(report, std::fs::read(output.join("report.json")).unwrap());
    assert_eq!(
        Command::new(bin)
            .arg("convert")
            .output()
            .unwrap()
            .status
            .code(),
        Some(4)
    );
    #[cfg(unix)]
    {
        let link = root.join("link.apk");
        std::os::unix::fs::symlink(&input, &link).unwrap();
        assert_eq!(
            Command::new(bin)
                .arg("analyse")
                .arg(&link)
                .arg("--output")
                .arg(root.join("link-output"))
                .output()
                .unwrap()
                .status
                .code(),
            Some(4)
        );
        assert!(!root.join("link-output").exists());
    }
    std::fs::write(&input, b"bad zip").unwrap();
    let bad = root.join("bad");
    assert_eq!(
        Command::new(bin)
            .arg("analyse")
            .arg(&input)
            .arg("--output")
            .arg(&bad)
            .output()
            .unwrap()
            .status
            .code(),
        Some(4)
    );
    assert!(!bad.exists());
    std::fs::remove_dir_all(root).unwrap();
}
