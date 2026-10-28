use std::fs;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};

use super::{classify_open_file, jail_preview_src, MediaDeny, OpenClass, OpenHold};

fn joined(parts: &[&str]) -> String {
    let mut out = String::new();
    for part in parts {
        out.push_str(part);
    }
    out
}

#[test]
fn open_class_holds_an_executable_and_opens_a_plain_file() {
    let tmp = tempfile::tempdir().expect("temp");
    let script = tmp.path().join("run.sh");
    fs::write(&script, b"echo hi\n").expect("script");
    let mut perms = fs::metadata(&script).expect("meta").permissions();
    perms.set_mode(0o755);
    fs::set_permissions(&script, perms).expect("mode");
    assert_eq!(
        classify_open_file(&script),
        OpenClass::Hold(OpenHold::Executable),
        "an executable bit was opened"
    );
    let plain = tmp.path().join("notes.txt");
    fs::write(&plain, b"hello\n").expect("plain");
    assert_eq!(
        classify_open_file(&plain),
        OpenClass::Open,
        "a plain file was held"
    );
    let shebang = tmp.path().join("tool");
    fs::write(&shebang, b"#!/bin/sh\necho\n").expect("shebang");
    assert_eq!(
        classify_open_file(&shebang),
        OpenClass::Hold(OpenHold::Shebang),
        "a shebang was opened"
    );
    let elf = tmp.path().join("bin.dat");
    fs::write(&elf, b"\x7fELF\x02\x01").expect("elf");
    assert_eq!(
        classify_open_file(&elf),
        OpenClass::Hold(OpenHold::Elf),
        "an ELF prefix was opened"
    );
    let desktop = tmp.path().join("app.desktop");
    fs::write(&desktop, b"[Desktop Entry]\nType=Link\n").expect("desktop");
    assert_eq!(
        classify_open_file(&desktop),
        OpenClass::Hold(OpenHold::Desktop),
        "a desktop file was opened"
    );
    let exec = tmp.path().join("run.desktop");
    fs::write(&exec, b"[Desktop Entry]\nType=Application\nExec=true\n").expect("exec");
    assert_eq!(
        classify_open_file(&exec),
        OpenClass::Hold(OpenHold::DesktopExec),
        "a desktop Exec line was opened"
    );
    let renamed = tmp.path().join("notes.txt");
    fs::write(&renamed, b"[Desktop Entry]\nType=Application\nExec=true\n")
        .expect("renamed desktop");
    assert_eq!(
        classify_open_file(&renamed),
        OpenClass::Hold(OpenHold::DesktopExec),
        "a desktop entry under another name was opened"
    );
}

#[test]
fn jail_refuses_dotdot_and_absolute_paths() {
    let tmp = tempfile::tempdir().expect("temp");
    let root = tmp.path();
    fs::write(root.join("photo.png"), b"png").expect("png");
    assert_eq!(
        jail_preview_src(root, "../escape.png"),
        Err(MediaDeny::Outside)
    );
    assert_eq!(
        jail_preview_src(root, "docs/../../escape.png"),
        Err(MediaDeny::Outside)
    );
    let outside = root.join("..").join("outside.png");
    let outside = outside.to_str().expect("utf8");
    assert_eq!(jail_preview_src(root, outside), Err(MediaDeny::Absolute));
    assert_eq!(
        jail_preview_src(root, "/etc/passwd"),
        Err(MediaDeny::Absolute)
    );
    assert!(jail_preview_src(root, "photo.png").is_ok());
    std::os::unix::fs::symlink("missing-target", root.join("dangling")).expect("dangling");
    assert_eq!(
        jail_preview_src(root, "dangling"),
        Err(MediaDeny::Outside),
        "a dangling symlink was previewed"
    );
}

#[test]
fn launchers_stay_in_safety_or_the_allowlist() {
    let app_info = joined(&["App", "Info"]);
    let command_new = joined(&["Command", "::new"]);
    let openers = [
        joined(&["xdg-", "open"]),
        joined(&["expl", "orer"]),
        joined(&["\"", "open", "\""]),
        joined(&["'", "open", "'"]),
    ];
    let needles = [
        joined(&["Uri", "Launcher"]),
        joined(&["File", "Launcher"]),
        joined(&["open_", "uri"]),
        joined(&["show_", "uri"]),
        joined(&["launch_default_", "for_uri"]),
        joined(&["launch_", "uris"]),
    ];
    assert_scan_shapes(&command_new, &openers, &app_info);
    let allowed = [
        (
            "host/linux/common/preview/launch.rs",
            "Preview opens a URI or a file only from here.",
        ),
        (
            "app/window/github_auth.rs",
            "GitHub sign-in still opens the device page itself.",
        ),
        (
            "app/window/github_home.rs",
            "GitHub home still opens its compare, pull, and repository pages itself.",
        ),
        (
            "app/window/library_picker.rs",
            "Repository Center still opens the repository page itself.",
        ),
        (
            "app/window/card_open_links.rs",
            "Local Folder still opens the folder itself.",
        ),
        (
            "app/window/files_reveal.rs",
            "Show in Files still reveals the parent folder itself.",
        ),
    ];
    let src = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("src");
    for (rel, reason) in allowed {
        assert!(!reason.is_empty(), "{rel} needs a one-line reason");
        assert!(src.join(rel).is_file(), "missing allowlisted file {rel}");
    }
    let mut files = Vec::new();
    collect_files(&src, &mut files);
    let mut hits = Vec::new();
    for path in files {
        let rel = path
            .strip_prefix(&src)
            .expect("under src")
            .to_string_lossy()
            .replace('\\', "/");
        if allowed.iter().any(|(allow, _)| *allow == rel) {
            continue;
        }
        let bytes = fs::read(&path).unwrap_or_else(|err| panic!("read {rel}: {err}"));
        for needle in &needles {
            if bytes_contain(&bytes, needle) {
                hits.push(format!("{rel} contains {needle}"));
            }
        }
        if token_hit(&bytes, app_info.as_bytes(), true) {
            hits.push(format!("{rel} contains {app_info}"));
        }
        if let Some(opener) = command_shell_hit(&bytes, command_new.as_bytes(), &openers) {
            hits.push(format!("{rel} contains {command_new} {opener}"));
        }
    }
    assert!(
        hits.is_empty(),
        "open calls belong in launch.rs or the allowlist:\n{}",
        hits.join("\n")
    );
    let launch = fs::read(src.join("host/linux/common/preview/launch.rs")).expect("launch");
    assert!(bytes_contain(&launch, &needles[0]));
    let links = fs::read(src.join("app/window/card_open_links.rs")).expect("links");
    assert!(bytes_contain(&links, &needles[1]));
}

fn assert_scan_shapes(marker: &str, openers: &[String], app_info: &str) {
    let call = |arg: &str| format!("{marker}({arg})");
    let xdg = joined(&["\"", "xdg-", "open", "\""]);
    let open = joined(&["\"", "open", "\""]);
    let expl = joined(&["'", "expl", "orer", "'"]);
    let git = joined(&["\"", "git", "\""]);
    assert!(command_shell_hit(call(&xdg).as_bytes(), marker.as_bytes(), openers).is_some());
    assert!(command_shell_hit(call(&open).as_bytes(), marker.as_bytes(), openers).is_some());
    assert!(command_shell_hit(call(&expl).as_bytes(), marker.as_bytes(), openers).is_some());
    assert!(command_shell_hit(call(&git).as_bytes(), marker.as_bytes(), openers).is_none());
    let later = format!("{}.arg({open})", call(&git));
    assert!(command_shell_hit(later.as_bytes(), marker.as_bytes(), openers).is_none());
    let dotted = format!("Gio.{app_info}");
    let desktop = format!("Desktop{app_info}");
    let flags = format!("{app_info}CreateFlags");
    let rust = format!("::{app_info}");
    assert!(!token_hit(dotted.as_bytes(), app_info.as_bytes(), true));
    assert!(!token_hit(desktop.as_bytes(), app_info.as_bytes(), true));
    assert!(!token_hit(flags.as_bytes(), app_info.as_bytes(), true));
    assert!(token_hit(rust.as_bytes(), app_info.as_bytes(), true));
}

fn is_ident_byte(byte: u8) -> bool {
    byte.is_ascii_alphanumeric() || byte == b'_'
}

/// A preceding dot glues the name. The Nautilus desktop launch of this app is
/// not a system opener. A path separator before the name still matches.
fn token_hit(bytes: &[u8], needle: &[u8], dot_glues: bool) -> bool {
    if needle.is_empty() || bytes.len() < needle.len() {
        return false;
    }
    let mut from = 0;
    while let Some(rel) = bytes[from..]
        .windows(needle.len())
        .position(|window| window == needle)
    {
        let idx = from + rel;
        let prev = idx.checked_sub(1).map(|pos| bytes[pos]);
        let next = bytes.get(idx + needle.len()).copied();
        let prev_glues =
            prev.is_some_and(|byte| is_ident_byte(byte) || (dot_glues && byte == b'.'));
        let next_glues = next.is_some_and(is_ident_byte);
        if !prev_glues && !next_glues {
            return true;
        }
        from = idx + 1;
    }
    false
}

fn command_shell_hit<'a>(bytes: &[u8], marker: &[u8], openers: &'a [String]) -> Option<&'a str> {
    if marker.is_empty() || bytes.len() < marker.len() {
        return None;
    }
    let mut from = 0;
    while let Some(rel) = bytes[from..]
        .windows(marker.len())
        .position(|window| window == marker)
    {
        let idx = from + rel;
        let next = bytes.get(idx + marker.len()).copied();
        if next.is_some_and(is_ident_byte) {
            from = idx + 1;
            continue;
        }
        if let Some(arg) = command_arg(bytes, idx + marker.len()) {
            if let Some(opener) = openers.iter().find(|opener| bytes_contain(arg, opener)) {
                return Some(opener.as_str());
            }
        }
        from = idx + marker.len();
    }
    None
}

fn command_arg(bytes: &[u8], mut index: usize) -> Option<&[u8]> {
    while index < bytes.len() && bytes[index].is_ascii_whitespace() {
        index += 1;
    }
    if bytes.get(index) != Some(&b'(') {
        return None;
    }
    let start = index;
    let mut depth = 0usize;
    let mut quote: Option<u8> = None;
    let mut escaped = false;
    while index < bytes.len() && index - start < 512 {
        let byte = bytes[index];
        if let Some(mark) = quote {
            if escaped {
                escaped = false;
            } else if byte == b'\\' {
                escaped = true;
            } else if byte == mark {
                quote = None;
            }
        } else {
            match byte {
                b'"' | b'\'' => quote = Some(byte),
                b'(' => depth += 1,
                b')' => {
                    depth -= 1;
                    if depth == 0 {
                        return Some(&bytes[start..=index]);
                    }
                }
                _ => {}
            }
        }
        index += 1;
    }
    None
}

fn bytes_contain(haystack: &[u8], needle: &str) -> bool {
    let needle = needle.as_bytes();
    haystack
        .windows(needle.len())
        .any(|window| window == needle)
}

fn collect_files(dir: &Path, out: &mut Vec<PathBuf>) {
    let entries = fs::read_dir(dir).unwrap_or_else(|err| panic!("read {}: {err}", dir.display()));
    for entry in entries {
        let entry = entry.unwrap_or_else(|err| panic!("entry: {err}"));
        let path = entry.path();
        let kind = entry
            .file_type()
            .unwrap_or_else(|err| panic!("type {}: {err}", path.display()));
        assert!(!kind.is_symlink(), "symlink under src: {}", path.display());
        if kind.is_dir() {
            collect_files(&path, out);
        } else if kind.is_file() {
            out.push(path);
        }
    }
}
