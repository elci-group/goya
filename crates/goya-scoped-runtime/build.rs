//! Links only the archive explicitly prepared by Emperor for this app.

use std::{env, fs, path::PathBuf};

fn main() {
    println!("cargo:rustc-check-cfg=cfg(goya_scoped_linked)");
    println!("cargo:rerun-if-env-changed=GOYA_SCOPED_ARCHIVE");
    println!("cargo:rerun-if-env-changed=GOYA_SCOPED_MANIFEST");
    let dest = PathBuf::from(env::var_os("OUT_DIR").expect("OUT_DIR")).join("bindings.rs");
    match (
        env::var_os("GOYA_SCOPED_ARCHIVE"),
        env::var_os("GOYA_SCOPED_MANIFEST"),
    ) {
        (Some(archive), Some(manifest)) => {
            let archive = fs::canonicalize(archive).expect("scoped archive exists");
            assert_eq!(
                archive.file_name().and_then(|n| n.to_str()),
                Some("libgoya_scoped_units.a")
            );
            let manifest = fs::canonicalize(manifest).expect("scoped manifest exists");
            println!("cargo:rerun-if-changed={}", archive.display());
            println!("cargo:rerun-if-changed={}", manifest.display());
            fs::copy(manifest, dest).expect("copy generated scoped bindings");
            println!(
                "cargo:rustc-link-search=native={}",
                archive.parent().expect("archive parent").display()
            );
            println!("cargo:rustc-link-lib=static=goya_scoped_units");
            println!("cargo:rustc-cfg=goya_scoped_linked");
        }
        (None, None) => {
            fs::write(dest, "const BINDINGS: &[Binding] = &[];\n")
                .expect("write empty scoped bindings");
        }
        _ => panic!("GOYA_SCOPED_ARCHIVE and GOYA_SCOPED_MANIFEST must be supplied together"),
    }
}
