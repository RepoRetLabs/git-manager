//! GSettings for `io.github.gitmanager.GitManager`.
//!
//! Extracted from markdown-editor crates/md-app/src/settings.rs.
//! Compiles the local schema when it is not installed so uninstalled runs
//! (`meson compile`, `cargo run`) still work.

use std::path::{Path, PathBuf};
use std::sync::OnceLock;

use gtk::gio;
use gtk::gio::prelude::*;

use crate::identity::APP_ID;

pub const KEY_STYLE_VARIANT: &str = "style-variant";
pub const KEY_SHOW_LINE_NUMBERS: &str = "show-line-numbers";
pub const KEY_WRAP_TEXT: &str = "wrap-text";
pub const KEY_LINE_CHANGE_ONLY: &str = "line-change-only";

const SCHEMA_XML: &str = "io.github.gitmanager.GitManager.gschema.xml";

/// Locate or compile `gschemas.compiled` and set `GSETTINGS_SCHEMA_DIR` if needed.
pub fn prepare_schema() {
    static ONCE: OnceLock<()> = OnceLock::new();
    ONCE.get_or_init(|| {
        if std::env::var_os("GSETTINGS_SCHEMA_DIR").is_some() {
            return;
        }
        for dir in schema_search_dirs() {
            compile_if_needed(&dir);
            if dir.join("gschemas.compiled").is_file() {
                std::env::set_var("GSETTINGS_SCHEMA_DIR", &dir);
                return;
            }
        }
    });
}

/// `None` when the schema is not installed and could not be compiled locally.
#[must_use]
pub fn load() -> Option<gio::Settings> {
    prepare_schema();
    let source = gio::SettingsSchemaSource::default()?;
    source.lookup(APP_ID, true)?;
    Some(gio::Settings::new(APP_ID))
}

/// `follow`, `light`, or `dark`. Default `follow` (Text Editor).
#[must_use]
pub fn style_variant(settings: Option<&gio::Settings>) -> String {
    let value = settings
        .map(|s| s.string(KEY_STYLE_VARIANT).to_string())
        .unwrap_or_else(|| "follow".into());
    match value.as_str() {
        "light" | "dark" | "follow" => value,
        _ => "follow".into(),
    }
}

fn compile_if_needed(dir: &Path) {
    let xml = dir.join(SCHEMA_XML);
    let compiled = dir.join("gschemas.compiled");
    if !xml.is_file() {
        return;
    }
    let xml_mtime = xml.metadata().and_then(|meta| meta.modified()).ok();
    let compiled_mtime = compiled.metadata().and_then(|meta| meta.modified()).ok();
    let stale = match (xml_mtime, compiled_mtime) {
        (Some(src), Some(dst)) => src > dst,
        (_, None) => true,
        (None, Some(_)) => false,
    };
    if !stale {
        return;
    }
    let _ = std::process::Command::new("glib-compile-schemas")
        .arg(dir)
        .status();
}

fn schema_search_dirs() -> Vec<PathBuf> {
    let mut dirs = Vec::new();
    if let Ok(cwd) = std::env::current_dir() {
        dirs.push(cwd.join("data"));
        dirs.push(cwd.join("build").join("data"));
    }
    if let Ok(exe) = std::env::current_exe() {
        if let Some(parent) = exe.parent() {
            dirs.push(parent.join("data"));
            dirs.push(parent.to_path_buf());
            if let Some(grand) = parent.parent() {
                dirs.push(grand.join("data"));
            }
        }
    }
    dirs.push(PathBuf::from(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../data"
    )));
    dirs
}
