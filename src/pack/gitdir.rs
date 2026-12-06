//! Sanitized `.git/` members: objects, refs, HEAD, packed-refs, index, minimal config.
//!
//! Hooks, reflogs, and credential material stay out. The index is included
//! when it is a regular file. Symlinks under `.git` are not followed.

use std::collections::BTreeMap;
use std::fs;
use std::io::ErrorKind;
use std::path::Path;

use super::membership::zip_path;
use super::{Body, PackError, Planned};

pub(crate) fn collect(
    repo: &git2::Repository,
    planned: &mut BTreeMap<String, Planned>,
) -> Result<(), PackError> {
    let git_dir = repo.path();
    for name in ["HEAD", "packed-refs", "index"] {
        push_file(git_dir, name, planned)?;
    }
    collect_clone_state(repo, planned)?;
    walk(&git_dir.join("refs"), ".git/refs", planned)?;
    walk(&git_dir.join("objects"), ".git/objects", planned)?;
    let text = minimal_config(repo)?;
    planned.insert(
        ".git/config".to_string(),
        Planned {
            zip_path: ".git/config".to_string(),
            body: Body::Text(text),
            store: false,
        },
    );
    Ok(())
}

pub(crate) fn collect_clone_state(
    repo: &git2::Repository,
    planned: &mut BTreeMap<String, Planned>,
) -> Result<(), PackError> {
    crate::worktree::clone_record::validate_private_dir(repo.path())?;
    let private = repo.path().join("git-manager");
    match fs::read_dir(&private) {
        Ok(entries) => {
            for entry in entries {
                let entry = entry?;
                let name = entry.file_name();
                let name = name.to_str().ok_or(PackError::UnsafePath)?;
                if name.starts_with("source-backup-") {
                    if !entry.file_type()?.is_dir() {
                        return Err(PackError::UnsafePath);
                    }
                    collect_recovery(&entry.path(), &format!(".git/git-manager/{name}"), planned)?;
                }
            }
        }
        Err(err) if err.kind() == ErrorKind::NotFound => {}
        Err(err) => return Err(err.into()),
    }
    let path = repo
        .path()
        .join(crate::worktree::clone_record::PRIVATE_CLONE_REL);
    match fs::symlink_metadata(&path) {
        Ok(meta) if !meta.file_type().is_file() || meta.len() > 1024 * 1024 => {
            return Err(PackError::Io(std::io::Error::new(
                ErrorKind::InvalidData,
                "invalid private clone state",
            )));
        }
        Ok(_) => {
            let workdir = repo.workdir().ok_or(PackError::NotARepository)?;
            let state = crate::worktree::clone_record::read_clone_state_checked(workdir)?
                .ok_or_else(|| {
                    std::io::Error::new(ErrorKind::InvalidData, "missing clone state")
                })?;
            let body = state.body();
            let zip_path = format!(".git/{}", crate::worktree::clone_record::PRIVATE_CLONE_REL);
            planned.insert(
                zip_path.clone(),
                Planned {
                    zip_path,
                    body: Body::Text(body),
                    store: false,
                },
            );
        }
        Err(err) if err.kind() == ErrorKind::NotFound => {}
        Err(err) => return Err(err.into()),
    }
    Ok(())
}

fn collect_recovery(
    dir: &Path,
    prefix: &str,
    planned: &mut BTreeMap<String, Planned>,
) -> Result<(), PackError> {
    for entry in fs::read_dir(dir)? {
        let entry = entry?;
        let name = entry.file_name();
        let name = name.to_str().ok_or(PackError::UnsafePath)?;
        let child = format!("{prefix}/{name}");
        zip_path(Path::new(&child))?;
        let meta = fs::symlink_metadata(entry.path())?;
        if meta.is_dir() {
            collect_recovery(&entry.path(), &child, planned)?;
        } else if meta.is_file() {
            use std::os::unix::fs::MetadataExt;
            if meta.nlink() != 1 {
                return Err(PackError::UnsafePath);
            }
            planned.insert(
                child.clone(),
                Planned {
                    zip_path: child,
                    body: Body::File(entry.path()),
                    store: false,
                },
            );
        } else {
            return Err(PackError::UnsafePath);
        }
    }
    Ok(())
}

fn push_file(
    git_dir: &Path,
    name: &str,
    planned: &mut BTreeMap<String, Planned>,
) -> Result<(), PackError> {
    let abs = git_dir.join(name);
    let meta = match fs::symlink_metadata(&abs) {
        Ok(meta) => meta,
        Err(err) if err.kind() == ErrorKind::NotFound => return Ok(()),
        Err(err) => return Err(err.into()),
    };
    if !meta.is_file() {
        return Ok(());
    }
    let zip_path = format!(".git/{name}");
    planned.insert(
        zip_path.clone(),
        Planned {
            zip_path,
            body: Body::File(abs),
            store: false,
        },
    );
    Ok(())
}

fn walk(
    dir: &Path,
    zip_dir: &str,
    planned: &mut BTreeMap<String, Planned>,
) -> Result<(), PackError> {
    let entries = match fs::read_dir(dir) {
        Ok(entries) => entries,
        Err(err) if err.kind() == ErrorKind::NotFound => return Ok(()),
        Err(err) => return Err(err.into()),
    };
    for entry in entries {
        let entry = entry?;
        let os_name = entry.file_name();
        let Some(name) = os_name.to_str() else {
            return Err(PackError::UnsafePath);
        };
        if name.ends_with(".lock") {
            continue;
        }
        let abs = entry.path();
        let meta = fs::symlink_metadata(&abs)?;
        let child = format!("{zip_dir}/{name}");
        let _ = zip_path(Path::new(&child))?;
        if meta.is_dir() {
            if zip_dir == ".git/objects" && name == "info" {
                continue;
            }
            walk(&abs, &child, planned)?;
            continue;
        }
        if meta.is_file() {
            planned.insert(
                child.clone(),
                Planned {
                    zip_path: child,
                    body: Body::File(abs),
                    store: false,
                },
            );
        }
    }
    Ok(())
}

fn minimal_config(repo: &git2::Repository) -> Result<String, PackError> {
    let mut items = Vec::new();
    if let Ok(config) = repo.config() {
        if let Ok(local) = config.open_level(git2::ConfigLevel::Local) {
            local.entries(None)?.for_each(|entry| {
                let Some(name) = entry.name() else {
                    return;
                };
                let Some(value) = entry.value() else {
                    return;
                };
                if let Some(item) = keep_config(name, value) {
                    items.push(item);
                }
            })?;
        }
    }
    ensure_core_default(&mut items, "repositoryformatversion", "0");
    ensure_core_default(&mut items, "filemode", "true");
    ensure_core_default(&mut items, "bare", "false");
    items.sort_by(|left, right| {
        left.section
            .cmp(&right.section)
            .then(left.sub.cmp(&right.sub))
            .then(left.key.cmp(&right.key))
    });
    Ok(emit(&items))
}

struct CfgItem {
    section: String,
    sub: String,
    key: String,
    value: String,
}

fn ensure_core_default(items: &mut Vec<CfgItem>, key: &str, value: &str) {
    let present = items
        .iter()
        .any(|item| item.section == "core" && item.sub.is_empty() && item.key == key);
    if present {
        return;
    }
    items.push(CfgItem {
        section: "core".to_string(),
        sub: String::new(),
        key: key.to_string(),
        value: value.to_string(),
    });
}

fn keep_config(name: &str, value: &str) -> Option<CfgItem> {
    if name_is_secret(name) || value.chars().any(char::is_control) {
        return None;
    }
    if let Some(key) = name.strip_prefix("core.") {
        if !matches!(
            key,
            "repositoryformatversion"
                | "filemode"
                | "bare"
                | "symlinks"
                | "logallrefupdates"
                | "ignorecase"
                | "precomposeunicode"
        ) || value_is_secret(value)
        {
            return None;
        }
        return Some(item("core", "", key, value));
    }
    if let Some((sub, key)) = split_key(
        "remote.",
        name,
        &["url", "fetch", "push", "mirror", "tagopt"],
    ) {
        let value = if key == "url" {
            redact_url(value)?
        } else {
            value.to_string()
        };
        if value_is_secret(&value) || !section_ok(&sub) {
            return None;
        }
        return Some(item("remote", &sub, key, &value));
    }
    if let Some((sub, key)) = split_key("branch.", name, &["remote", "merge"]) {
        if value_is_secret(value) || !section_ok(&sub) {
            return None;
        }
        return Some(item("branch", &sub, key, value));
    }
    None
}

fn item(section: &str, sub: &str, key: &str, value: &str) -> CfgItem {
    CfgItem {
        section: section.to_string(),
        sub: sub.to_string(),
        key: key.to_string(),
        value: value.to_string(),
    }
}

fn split_key<'a>(prefix: &str, name: &'a str, keys: &[&'a str]) -> Option<(String, &'a str)> {
    let rest = name.strip_prefix(prefix)?;
    for key in keys {
        let suffix = format!(".{key}");
        if let Some(sub) = rest.strip_suffix(&suffix) {
            if !sub.is_empty() {
                return Some((sub.to_string(), *key));
            }
        }
    }
    None
}

fn section_ok(sub: &str) -> bool {
    !sub.is_empty()
        && !sub.contains('"')
        && !sub.contains(']')
        && !sub.contains('\n')
        && !sub.contains('\\')
}

fn name_is_secret(name: &str) -> bool {
    let lower = name.to_ascii_lowercase();
    lower.contains("credential")
        || lower.contains("helper")
        || lower.contains("extraheader")
        || lower.contains("askpass")
        || lower.contains("token")
        || lower.contains("password")
        || lower.contains("secret")
}

pub(crate) fn value_is_secret(value: &str) -> bool {
    let lower = value.to_ascii_lowercase();
    lower.contains("x-access-token")
        || lower.contains("bearer ")
        || lower.contains("authorization:")
        || value.contains("ghp_")
        || value.contains("gho_")
        || value.contains("github_pat_")
        || value.contains("glpat-")
}

fn redact_url(url: &str) -> Option<String> {
    if url.chars().any(char::is_control) {
        return None;
    }
    let Some((scheme, rest)) = url.split_once("://") else {
        if value_is_secret(url) {
            return None;
        }
        return Some(url.to_string());
    };
    let hostpath = match rest.split_once('@') {
        Some((userinfo, host))
            if !userinfo.contains('/') && (userinfo.contains(':') || value_is_secret(userinfo)) =>
        {
            host
        }
        _ => rest,
    };
    let cleaned = format!("{scheme}://{hostpath}");
    if value_is_secret(&cleaned) {
        None
    } else {
        Some(cleaned)
    }
}

fn emit(items: &[CfgItem]) -> String {
    let mut out = String::new();
    let mut header = String::new();
    for item in items {
        let next = if item.sub.is_empty() {
            format!("[{}]", item.section)
        } else {
            format!("[{} \"{}\"]", item.section, item.sub)
        };
        if next != header {
            if !out.is_empty() {
                out.push('\n');
            }
            out.push_str(&next);
            out.push('\n');
            header = next;
        }
        let value = quote_value(&item.value);
        out.push('\t');
        out.push_str(&item.key);
        out.push_str(" = ");
        out.push_str(&value);
        out.push('\n');
    }
    out
}

fn quote_value(value: &str) -> String {
    if value.is_empty()
        || value.contains(' ')
        || value.contains('#')
        || value.contains(';')
        || value.contains('"')
    {
        format!("\"{}\"", value.replace('"', ""))
    } else {
        value.to_string()
    }
}
