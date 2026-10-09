//! Compile the GSettings schema for tests. The directory is `GM_TEST_SCHEMA_DIR`.
//! Production still uses the default schema source. This script does not use a shell.

use std::env;
use std::fs;
use std::path::PathBuf;
use std::process::Command;

fn main() {
    let manifest = PathBuf::from(env::var("CARGO_MANIFEST_DIR").expect("CARGO_MANIFEST_DIR"));
    let out_dir = PathBuf::from(env::var("OUT_DIR").expect("OUT_DIR"));
    let xml_name = "io.github.gitmanager.GitManager.gschema.xml";
    let xml_src = manifest.join("data").join(xml_name);
    let schema_dir = out_dir.join("schemas");
    fs::create_dir_all(&schema_dir).expect("schema output directory");
    fs::copy(&xml_src, schema_dir.join(xml_name)).expect("copy schema xml");
    let status = Command::new("glib-compile-schemas")
        .arg(&schema_dir)
        .status()
        .expect("run glib-compile-schemas");
    if !status.success() {
        panic!("glib-compile-schemas failed");
    }
    println!(
        "cargo:rustc-env=GM_TEST_SCHEMA_DIR={}",
        schema_dir.display()
    );
    println!("cargo:rerun-if-changed={}", xml_src.display());
}
