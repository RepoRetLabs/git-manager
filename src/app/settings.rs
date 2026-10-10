//! GSettings for `io.github.gitmanager.GitManager`.
//!
//! Extracted from markdown-editor crates/md-app/src/settings.rs.
//! Compiles the local schema when it is not installed so uninstalled runs
//! (`meson compile`, `cargo run`) still work. Tests open the copy compiled
//! in the build directory and never the default backend.

use std::fmt;
use std::path::{Path, PathBuf};
use std::sync::OnceLock;

use gtk::gio;
use gtk::gio::prelude::*;

use crate::identity::APP_ID;

pub const KEY_STYLE_VARIANT: &str = "style-variant";
pub const KEY_SHOW_LINE_NUMBERS: &str = "show-line-numbers";
pub const KEY_WRAP_TEXT: &str = "wrap-text";
pub const KEY_LINE_CHANGE_ONLY: &str = "line-change-only";
/// Split Editor/Viewer heading-span scroll sync. The app keeps this on.
pub const KEY_SCROLL_SYNC: &str = "scroll-sync";
/// Pin `README.md` at the worktree root when a repository opens. Default off.
pub const KEY_PIN_ROOT_README: &str = "pin-root-readme";
/// When false, GitHub sign-in is blocked and a signed-in session is cleared.
pub const KEY_GITHUB_ACCOUNT: &str = "github-account";
/// Markdown heading Index on the Files work page. Default off. Header button and Ctrl+I toggle.
pub const KEY_SHOW_INDEX: &str = "show-index";
/// User-granted directory for the in-app worktree library. Path only; empty if unset.
pub const KEY_PROJECTS_FOLDER: &str = "projects-folder";
/// Last used Git `user.name` for Initiate Git autofill. Identity string, not a secret.
pub const KEY_GIT_USER_NAME: &str = "git-user-name";
/// Last used Git `user.email` for Initiate Git autofill. Identity string, not a secret.
pub const KEY_GIT_USER_EMAIL: &str = "git-user-email";
/// Public GitHub login for chrome. Never a token, password, or key. Empty is signed out.
pub const KEY_GITHUB_LOGIN: &str = "github-login";
/// Public GitHub App client ID (Iv1.…). Not a secret. Empty means unset.
pub const KEY_GITHUB_CLIENT_ID: &str = "github-client-id";
/// When true, the Preferences default for background archive rewrites is off.
/// The preferences row shows the inverse as “Update archives automatically”.
/// Close still updates a stale zip. Default true.
pub const KEY_STOP_AUTOMATIC_ARCHIVE_UPDATES: &str = "stop-automatic-archive-updates";

const SCHEMA_XML: &str = "io.github.gitmanager.GitManager.gschema.xml";
const DESKTOP_INTERFACE_SCHEMA: &str = "org.gnome.desktop.interface";
const MONOSPACE_FONT_KEY: &str = "monospace-font-name";

/// Every `KEY_*` the app reads. A schema that omits one is stale.
const REQUIRED_KEYS: &[&str] = &[
    KEY_STYLE_VARIANT,
    KEY_SHOW_LINE_NUMBERS,
    KEY_WRAP_TEXT,
    KEY_LINE_CHANGE_ONLY,
    KEY_SCROLL_SYNC,
    KEY_PIN_ROOT_README,
    KEY_SHOW_INDEX,
    crate::recents::KEY_RECENT_REPOSITORIES,
    KEY_PROJECTS_FOLDER,
    KEY_GIT_USER_NAME,
    KEY_GIT_USER_EMAIL,
    KEY_GITHUB_LOGIN,
    KEY_GITHUB_CLIENT_ID,
    KEY_STOP_AUTOMATIC_ARCHIVE_UPDATES,
    KEY_GITHUB_ACCOUNT,
];

/// Compile a local schema when `GSETTINGS_SCHEMA_DIR` is unset so an
/// uninstalled run can open that directory. Does not change the environment.
pub fn prepare_schema() {
    static ONCE: OnceLock<()> = OnceLock::new();
    ONCE.get_or_init(|| {
        if std::env::var_os("GSETTINGS_SCHEMA_DIR").is_some() {
            return;
        }
        for dir in schema_search_dirs() {
            compile_if_needed(&dir);
        }
    });
}

/// `None` when the schema is missing or stale. Callers keep their defaults.
/// Tests read the schema compiled in the build directory and a memory backend.
/// When that directory was not compiled, tests return `None`.
#[must_use]
pub fn load() -> Option<gio::Settings> {
    #[cfg(test)]
    {
        let dir = option_env!("GM_TEST_SCHEMA_DIR")?;
        let source = gio::SettingsSchemaSource::from_directory(dir, None, false).ok()?;
        load_from(&source)
    }
    #[cfg(not(test))]
    load_installed_or_local()
}

/// Look up `APP_ID` on `source`. Returns `None` unless every [`REQUIRED_KEYS`]
/// entry is present, then opens that schema. Does not read the process environment.
#[must_use]
pub fn load_from(source: &gio::SettingsSchemaSource) -> Option<gio::Settings> {
    let schema = source.lookup(APP_ID, true)?;
    if !REQUIRED_KEYS.iter().all(|key| schema.has_key(key)) {
        return None;
    }
    Some(open_full(&schema))
}

/// Desktop monospace font, when that schema is installed. Same opener as [`load`].
#[must_use]
pub fn system_monospace_font() -> Option<String> {
    let source = gio::SettingsSchemaSource::default()?;
    let schema = source.lookup(DESKTOP_INTERFACE_SCHEMA, true)?;
    if !schema.has_key(MONOSPACE_FONT_KEY) {
        return None;
    }
    let settings = open_full(&schema);
    let name = settings.string(MONOSPACE_FONT_KEY);
    if name.is_empty() {
        None
    } else {
        Some(name.to_string())
    }
}

fn open_full(schema: &gio::SettingsSchema) -> gio::Settings {
    #[cfg(test)]
    {
        // One memory backend per thread. A fresh backend on each call would
        // not share writes, and the default backend would touch dconf.
        // SettingsBackend is not Sync, so this cannot be a process static.
        thread_local! {
            static BACKEND: std::cell::RefCell<Option<gio::SettingsBackend>> =
                const { std::cell::RefCell::new(None) };
        }
        BACKEND.with(|cell| {
            let mut slot = cell.borrow_mut();
            let backend = slot.get_or_insert_with(gio::memory_settings_backend_new);
            gio::Settings::new_full(schema, Some(&*backend), None)
        })
    }
    #[cfg(not(test))]
    gio::Settings::new_full(schema, None::<&gio::SettingsBackend>, None)
}

#[cfg(not(test))]
fn load_installed_or_local() -> Option<gio::Settings> {
    if let Some(source) = gio::SettingsSchemaSource::default() {
        if let Some(settings) = load_from(&source) {
            return Some(settings);
        }
        // The installed schema is stale. Do not substitute another directory.
        if source.lookup(APP_ID, true).is_some() {
            return None;
        }
    }
    prepare_schema();
    for dir in schema_search_dirs() {
        if !dir.join("gschemas.compiled").is_file() {
            continue;
        }
        let Ok(source) = gio::SettingsSchemaSource::from_directory(&dir, None, false) else {
            continue;
        };
        if let Some(settings) = load_from(&source) {
            return Some(settings);
        }
    }
    None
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

/// Canonical absolute directory, or `None` if `opened` is empty, relative,
/// missing, or not a directory. Does not walk children or open Git.
#[must_use]
pub fn normalize_projects_folder(opened: &str) -> Option<PathBuf> {
    if opened.is_empty() {
        return None;
    }
    let path = Path::new(opened);
    if !path.is_absolute() {
        return None;
    }
    let stored = path.canonicalize().ok()?;
    stored.is_dir().then_some(stored)
}

/// Load the projects-folder grant. `None` if unset or the stored path is no
/// longer a canonical directory.
#[must_use]
pub fn load_projects_folder(settings: Option<&gio::Settings>) -> Option<PathBuf> {
    let settings = settings?;
    let raw = settings.string(KEY_PROJECTS_FOLDER);
    normalize_projects_folder(raw.as_str())
}

/// Store a grant or clear it (`None` → empty). Relative and missing paths are
/// ignored (the stored value stays empty).
pub fn store_projects_folder(settings: Option<&gio::Settings>, path: Option<&Path>) {
    let Some(settings) = settings else {
        return;
    };
    let value = path
        .and_then(|path| normalize_projects_folder(&path.to_string_lossy()))
        .map(|path| path.to_string_lossy().into_owned())
        .unwrap_or_default();
    let _ = settings.set_string(KEY_PROJECTS_FOLDER, &value);
}

/// Trim an identity string for GSettings. Empty after trim means unset.
#[must_use]
pub fn normalize_git_identity_value(value: &str) -> String {
    value.trim().to_string()
}

/// Load Initiate Git autofill. Empty strings mean unset.
#[must_use]
pub fn load_git_identity(settings: Option<&gio::Settings>) -> (String, String) {
    let Some(settings) = settings else {
        return (String::new(), String::new());
    };
    (
        normalize_git_identity_value(&settings.string(KEY_GIT_USER_NAME)),
        normalize_git_identity_value(&settings.string(KEY_GIT_USER_EMAIL)),
    )
}

/// Store Initiate Git autofill (trimmed). Empty values clear the keys.
pub fn store_git_identity(settings: Option<&gio::Settings>, name: &str, email: &str) {
    let Some(settings) = settings else {
        return;
    };
    let _ = settings.set_string(KEY_GIT_USER_NAME, &normalize_git_identity_value(name));
    let _ = settings.set_string(KEY_GIT_USER_EMAIL, &normalize_git_identity_value(email));
}

/// Why a GitHub login string was refused. Must not hold token bytes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum GithubLoginError {
    /// Trimmed value contains `ghu_` or `ghr_`.
    TokenShaped,
}

impl fmt::Display for GithubLoginError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::TokenShaped => {
                f.write_str("GitHub login must not look like an access or refresh token")
            }
        }
    }
}

impl std::error::Error for GithubLoginError {}

/// Split scroll-sync stays on. Preferences no longer exposes the switch.
#[must_use]
pub fn scroll_sync(_settings: Option<&gio::Settings>) -> bool {
    // `KEY_SCROLL_SYNC` stays in the schema for existing installs. It is not read.
    let _schema_key = KEY_SCROLL_SYNC;
    true
}

/// GitHub Account switch. Default on when settings are missing.
#[must_use]
pub fn github_account_enabled(settings: Option<&gio::Settings>) -> bool {
    settings
        .map(|settings| settings.boolean(KEY_GITHUB_ACCOUNT))
        .unwrap_or(true)
}

/// Stored stop flag. Missing settings keep automatic updates off.
#[must_use]
pub fn stop_automatic_archive_updates(settings: Option<&gio::Settings>) -> bool {
    crate::library::archive_write::automatic_archive_stopped(
        settings.map(|settings| settings.boolean(KEY_STOP_AUTOMATIC_ARCHIVE_UPDATES)),
    )
}

/// Preferences “Update archives automatically”. Missing settings leave it off.
#[must_use]
pub fn archive_auto_default_on(settings: Option<&gio::Settings>) -> bool {
    !stop_automatic_archive_updates(settings)
}

/// Auto-pin the root README. Default off when settings are missing.
#[must_use]
pub fn pin_root_readme(settings: Option<&gio::Settings>) -> bool {
    settings
        .map(|settings| settings.boolean(KEY_PIN_ROOT_README))
        .unwrap_or(false)
}

/// Heading Index visibility. Default false when settings are missing.
#[must_use]
pub fn show_index(settings: Option<&gio::Settings>) -> bool {
    settings
        .map(|settings| settings.boolean(KEY_SHOW_INDEX))
        .unwrap_or(false)
}

/// Trim a public GitHub login. Empty after trim is signed out. Token-shaped values are refused.
pub fn normalize_github_login(value: &str) -> Result<String, GithubLoginError> {
    let trimmed = value.trim();
    if github_login_looks_like_token(trimmed) {
        return Err(GithubLoginError::TokenShaped);
    }
    Ok(trimmed.to_string())
}

/// Load the public GitHub login. Empty means signed out. Token-shaped stored values are ignored.
#[must_use]
pub fn load_github_login(settings: Option<&gio::Settings>) -> String {
    let Some(settings) = settings else {
        return String::new();
    };
    normalize_github_login(&settings.string(KEY_GITHUB_LOGIN)).unwrap_or_default()
}

/// Store a public GitHub login (trimmed). Empty clears the key. Token-shaped values are not written.
pub fn store_github_login(
    settings: Option<&gio::Settings>,
    login: &str,
) -> Result<(), GithubLoginError> {
    let normalized = normalize_github_login(login)?;
    if let Some(settings) = settings {
        let _ = settings.set_string(KEY_GITHUB_LOGIN, &normalized);
    }
    Ok(())
}

fn github_login_looks_like_token(value: &str) -> bool {
    value.contains("ghu_") || value.contains("ghr_")
}

/// Trim a public GitHub App client ID. Empty after trim is unset. Token-shaped values are refused.
pub fn normalize_github_client_id(value: &str) -> Result<String, GithubLoginError> {
    normalize_github_login(value)
}

/// Load the public GitHub App client ID. Empty means unset.
#[must_use]
pub fn load_github_client_id(settings: Option<&gio::Settings>) -> String {
    let Some(settings) = settings else {
        return String::new();
    };
    normalize_github_client_id(&settings.string(KEY_GITHUB_CLIENT_ID)).unwrap_or_default()
}

/// Store a public GitHub App client ID (trimmed). Empty clears the key. Token-shaped values are not written.
#[allow(dead_code)]
pub fn store_github_client_id(
    settings: Option<&gio::Settings>,
    client_id: &str,
) -> Result<(), GithubLoginError> {
    let normalized = normalize_github_client_id(client_id)?;
    if let Some(settings) = settings {
        let _ = settings.set_string(KEY_GITHUB_CLIENT_ID, &normalized);
    }
    Ok(())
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

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::{SystemTime, UNIX_EPOCH};

    fn unique_dir() -> PathBuf {
        std::env::temp_dir().join(format!(
            "git-manager-projects-{}-{}",
            std::process::id(),
            SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .map(|d| d.as_nanos())
                .unwrap_or(0)
        ))
    }

    #[test]
    fn automatic_archive_updates_default_off() {
        assert!(stop_automatic_archive_updates(None));
        assert!(!archive_auto_default_on(None));
        let schema = include_str!("../../data/io.github.gitmanager.GitManager.gschema.xml");
        let key = schema
            .find("name=\"stop-automatic-archive-updates\"")
            .expect("key");
        let body = &schema[key..key + 240];
        assert!(body.contains("<default>true</default>"));
    }

    #[test]
    fn normalize_empty_and_relative_are_none() {
        assert!(normalize_projects_folder("").is_none());
        assert!(normalize_projects_folder("rel").is_none());
        assert!(normalize_projects_folder("foo/bar").is_none());
        assert!(normalize_projects_folder("./repo").is_none());
        assert!(normalize_projects_folder(".").is_none());
    }

    #[test]
    fn normalize_absolute_directory_canonicalizes() {
        let tmp = unique_dir();
        std::fs::create_dir_all(&tmp).expect("temp projects folder");
        let stored = normalize_projects_folder(&tmp.to_string_lossy()).expect("dir");
        assert_eq!(stored, tmp.canonicalize().expect("canon"));
        let _ = std::fs::remove_dir_all(&tmp);
    }

    #[test]
    fn normalize_missing_path_is_none() {
        let missing = unique_dir().join("does-not-exist");
        assert!(missing.is_absolute());
        assert!(normalize_projects_folder(&missing.to_string_lossy()).is_none());
    }

    #[test]
    fn normalize_file_is_none() {
        let tmp = unique_dir();
        std::fs::create_dir_all(&tmp).expect("temp");
        let file = tmp.join("not-a-dir");
        std::fs::write(&file, b"x\n").expect("file");
        assert!(normalize_projects_folder(&file.to_string_lossy()).is_none());
        let _ = std::fs::remove_dir_all(&tmp);
    }

    #[test]
    fn normalize_git_identity_value_trims_and_empty_is_unset() {
        assert_eq!(normalize_git_identity_value("  Ada  "), "Ada");
        assert_eq!(
            normalize_git_identity_value(" ada@example.test "),
            "ada@example.test"
        );
        assert_eq!(normalize_git_identity_value("   "), "");
        assert_eq!(normalize_git_identity_value(""), "");
    }

    #[test]
    fn t10_github_login_trim_empty_and_refuse_tokens() {
        assert_eq!(normalize_github_login("  octocat  ").unwrap(), "octocat");
        assert_eq!(normalize_github_login("   ").unwrap(), "");
        assert_eq!(normalize_github_login("").unwrap(), "");
        assert_eq!(
            normalize_github_login("ghu_testaccesstokenfixture"),
            Err(GithubLoginError::TokenShaped)
        );
        assert_eq!(
            normalize_github_login("ghr_testrefreshtokenfixture"),
            Err(GithubLoginError::TokenShaped)
        );
        assert_eq!(
            normalize_github_login("  ghu_abc  "),
            Err(GithubLoginError::TokenShaped)
        );
        assert_eq!(
            normalize_github_login("login-ghr_embedded"),
            Err(GithubLoginError::TokenShaped)
        );
        assert_eq!(
            store_github_login(None, "ghu_must_not_store"),
            Err(GithubLoginError::TokenShaped)
        );
        assert_eq!(store_github_login(None, "  ada  "), Ok(()));
        assert_eq!(load_github_login(None), "");
        assert!(github_account_enabled(None));
    }

    #[test]
    fn github_client_id_trim_empty_and_refuse_tokens() {
        assert_eq!(
            normalize_github_client_id("  Iv1.example  ").unwrap(),
            "Iv1.example"
        );
        assert_eq!(normalize_github_client_id("").unwrap(), "");
        assert_eq!(
            normalize_github_client_id("ghu_testaccesstokenfixture"),
            Err(GithubLoginError::TokenShaped)
        );
        assert_eq!(
            store_github_client_id(None, "ghu_must_not_store"),
            Err(GithubLoginError::TokenShaped)
        );
        assert_eq!(load_github_client_id(None), "");
    }

    #[gtk::test]
    fn stale_schema_without_archive_key_is_none() {
        if option_env!("GM_TEST_SCHEMA_DIR").is_none() {
            eprintln!(
                "skipping stale_schema_without_archive_key_is_none: GM_TEST_SCHEMA_DIR is unset because glib-compile-schemas did not compile the schema"
            );
            return;
        }
        let dir = unique_dir();
        std::fs::create_dir_all(&dir).expect("schema dir");
        let xml = format!(
            r#"<?xml version="1.0" encoding="UTF-8"?>
<schemalist>
  <schema id="{APP_ID}" path="/io/github/gitmanager/GitManager/">
    <key name="style-variant" type="s">
      <default>'follow'</default>
    </key>
  </schema>
</schemalist>
"#
        );
        std::fs::write(dir.join(SCHEMA_XML), xml).expect("schema xml");
        let status = std::process::Command::new("glib-compile-schemas")
            .arg(&dir)
            .status()
            .expect("glib-compile-schemas");
        assert!(status.success());
        let source = gio::SettingsSchemaSource::from_directory(&dir, None, false).expect("source");
        assert!(load_from(&source).is_none());
        assert!(load().is_some(), "compiled test schema");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn required_keys_match_consts_and_schema_xml() {
        let xml = include_str!("../../data/io.github.gitmanager.GitManager.gschema.xml");
        let mut found = Vec::new();
        for path in rust_sources() {
            let text = std::fs::read_to_string(&path).expect("read rust");
            for line in text.lines() {
                let trimmed = line.trim();
                if !trimmed.starts_with("pub const KEY_") {
                    continue;
                }
                let Some(value) = trimmed.split('"').nth(1) else {
                    continue;
                };
                found.push(value.to_string());
            }
        }
        found.sort();
        found.dedup();
        let mut required = REQUIRED_KEYS.to_vec();
        required.sort();
        assert_eq!(found, required);
        for key in REQUIRED_KEYS {
            assert!(
                xml.contains(&format!("name=\"{key}\"")),
                "missing {key} in schema xml"
            );
        }
    }

    #[test]
    fn sources_avoid_env_mutation_and_init_array() {
        let init_pin = concat!("link", "_section");
        for path in rust_sources() {
            let text = std::fs::read_to_string(&path).expect("read rust");
            assert!(
                !text.contains(init_pin),
                "{} contains the init pin",
                path.display()
            );
            assert!(
                !contains_set_var_call(&text),
                "{} contains a set_var call",
                path.display()
            );
        }
        let settings = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("src/app/settings.rs");
        let settings_text = std::fs::read_to_string(&settings).expect("read settings");
        let option_env_schema = concat!("option_env!(\"", "GM_TEST_SCHEMA_DIR", "\")");
        assert!(
            settings_text.contains(option_env_schema),
            "settings.rs must read GM_TEST_SCHEMA_DIR through option_env!"
        );
        let bare_env = concat!("env!(\"", "GM_TEST_SCHEMA_DIR", "\")");
        let stripped = settings_text.replace(option_env_schema, "");
        assert!(
            !stripped.contains(bare_env),
            "settings.rs must not read GM_TEST_SCHEMA_DIR with env!"
        );
        let call = concat!("set_", "var(");
        let spaced = concat!("set_", "var\n(");
        let name_only = concat!("set_", "var");
        assert!(contains_set_var_call(call));
        assert!(contains_set_var_call(spaced));
        assert!(!contains_set_var_call(name_only));
    }

    /// True when `text` matches `set_var` with optional whitespace and `(`.
    fn contains_set_var_call(text: &str) -> bool {
        let marker = concat!("set_", "var");
        let mut rest = text;
        while let Some(index) = rest.find(marker) {
            let after = &rest[index + marker.len()..];
            if after.trim_start().starts_with('(') {
                return true;
            }
            rest = &rest[index + marker.len()..];
        }
        false
    }

    fn rust_sources() -> Vec<PathBuf> {
        let root = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
        let mut out = Vec::new();
        collect_rust(&root.join("src"), &mut out);
        let build_rs = root.join("build.rs");
        if build_rs.is_file() {
            out.push(build_rs);
        }
        out
    }

    fn collect_rust(dir: &Path, out: &mut Vec<PathBuf>) {
        let Ok(entries) = std::fs::read_dir(dir) else {
            return;
        };
        for entry in entries.flatten() {
            let path = entry.path();
            if path.is_dir() {
                collect_rust(&path, out);
                continue;
            }
            if path.extension().and_then(|ext| ext.to_str()) == Some("rs") {
                out.push(path);
            }
        }
    }
}
