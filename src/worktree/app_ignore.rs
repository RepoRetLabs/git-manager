//! Ignore rules the app applies to every repository.
//!
//! The list lives in GSettings and in this process. It is never written to a
//! git config file or an ignore file. libgit2 reads it from the open handle.
//! [`super::ignore`] reads the same snapshot.

#[cfg(test)]
use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, RwLock};

/// Shipped defaults. Order is the log directory, then save leftovers.
pub(crate) const DEFAULT_RULES: &[&str] = &[".git-mgr/log/", "*.git-mgr-tmp-*"];

/// The default list before save leftovers were added. A stored copy of this
/// list still means "the shipped default".
const PREVIOUS_DEFAULT: &[&str] = &[".git-mgr/log/"];

/// App rules only add ignores. A leading `!` would override the repository's own `.gitignore`.
pub const NEGATION_REASON: &str =
    "App rules can only add ignores. Un-ignore paths in the repo's .gitignore.";

const MAX_RULE_BYTES: usize = 1024;
const MAX_RULES: usize = 100;

static SNAPSHOT: RwLock<Option<Arc<[String]>>> = RwLock::new(None);
static GENERATION: AtomicU64 = AtomicU64::new(0);

/// Why one rule was refused.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RuleError {
    /// Empty after trim.
    Empty,
    /// A `#` comment.
    Comment,
    /// A newline, carriage return, or NUL.
    Control,
    /// Longer than 1024 bytes.
    TooLong,
    /// Starts with `!`.
    Negation,
}

impl std::fmt::Display for RuleError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Empty => f.write_str("Enter a rule."),
            Self::Comment => f.write_str("A rule can't be a comment."),
            Self::Control => f.write_str("A rule must be one line."),
            Self::TooLong => f.write_str("A rule must be 1024 bytes or less."),
            Self::Negation => f.write_str(NEGATION_REASON),
        }
    }
}

/// A stored copy of the previous shipped list becomes the current default.
/// Any other list is returned unchanged.
#[must_use]
pub(crate) fn upgrade_stored_default(stored: Vec<String>) -> Vec<String> {
    let previous: Vec<String> = PREVIOUS_DEFAULT
        .iter()
        .map(|rule| (*rule).to_string())
        .collect();
    if stored == previous {
        default_rules()
    } else {
        stored
    }
}

/// The default list, owned. Order follows [`DEFAULT_RULES`].
#[must_use]
pub(crate) fn default_rules() -> Vec<String> {
    DEFAULT_RULES
        .iter()
        .map(|rule| (*rule).to_string())
        .collect()
}

/// Trim and check one rule. The `Ok` string is what gets stored.
pub fn validate_rule(raw: &str) -> Result<String, RuleError> {
    let rule = raw.trim();
    if rule.is_empty() {
        return Err(RuleError::Empty);
    }
    if rule.starts_with('#') {
        return Err(RuleError::Comment);
    }
    if rule.contains(['\n', '\r']) || rule.as_bytes().contains(&0) {
        return Err(RuleError::Control);
    }
    if rule.len() > MAX_RULE_BYTES {
        return Err(RuleError::TooLong);
    }
    if rule.starts_with('!') {
        return Err(RuleError::Negation);
    }
    Ok(rule.to_string())
}

/// Drop invalid rows, duplicates, and anything past 100. Never panics.
#[must_use]
pub fn sanitize_rules(stored: &[String]) -> Vec<String> {
    let mut out = Vec::new();
    for raw in stored {
        let Ok(rule) = validate_rule(raw) else {
            continue;
        };
        if out.iter().any(|kept: &String| kept == &rule) {
            continue;
        }
        if out.len() >= MAX_RULES {
            break;
        }
        out.push(rule);
    }
    out
}

/// Duplicate and cap errors for the Preferences row.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ListError {
    /// The rule is already stored.
    Duplicate,
    /// The list already has 100 rules.
    TooMany,
}

impl std::fmt::Display for ListError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Duplicate => f.write_str("Already in the list."),
            Self::TooMany => f.write_str("The list holds 100 rules."),
        }
    }
}

/// Validate every row, in order, as if each were added to the ones before it.
pub fn prepare_stored(rules: &[String]) -> Result<Vec<String>, AddError> {
    let mut out = Vec::new();
    for raw in rules {
        let rule = validate_addition(&out, raw)?;
        out.push(rule);
    }
    Ok(out)
}

/// `Ok` when `rule` can be appended to `existing`.
pub fn validate_addition(existing: &[String], raw: &str) -> Result<String, AddError> {
    let rule = validate_rule(raw).map_err(AddError::Rule)?;
    if existing.iter().any(|kept| kept == &rule) {
        return Err(AddError::List(ListError::Duplicate));
    }
    if existing.len() >= MAX_RULES {
        return Err(AddError::List(ListError::TooMany));
    }
    Ok(rule)
}

/// A rule error or a list error.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AddError {
    /// [`validate_rule`] refused the text.
    Rule(RuleError),
    /// The list refused another row.
    List(ListError),
}

impl std::fmt::Display for AddError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Rule(err) => write!(f, "{err}"),
            Self::List(err) => write!(f, "{err}"),
        }
    }
}

/// Replace the in-memory list. `rules` equal to the default clears the override.
pub fn set_snapshot(rules: Vec<String>) {
    let sanitized = sanitize_rules(&rules);
    let next = if sanitized == default_rules() {
        None
    } else {
        Some(Arc::<[String]>::from(sanitized))
    };
    let mut slot = SNAPSHOT.write().unwrap_or_else(|err| err.into_inner());
    *slot = next;
    GENERATION.fetch_add(1, Ordering::Relaxed);
}

/// Rules to apply. `None` in the slot means [`DEFAULT_RULES`].
#[must_use]
pub fn snapshot() -> Arc<[String]> {
    let slot = SNAPSHOT.read().unwrap_or_else(|err| err.into_inner());
    match slot.as_ref() {
        Some(rules) => Arc::clone(rules),
        None => Arc::from(default_rules()),
    }
}

/// Bumps on every [`set_snapshot`].
#[cfg(test)]
#[must_use]
pub fn generation() -> u64 {
    GENERATION.load(Ordering::Relaxed)
}

/// Put `rules` on `repo`. Clearing first makes a second call replace the list.
///
/// Nothing is written to disk.
pub fn apply_rules(repo: &git2::Repository, rules: &[String]) -> Result<(), git2::Error> {
    repo.clear_ignore_rules()?;
    if !rules.is_empty() {
        let joined = rules.join("\n");
        repo.add_ignore_rule(&joined)?;
    }
    Ok(())
}

/// Apply [`snapshot`] to `repo`.
pub fn apply(repo: &git2::Repository) -> Result<(), git2::Error> {
    let rules = snapshot();
    apply_rules(repo, &rules)
}

/// True when `rules` differ from [`DEFAULT_RULES`].
#[must_use]
pub fn differs_from_default(rules: &[String]) -> bool {
    rules != default_rules().as_slice()
}

#[cfg(test)]
thread_local! {
    static GIT_ENV: std::cell::RefCell<(Option<PathBuf>, Option<PathBuf>)> =
        const { std::cell::RefCell::new((None, None)) };
}

/// Point ignore-file checks at temp directories for one test.
#[cfg(test)]
pub(crate) fn set_git_env_for_test(home: Option<PathBuf>, xdg: Option<PathBuf>) {
    GIT_ENV.with(|slot| *slot.borrow_mut() = (home, xdg));
}

/// Home directory the test is watching, when one is set.
#[cfg(test)]
pub(crate) fn git_env_home_for_test() -> Option<PathBuf> {
    GIT_ENV.with(|slot| slot.borrow().0.clone())
}

/// XDG config directory the test is watching, when one is set.
#[cfg(test)]
pub(crate) fn git_env_xdg_for_test() -> Option<PathBuf> {
    GIT_ENV.with(|slot| slot.borrow().1.clone())
}

/// One lock for tests that replace the process snapshot.
#[cfg(test)]
pub(crate) fn snapshot_test_lock() -> std::sync::MutexGuard<'static, ()> {
    static LOCK: std::sync::Mutex<()> = std::sync::Mutex::new(());
    LOCK.lock().unwrap_or_else(|err| err.into_inner())
}

#[cfg(test)]
#[path = "app_ignore_tests.rs"]
mod tests;
