//! GSettings for `io.github.gitmanager.GitManager`.
//!
//! Extracted from markdown-editor crates/md-app/src/settings.rs.
//! Compiles the local schema when it is not installed so uninstalled runs
//! (`meson compile`, `cargo run`) still work.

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

/// Locate or compile `gschemas.compiled` and set `GSETTINGS_SCHEMA_DIR` if needed.
pub fn prepare_schema() {
    #[cfg(test)]
    crate::test_support::ensure_test_schema();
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
}
