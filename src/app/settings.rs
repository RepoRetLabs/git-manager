//! GSettings for `io.github.gitmanager.GitManager`.
//!
//! Extracted from markdown-editor crates/md-app/src/settings.rs.
//! Debug builds compile a local schema when it is not installed so an
//! uninstalled run (`meson compile`, `cargo run`) still works. Release
//! builds use an installed schema and do not compile one. Tests open the
//! copy compiled in the build directory and never the default backend.
//!
//! A complete installed schema wins. Otherwise a complete schema beside the
//! program or under `share/` is used, including a macOS app bundle. Debug
//! builds also search the current `data/` directory and this crate's `data/`.
//! A schema that is missing keys still opens. Reads use the built-in default
//! for a missing key. Writes on a missing key fail and do not abort.

use std::fmt;
use std::path::{Path, PathBuf};
use std::sync::OnceLock;

use gtk::gio;
use gtk::gio::prelude::*;
use gtk::glib::object::IsA;
use gtk::glib::Object;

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
/// Markdown heading Index on the Files work page. Default off. Header button and Ctrl+M toggle.
pub const KEY_SHOW_INDEX: &str = "show-index";
/// When true, a markdown preview opens with YAML front matter hidden. Default off.
/// The source block stays in the file. A preview control does not write this key.
pub const KEY_AUTO_HIDE_YAML_FRONT_MATTER: &str = "auto-hide-yaml-front-matter";
/// Open Tools in Temporary mode when the file area fits the document column three times. Default off.
pub const KEY_OPEN_TOOLS_WHEN_WIDE: &str = "open-tools-when-wide";
/// Choosing a repository-search field sets the list order. A column title turns this off. Default on.
pub const KEY_REPO_SEARCH_AUTO_SORT: &str = "repo-search-auto-sort";
/// Legacy setting retained for compatibility; no longer used.
pub const KEY_OS_NOTIFICATIONS: &str = "os-notifications";
pub const KEY_APP_SUCCESS_SOUND: &str = "app-success-sound";
/// User-granted directory for the in-app worktree library. Path only; empty if unset.
pub const KEY_PROJECTS_FOLDER: &str = "projects-folder";
/// Ignore rules applied in memory for every repository. Never written to a git file.
pub const KEY_GLOBAL_IGNORE_RULES: &str = "global-ignore-rules";
/// Last used Git `user.name` for Initiate Git autofill. Identity string, not a secret.
pub const KEY_GIT_USER_NAME: &str = "git-user-name";
/// Last used Git `user.email` for Initiate Git autofill. Identity string, not a secret.
pub const KEY_GIT_USER_EMAIL: &str = "git-user-email";
/// Public GitHub login for chrome. Never a token, password, or key. Empty is signed out.
pub const KEY_GITHUB_LOGIN: &str = "github-login";
/// Public GitHub App client ID (Iv1.…). Not a secret. Empty means unset.
pub const KEY_GITHUB_CLIENT_ID: &str = "github-client-id";
/// Automatic PDF size. `fit-width`, `fit-page`, `100`, `125`, `150`, or `200`.
pub const KEY_PDF_DEFAULT_ZOOM: &str = "pdf-default-zoom";
/// Built-in automatic PDF size when the key is missing or the value is unknown.
pub const PDF_DEFAULT_ZOOM: &str = "100";
/// When true, the Preferences default for background archive rewrites is off.
/// The preferences row shows the inverse as “Update archives automatically”.
/// Close still updates a stale zip. Default true.
pub const KEY_STOP_AUTOMATIC_ARCHIVE_UPDATES: &str = "stop-automatic-archive-updates";

#[cfg(any(debug_assertions, test))]
const SCHEMA_XML: &str = "io.github.gitmanager.GitManager.gschema.xml";
const DESKTOP_INTERFACE_SCHEMA: &str = "org.gnome.desktop.interface";
const MONOSPACE_FONT_KEY: &str = "monospace-font-name";

/// A write could not be stored. The process keeps running.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SettingsWriteError {
    /// Settings are missing, or this key is not in the open schema.
    NotStored,
}

impl fmt::Display for SettingsWriteError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::NotStored => f.write_str("Could not save that setting."),
        }
    }
}

impl std::error::Error for SettingsWriteError {}

/// Every `KEY_*` the app reads. A schema that omits one is stale.
const REQUIRED_KEYS: &[&str] = &[
    KEY_STYLE_VARIANT,
    KEY_SHOW_LINE_NUMBERS,
    KEY_WRAP_TEXT,
    KEY_LINE_CHANGE_ONLY,
    KEY_SCROLL_SYNC,
    KEY_PIN_ROOT_README,
    KEY_SHOW_INDEX,
    KEY_AUTO_HIDE_YAML_FRONT_MATTER,
    KEY_OPEN_TOOLS_WHEN_WIDE,
    KEY_REPO_SEARCH_AUTO_SORT,
    KEY_OS_NOTIFICATIONS,
    KEY_APP_SUCCESS_SOUND,
    crate::recents::KEY_RECENT_REPOSITORIES,
    KEY_GLOBAL_IGNORE_RULES,
    KEY_PROJECTS_FOLDER,
    KEY_GIT_USER_NAME,
    KEY_GIT_USER_EMAIL,
    KEY_GITHUB_LOGIN,
    KEY_GITHUB_CLIENT_ID,
    KEY_STOP_AUTOMATIC_ARCHIVE_UPDATES,
    KEY_GITHUB_ACCOUNT,
    KEY_PDF_DEFAULT_ZOOM,
];

/// Compile a local schema when `GSETTINGS_SCHEMA_DIR` is unset so a debug
/// run can open that directory. Release builds do not compile. Does not
/// change the environment.
pub fn prepare_schema() {
    #[cfg(debug_assertions)]
    compile_local_schemas();
}

#[cfg(debug_assertions)]
fn compile_local_schemas() {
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

/// `None` when no schema can be opened. A stale schema still opens.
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

/// Look up `APP_ID` on `source` and open it, even when keys are missing.
/// Does not read the process environment.
#[cfg(test)]
#[must_use]
pub fn load_from(source: &gio::SettingsSchemaSource) -> Option<gio::Settings> {
    open_app_schema(source)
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
    prepare_schema();
    if let Some(source) = gio::SettingsSchemaSource::default() {
        if let Some(settings) = open_if_complete(&source) {
            return Some(settings);
        }
    }
    if let Some(settings) = load_best_compiled(&schema_search_dirs()) {
        return Some(settings);
    }
    if let Some(source) = gio::SettingsSchemaSource::default() {
        if let Some(settings) = open_app_schema(&source) {
            return Some(settings);
        }
    }
    None
}

fn open_if_complete(source: &gio::SettingsSchemaSource) -> Option<gio::Settings> {
    let schema = source.lookup(APP_ID, true)?;
    if !REQUIRED_KEYS.iter().all(|key| schema.has_key(key)) {
        return None;
    }
    Some(open_full(&schema))
}

fn open_app_schema(source: &gio::SettingsSchemaSource) -> Option<gio::Settings> {
    let schema = source.lookup(APP_ID, true)?;
    let settings = open_full(&schema);
    note_missing(&settings);
    Some(settings)
}

/// First directory whose schema has every required key. If none is complete,
/// the first schema that exists is opened.
fn load_best_compiled(dirs: &[PathBuf]) -> Option<gio::Settings> {
    let mut fallback: Option<PathBuf> = None;
    for dir in dirs {
        let Some(pick) = compiled_pick(dir) else {
            continue;
        };
        if pick {
            let Ok(source) = gio::SettingsSchemaSource::from_directory(dir, None, false) else {
                continue;
            };
            return open_if_complete(&source);
        }
        if fallback.is_none() {
            fallback = Some(dir.clone());
        }
    }
    let dir = fallback?;
    let source = gio::SettingsSchemaSource::from_directory(&dir, None, false).ok()?;
    open_app_schema(&source)
}

/// `Some(true)` when the compiled schema is complete. `Some(false)` when it
/// exists and is missing keys. `None` when that directory has no schema.
fn compiled_pick(dir: &Path) -> Option<bool> {
    if !dir.join("gschemas.compiled").is_file() {
        return None;
    }
    let source = gio::SettingsSchemaSource::from_directory(dir, None, false).ok()?;
    let schema = source.lookup(APP_ID, true)?;
    Some(REQUIRED_KEYS.iter().all(|key| schema.has_key(key)))
}

/// `follow`, `light`, or `dark`. Default `follow` (Text Editor).
#[must_use]
pub fn style_variant(settings: Option<&gio::Settings>) -> String {
    let value = read_string(settings, KEY_STYLE_VARIANT).unwrap_or_else(|| "follow".into());
    match value.as_str() {
        "light" | "dark" | "follow" => value,
        _ => "follow".into(),
    }
}

/// Line numbers in preview and the editor. Default on.
#[must_use]
pub fn show_line_numbers(settings: Option<&gio::Settings>) -> bool {
    read_bool(settings, KEY_SHOW_LINE_NUMBERS, true)
}

/// Store line numbers. Missing key returns [`SettingsWriteError::NotStored`].
#[cfg(test)]
pub fn set_show_line_numbers(settings: &gio::Settings, on: bool) -> Result<(), SettingsWriteError> {
    write_bool(settings, KEY_SHOW_LINE_NUMBERS, on)
}

/// Wrap preview and editor text. Default on.
#[must_use]
pub fn wrap_text(settings: Option<&gio::Settings>) -> bool {
    read_bool(settings, KEY_WRAP_TEXT, true)
}

/// Hide unchanged lines in the before/after preview. Default off.
#[must_use]
pub fn line_change_only(settings: Option<&gio::Settings>) -> bool {
    read_bool(settings, KEY_LINE_CHANGE_ONLY, false)
}

/// Store line-change-only. Missing key returns [`SettingsWriteError::NotStored`].
pub fn set_line_change_only(settings: &gio::Settings, on: bool) -> Result<(), SettingsWriteError> {
    write_bool(settings, KEY_LINE_CHANGE_ONLY, on)
}

/// Store the Files Index switch.
pub fn set_show_index(settings: &gio::Settings, on: bool) -> Result<(), SettingsWriteError> {
    write_bool(settings, KEY_SHOW_INDEX, on)
}

/// Store auto-hide YAML front matter. Missing key returns [`SettingsWriteError::NotStored`].
#[cfg(test)]
pub fn set_auto_hide_yaml_front_matter(
    settings: &gio::Settings,
    on: bool,
) -> Result<(), SettingsWriteError> {
    write_bool(settings, KEY_AUTO_HIDE_YAML_FRONT_MATTER, on)
}

/// Store the GitHub Account switch.
pub fn set_github_account(settings: &gio::Settings, on: bool) -> Result<(), SettingsWriteError> {
    write_bool(settings, KEY_GITHUB_ACCOUNT, on)
}

/// Store repository-search automatic sort. A missing key is not written.
pub fn set_repo_search_auto_sort(
    settings: &gio::Settings,
    on: bool,
) -> Result<(), SettingsWriteError> {
    write_bool(settings, KEY_REPO_SEARCH_AUTO_SORT, on)
}

/// Known `pdf-default-zoom` tokens. Anything else, including a missing key, is 100.
#[must_use]
pub fn normalize_pdf_default_zoom(raw: Option<&str>) -> &'static str {
    match raw.unwrap_or(PDF_DEFAULT_ZOOM) {
        "fit-width" => "fit-width",
        "fit-page" => "fit-page",
        "100" => "100",
        "125" => "125",
        "150" => "150",
        "200" => "200",
        _ => PDF_DEFAULT_ZOOM,
    }
}

/// Automatic PDF size. A missing settings object or a missing key reads as 100.
#[must_use]
pub fn pdf_default_zoom(settings: Option<&gio::Settings>) -> String {
    normalize_pdf_default_zoom(read_string(settings, KEY_PDF_DEFAULT_ZOOM).as_deref()).to_string()
}

/// Store one automatic PDF size. An unknown token is not written.
pub fn set_pdf_default_zoom(
    settings: &gio::Settings,
    value: &str,
) -> Result<(), SettingsWriteError> {
    let stored = normalize_pdf_default_zoom(Some(value));
    if stored != value {
        return Err(SettingsWriteError::NotStored);
    }
    write_string(settings, KEY_PDF_DEFAULT_ZOOM, stored)
}

/// Clear every PDF option. Today that is the automatic size, back to 100%.
pub fn reset_pdf_options(settings: &gio::Settings) -> Result<(), SettingsWriteError> {
    set_pdf_default_zoom(settings, PDF_DEFAULT_ZOOM)
}

/// Store the stop-automatic-archive-updates flag.
#[cfg(test)]
pub fn set_stop_automatic_archive_updates(
    settings: &gio::Settings,
    stopped: bool,
) -> Result<(), SettingsWriteError> {
    write_bool(settings, KEY_STOP_AUTOMATIC_ARCHIVE_UPDATES, stopped)
}

/// Bind `key` to `property`. `false` when the key is missing.
pub fn bind_active(
    settings: &gio::Settings,
    key: &str,
    object: &impl IsA<Object>,
    property: &str,
    invert: bool,
) -> bool {
    if !schema_has(settings, key) {
        note_missing(settings);
        return false;
    }
    let builder = settings.bind(key, object, property);
    if invert {
        builder.invert_boolean().build();
    } else {
        builder.build();
    }
    true
}

/// Add the style-variant action when that key exists.
pub fn add_style_variant_action(group: &gio::SimpleActionGroup, settings: &gio::Settings) -> bool {
    if !schema_has(settings, KEY_STYLE_VARIANT) {
        note_missing(settings);
        return false;
    }
    group.add_action(&settings.create_action(KEY_STYLE_VARIANT));
    true
}

/// `true` when `key` is in the open schema. A missing key is reported once.
#[must_use]
pub fn key_ready(settings: &gio::Settings, key: &str) -> bool {
    if schema_has(settings, key) {
        return true;
    }
    note_missing(settings);
    false
}

/// String list for `key`. Empty when settings or the key are missing.
#[must_use]
pub fn string_list(settings: Option<&gio::Settings>, key: &str) -> Vec<String> {
    let Some(settings) = settings else {
        return Vec::new();
    };
    if !schema_has(settings, key) {
        note_missing(settings);
        return Vec::new();
    }
    settings
        .strv(key)
        .iter()
        .map(|item| item.to_string())
        .collect()
}

/// App ignore rules. Missing settings or a missing key use the built-in default.
#[must_use]
pub fn global_ignore_rules(settings: Option<&gio::Settings>) -> Vec<String> {
    let Some(settings) = settings else {
        return crate::worktree::app_ignore::default_rules();
    };
    if !schema_has(settings, KEY_GLOBAL_IGNORE_RULES) {
        return crate::worktree::app_ignore::default_rules();
    }
    let stored = crate::worktree::app_ignore::sanitize_rules(&string_list(
        Some(settings),
        KEY_GLOBAL_IGNORE_RULES,
    ));
    crate::worktree::app_ignore::upgrade_stored_default(stored)
}

/// Store app ignore rules after they validate. Then refresh the in-memory snapshot.
pub fn store_global_ignore_rules(
    settings: &gio::Settings,
    rules: &[String],
) -> Result<(), SettingsWriteError> {
    if !schema_has(settings, KEY_GLOBAL_IGNORE_RULES) {
        note_missing(settings);
        return Err(SettingsWriteError::NotStored);
    }
    let clean = crate::worktree::app_ignore::prepare_stored(rules)
        .map_err(|_| SettingsWriteError::NotStored)?;
    set_string_list(settings, KEY_GLOBAL_IGNORE_RULES, &clean)?;
    publish_ignore_snapshot(Some(settings));
    Ok(())
}

/// Restore the schema default and the in-memory snapshot.
pub fn reset_global_ignore_rules(settings: &gio::Settings) -> Result<(), SettingsWriteError> {
    if !schema_has(settings, KEY_GLOBAL_IGNORE_RULES) {
        note_missing(settings);
        return Err(SettingsWriteError::NotStored);
    }
    settings.reset(KEY_GLOBAL_IGNORE_RULES);
    publish_ignore_snapshot(Some(settings));
    Ok(())
}

/// Copy the stored app ignore list into the process snapshot.
pub fn publish_ignore_snapshot(settings: Option<&gio::Settings>) {
    crate::worktree::app_ignore::set_snapshot(global_ignore_rules(settings));
}

/// Run `f` when the app ignore list changes.
pub fn connect_global_ignore_rules_changed(
    settings: &gio::Settings,
    f: impl Fn(&gio::Settings) + 'static,
) -> gtk::glib::SignalHandlerId {
    settings.connect_changed(Some(KEY_GLOBAL_IGNORE_RULES), move |settings, _| {
        f(settings);
    })
}

/// Store a string list. Missing key returns [`SettingsWriteError::NotStored`].
pub fn set_string_list(
    settings: &gio::Settings,
    key: &str,
    values: &[String],
) -> Result<(), SettingsWriteError> {
    if !schema_has(settings, key) {
        note_missing(settings);
        return Err(SettingsWriteError::NotStored);
    }
    settings
        .set_strv(key, values)
        .map_err(|_| SettingsWriteError::NotStored)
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
    let raw = read_string(settings, KEY_PROJECTS_FOLDER).unwrap_or_default();
    normalize_projects_folder(&raw)
}

/// Store a grant or clear it (`None` → empty). Relative and missing paths are
/// ignored (the stored value stays empty). `Err` when settings are missing or
/// the key cannot be written.
pub fn store_projects_folder(
    settings: Option<&gio::Settings>,
    path: Option<&Path>,
) -> Result<(), SettingsWriteError> {
    let Some(settings) = settings else {
        return Err(SettingsWriteError::NotStored);
    };
    let value = path
        .and_then(|path| normalize_projects_folder(&path.to_string_lossy()))
        .map(|path| path.to_string_lossy().into_owned())
        .unwrap_or_default();
    write_string(settings, KEY_PROJECTS_FOLDER, &value)
}

/// Trim an identity string for GSettings. Empty after trim means unset.
#[must_use]
pub fn normalize_git_identity_value(value: &str) -> String {
    value.trim().to_string()
}

/// Load Initiate Git autofill. Empty strings mean unset.
#[must_use]
pub fn load_git_identity(settings: Option<&gio::Settings>) -> (String, String) {
    (
        normalize_git_identity_value(&read_string(settings, KEY_GIT_USER_NAME).unwrap_or_default()),
        normalize_git_identity_value(
            &read_string(settings, KEY_GIT_USER_EMAIL).unwrap_or_default(),
        ),
    )
}

/// Store Initiate Git autofill (trimmed). Empty values clear the keys.
pub fn store_git_identity(
    settings: Option<&gio::Settings>,
    name: &str,
    email: &str,
) -> Result<(), SettingsWriteError> {
    let Some(settings) = settings else {
        return Err(SettingsWriteError::NotStored);
    };
    write_string(
        settings,
        KEY_GIT_USER_NAME,
        &normalize_git_identity_value(name),
    )?;
    write_string(
        settings,
        KEY_GIT_USER_EMAIL,
        &normalize_git_identity_value(email),
    )
}

/// Why a GitHub login string was refused. Must not hold token bytes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum GithubLoginError {
    /// Trimmed value contains `ghu_` or `ghr_`.
    TokenShaped,
    /// Settings are missing, or the login key cannot be written.
    NotStored,
}

impl fmt::Display for GithubLoginError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::TokenShaped => {
                f.write_str("GitHub login must not look like an access or refresh token")
            }
            Self::NotStored => f.write_str("Could not save the GitHub login."),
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
    read_bool(settings, KEY_GITHUB_ACCOUNT, true)
}

/// Stored stop flag. Missing settings keep automatic updates off.
#[must_use]
pub fn stop_automatic_archive_updates(settings: Option<&gio::Settings>) -> bool {
    let stored = settings.and_then(|settings| {
        if !schema_has(settings, KEY_STOP_AUTOMATIC_ARCHIVE_UPDATES) {
            note_missing(settings);
            return None;
        }
        Some(settings.boolean(KEY_STOP_AUTOMATIC_ARCHIVE_UPDATES))
    });
    crate::library::archive_write::automatic_archive_stopped(stored)
}

/// Preferences “Update archives automatically”. Missing settings leave it off.
#[must_use]
pub fn archive_auto_default_on(settings: Option<&gio::Settings>) -> bool {
    !stop_automatic_archive_updates(settings)
}

/// Auto-pin the root README. Default off when settings are missing.
#[must_use]
pub fn pin_root_readme(settings: Option<&gio::Settings>) -> bool {
    read_bool(settings, KEY_PIN_ROOT_README, false)
}

/// Heading Index visibility. Default false when settings are missing.
#[must_use]
pub fn show_index(settings: Option<&gio::Settings>) -> bool {
    read_bool(settings, KEY_SHOW_INDEX, false)
}

/// Open a markdown preview with YAML front matter hidden. Default off.
#[must_use]
pub fn auto_hide_yaml_front_matter(settings: Option<&gio::Settings>) -> bool {
    read_bool(settings, KEY_AUTO_HIDE_YAML_FRONT_MATTER, false)
}

#[must_use]
pub fn open_tools_when_wide(settings: Option<&gio::Settings>) -> bool {
    read_bool(settings, KEY_OPEN_TOOLS_WHEN_WIDE, false)
}

#[must_use]
pub fn app_success_sound(settings: Option<&gio::Settings>) -> bool {
    read_bool(settings, KEY_APP_SUCCESS_SOUND, false)
}

#[cfg(test)]
pub(crate) fn set_test_app_success_sound(
    settings: &gio::Settings,
    enabled: bool,
) -> Result<(), SettingsWriteError> {
    write_bool(settings, KEY_APP_SUCCESS_SOUND, enabled)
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
    let Some(raw) = read_string(settings, KEY_GITHUB_LOGIN) else {
        return String::new();
    };
    normalize_github_login(&raw).unwrap_or_default()
}

/// Store a public GitHub login (trimmed). Empty clears the key. Token-shaped values are not written.
/// `Err` when settings are missing or the key cannot be written.
pub fn store_github_login(
    settings: Option<&gio::Settings>,
    login: &str,
) -> Result<(), GithubLoginError> {
    let normalized = normalize_github_login(login)?;
    let Some(settings) = settings else {
        return Err(GithubLoginError::NotStored);
    };
    write_string(settings, KEY_GITHUB_LOGIN, &normalized).map_err(|_| GithubLoginError::NotStored)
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
    let Some(raw) = read_string(settings, KEY_GITHUB_CLIENT_ID) else {
        return String::new();
    };
    normalize_github_client_id(&raw).unwrap_or_default()
}

/// Store a public GitHub App client ID (trimmed). Empty clears the key. Token-shaped values are not written.
#[cfg(test)]
pub fn store_github_client_id(
    settings: Option<&gio::Settings>,
    client_id: &str,
) -> Result<(), GithubLoginError> {
    let normalized = normalize_github_client_id(client_id)?;
    let Some(settings) = settings else {
        return Err(GithubLoginError::NotStored);
    };
    write_string(settings, KEY_GITHUB_CLIENT_ID, &normalized)
        .map_err(|_| GithubLoginError::NotStored)
}

#[cfg(debug_assertions)]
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
    let exe = std::env::current_exe().ok();
    #[cfg(debug_assertions)]
    {
        schema_dirs_for(
            std::env::current_dir().ok().as_deref(),
            exe.as_deref(),
            Some(Path::new(env!("CARGO_MANIFEST_DIR"))),
        )
    }
    #[cfg(not(debug_assertions))]
    schema_dirs_for(None, exe.as_deref(), None)
}

/// Schema directories for an uninstalled run. `share/` sits next to the
/// executable (Windows and macOS bundles, and a `bin/` + `share/` layout).
/// Debug builds also search the current `data/` directory and this crate.
fn schema_dirs_for(
    cwd: Option<&Path>,
    exe: Option<&Path>,
    manifest_dir: Option<&Path>,
) -> Vec<PathBuf> {
    let mut dirs = Vec::new();
    #[cfg(debug_assertions)]
    if let Some(cwd) = cwd {
        push_dir(&mut dirs, cwd.join("data"));
        push_dir(&mut dirs, cwd.join("build").join("data"));
    }
    for dir in installed_schema_dirs(exe) {
        push_dir(&mut dirs, dir);
    }
    #[cfg(debug_assertions)]
    if let Some(manifest) = manifest_dir {
        push_dir(&mut dirs, manifest.join("data"));
    }
    #[cfg(not(debug_assertions))]
    {
        let _ = (cwd, manifest_dir);
    }
    dirs
}

/// Installed schema folders beside the executable. No current directory and
/// no crate manifest path. A macOS bundle keeps schemas under Contents/Resources.
fn installed_schema_dirs(exe: Option<&Path>) -> Vec<PathBuf> {
    let mut dirs = Vec::new();
    let Some(exe_dir) = exe.and_then(Path::parent) else {
        return dirs;
    };
    push_dir(&mut dirs, exe_dir.join("data"));
    push_dir(&mut dirs, exe_dir.join("share"));
    push_dir(
        &mut dirs,
        exe_dir.join("share").join("glib-2.0").join("schemas"),
    );
    push_dir(&mut dirs, exe_dir.to_path_buf());
    if let Some(grand) = exe_dir.parent() {
        push_dir(&mut dirs, grand.join("data"));
        push_dir(&mut dirs, grand.join("share"));
        push_dir(
            &mut dirs,
            grand.join("share").join("glib-2.0").join("schemas"),
        );
        push_dir(
            &mut dirs,
            grand
                .join("Resources")
                .join("share")
                .join("glib-2.0")
                .join("schemas"),
        );
    }
    dirs
}

fn push_dir(dirs: &mut Vec<PathBuf>, path: PathBuf) {
    if !dirs.iter().any(|have| have == &path) {
        dirs.push(path);
    }
}

fn schema_has(settings: &gio::Settings, key: &str) -> bool {
    settings
        .settings_schema()
        .is_some_and(|schema| schema.has_key(key))
}

fn note_missing(settings: &gio::Settings) {
    static ONCE: OnceLock<()> = OnceLock::new();
    let Some(schema) = settings.settings_schema() else {
        return;
    };
    let missing: Vec<&str> = REQUIRED_KEYS
        .iter()
        .copied()
        .filter(|key| !schema.has_key(key))
        .collect();
    if missing.is_empty() {
        return;
    }
    ONCE.get_or_init(|| {
        eprintln!(
            "git-mgr: the settings schema is missing keys: {}",
            missing.join(", ")
        );
    });
}

fn read_bool(settings: Option<&gio::Settings>, key: &str, default: bool) -> bool {
    let Some(settings) = settings else {
        return default;
    };
    if !schema_has(settings, key) {
        note_missing(settings);
        return default;
    }
    settings.boolean(key)
}

fn read_string(settings: Option<&gio::Settings>, key: &str) -> Option<String> {
    let settings = settings?;
    if !schema_has(settings, key) {
        note_missing(settings);
        return None;
    }
    Some(settings.string(key).to_string())
}

fn write_bool(settings: &gio::Settings, key: &str, value: bool) -> Result<(), SettingsWriteError> {
    if !schema_has(settings, key) {
        note_missing(settings);
        return Err(SettingsWriteError::NotStored);
    }
    settings
        .set_boolean(key, value)
        .map_err(|_| SettingsWriteError::NotStored)
}

fn write_string(
    settings: &gio::Settings,
    key: &str,
    value: &str,
) -> Result<(), SettingsWriteError> {
    if !schema_has(settings, key) {
        note_missing(settings);
        return Err(SettingsWriteError::NotStored);
    }
    settings
        .set_string(key, value)
        .map_err(|_| SettingsWriteError::NotStored)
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
        assert_eq!(
            store_github_login(None, "  ada  "),
            Err(GithubLoginError::NotStored)
        );
        assert_eq!(
            store_github_login(None, ""),
            Err(GithubLoginError::NotStored)
        );
        assert!(store_projects_folder(None, None).is_err());
        assert!(store_projects_folder(None, Some(Path::new("/tmp"))).is_err());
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
    fn stale_schema_opens_and_missing_keys_use_defaults() {
        if option_env!("GM_TEST_SCHEMA_DIR").is_none() {
            eprintln!(
                "skipping stale_schema_opens_and_missing_keys_use_defaults: GM_TEST_SCHEMA_DIR is unset because glib-compile-schemas did not compile the schema"
            );
            return;
        }
        let dir = unique_dir();
        compile_schema_xml(
            &dir,
            &format!(
                r#"<?xml version="1.0" encoding="UTF-8"?>
<schemalist>
  <schema id="{APP_ID}" path="/io/github/gitmanager/GitManager/">
    <key name="style-variant" type="s">
      <default>'follow'</default>
    </key>
  </schema>
</schemalist>
"#
            ),
        );
        let source = gio::SettingsSchemaSource::from_directory(&dir, None, false).expect("source");
        let settings = load_from(&source).expect("stale schema opens");
        assert_eq!(style_variant(Some(&settings)), "follow");
        assert!(load_projects_folder(Some(&settings)).is_none());
        assert_eq!(load_github_login(Some(&settings)), "");
        assert!(github_account_enabled(Some(&settings)));
        assert!(!show_index(Some(&settings)));
        assert!(show_line_numbers(Some(&settings)));
        assert!(store_projects_folder(Some(&settings), None).is_err());
        assert_eq!(
            store_github_login(Some(&settings), "ada"),
            Err(GithubLoginError::NotStored)
        );
        assert!(set_github_account(&settings, false).is_err());
        assert!(github_account_enabled(Some(&settings)));
        assert_eq!(pdf_default_zoom(Some(&settings)), "100");
        assert!(set_pdf_default_zoom(&settings, "125").is_err());
        assert_eq!(pdf_default_zoom(Some(&settings)), "100");
        assert!(load().is_some(), "compiled test schema");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[gtk::test]
    fn complete_local_schema_wins_over_stale() {
        if option_env!("GM_TEST_SCHEMA_DIR").is_none() {
            eprintln!(
                "skipping complete_local_schema_wins_over_stale: GM_TEST_SCHEMA_DIR is unset because glib-compile-schemas did not compile the schema"
            );
            return;
        }
        let root = unique_dir();
        let stale = root.join("stale");
        let complete = root.join("complete");
        compile_schema_xml(
            &stale,
            &format!(
                r#"<?xml version="1.0" encoding="UTF-8"?>
<schemalist>
  <schema id="{APP_ID}" path="/io/github/gitmanager/GitManager/">
    <key name="style-variant" type="s">
      <default>'dark'</default>
    </key>
  </schema>
</schemalist>
"#
            ),
        );
        compile_schema_xml(
            &complete,
            include_str!("../../data/io.github.gitmanager.GitManager.gschema.xml"),
        );
        for dirs in [
            vec![stale.clone(), complete.clone()],
            vec![complete.clone(), stale.clone()],
        ] {
            let settings = load_best_compiled(&dirs).expect("schema");
            assert!(
                schema_has(&settings, KEY_PROJECTS_FOLDER),
                "complete schema is chosen"
            );
            assert!(schema_has(&settings, KEY_GITHUB_LOGIN));
            assert_eq!(load_github_login(Some(&settings)), "");
        }
        let only = load_best_compiled(&[stale]).expect("stale only");
        assert!(!schema_has(&only, KEY_PROJECTS_FOLDER));
        assert!(load_projects_folder(Some(&only)).is_none());
        assert!(store_projects_folder(Some(&only), None).is_err());
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn schema_dirs_include_share_beside_executable_and_repo_data() {
        let exe = PathBuf::from("apps").join("Git Manager").join("git-mgr");
        let manifest = PathBuf::from("repo");
        let cwd = Path::new("work");
        let dirs = schema_dirs_for(Some(cwd), Some(&exe), Some(&manifest));
        #[cfg(debug_assertions)]
        {
            assert!(dirs.iter().any(|dir| dir == &cwd.join("data")));
            assert!(dirs
                .iter()
                .any(|dir| dir == &cwd.join("build").join("data")));
            assert!(dirs.iter().any(|dir| dir == &manifest.join("data")));
        }
        assert!(dirs
            .iter()
            .any(|dir| { dir == &PathBuf::from("apps").join("Git Manager").join("share") }));
        assert!(dirs.iter().any(|dir| {
            dir == &PathBuf::from("apps")
                .join("Git Manager")
                .join("share")
                .join("glib-2.0")
                .join("schemas")
        }));
        assert!(dirs
            .iter()
            .all(|dir| !dir.components().any(|part| part.as_os_str() == "..")));
        let macos_exe = PathBuf::from("/Applications")
            .join("Foo.app")
            .join("Contents")
            .join("MacOS")
            .join("git-mgr");
        let bundle = PathBuf::from("/Applications")
            .join("Foo.app")
            .join("Contents")
            .join("Resources")
            .join("share")
            .join("glib-2.0")
            .join("schemas");
        let macos = schema_dirs_for(Some(cwd), Some(&macos_exe), Some(&manifest));
        assert!(macos.iter().any(|dir| dir == &bundle));
        let release = installed_schema_dirs(Some(&exe));
        let release_macos = installed_schema_dirs(Some(&macos_exe));
        assert!(release.iter().all(|dir| dir != &bundle));
        assert!(release_macos.iter().any(|dir| dir == &bundle));
        for dir in release.iter().chain(release_macos.iter()) {
            assert!(
                !dir.starts_with(cwd) && !dir.starts_with(&manifest),
                "release candidate includes a dev path: {}",
                dir.display()
            );
        }
        let searched = schema_search_dirs();
        #[cfg(debug_assertions)]
        assert!(
            searched.iter().any(|dir| dir.ends_with("data")),
            "debug schema search includes a data directory"
        );
        #[cfg(not(debug_assertions))]
        {
            assert_eq!(dirs, release);
            assert_eq!(macos, release_macos);
            let running = std::env::current_exe().ok();
            assert_eq!(searched, installed_schema_dirs(running.as_deref()));
        }
        let settings = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("src/app/settings.rs");
        let text = std::fs::read_to_string(&settings).expect("read settings");
        let outside_repo = concat!("/", "../", "../data");
        assert!(
            !text.contains(outside_repo),
            "schema search must use the repository data directory"
        );
    }

    #[test]
    fn sources_do_not_touch_gio_settings_outside_owner() {
        let banned = [
            ".boolean(",
            ".set_boolean(",
            ".set_string(",
            ".set_strv(",
            ".strv(",
            ".bind(KEY_",
            "settings.bind(",
            "create_action(",
            "settings.string(",
            ".string(KEY_",
            ".string(crate::settings::KEY_",
            ".int(KEY_",
            ".uint(KEY_",
            ".double(KEY_",
            ".enum_(KEY_",
            ".set_int(KEY_",
            ".set_value(KEY_",
            ".value(KEY_",
            ".int(crate::settings::KEY_",
            ".uint(crate::settings::KEY_",
            ".double(crate::settings::KEY_",
            ".enum_(crate::settings::KEY_",
            ".set_int(crate::settings::KEY_",
            ".set_value(crate::settings::KEY_",
            ".value(crate::settings::KEY_",
        ];
        let owner = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("src/app/settings.rs");
        for path in rust_sources() {
            if path == owner {
                continue;
            }
            let text = std::fs::read_to_string(&path).expect("read rust");
            for needle in banned {
                assert!(
                    !text.contains(needle),
                    "{} contains {needle}",
                    path.display()
                );
            }
        }
    }

    fn compile_schema_xml(dir: &Path, xml: &str) {
        std::fs::create_dir_all(dir).expect("schema dir");
        std::fs::write(dir.join(SCHEMA_XML), xml).expect("schema xml");
        let status = std::process::Command::new("glib-compile-schemas")
            .arg(dir)
            .status()
            .expect("glib-compile-schemas");
        assert!(status.success(), "compile {}", dir.display());
    }

    #[test]
    fn pdf_default_zoom_missing_or_unknown_is_100() {
        assert_eq!(pdf_default_zoom(None), "100");
        assert_eq!(normalize_pdf_default_zoom(None), "100");
        assert_eq!(normalize_pdf_default_zoom(Some("nope")), "100");
        assert_eq!(normalize_pdf_default_zoom(Some("50")), "100");
        assert_eq!(normalize_pdf_default_zoom(Some("fit-width")), "fit-width");
        assert_eq!(normalize_pdf_default_zoom(Some("fit-page")), "fit-page");
        assert_eq!(normalize_pdf_default_zoom(Some("100")), "100");
        assert_eq!(normalize_pdf_default_zoom(Some("125")), "125");
        assert_eq!(normalize_pdf_default_zoom(Some("150")), "150");
        assert_eq!(normalize_pdf_default_zoom(Some("200")), "200");
        let xml = include_str!("../../data/io.github.gitmanager.GitManager.gschema.xml");
        let key = xml
            .split("<key name=\"pdf-default-zoom\"")
            .nth(1)
            .expect("pdf-default-zoom");
        assert!(key.contains("<default>'100'</default>"));
        for token in ["fit-width", "fit-page", "100", "125", "150", "200"] {
            assert!(
                key.contains(&format!("<choice value=\"{token}\"/>")),
                "missing choice {token}"
            );
        }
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
        out
    }

    fn collect_rust(dir: &Path, out: &mut Vec<PathBuf>) {
        let Ok(entries) = std::fs::read_dir(dir) else {
            return;
        };
        for entry in entries.flatten() {
            let path = entry.path();
            if path.is_dir() {
                if path.ends_with("src/build/vendor") {
                    continue;
                }
                collect_rust(&path, out);
                continue;
            }
            if path.extension().and_then(|ext| ext.to_str()) == Some("rs") {
                out.push(path);
            }
        }
    }
}
