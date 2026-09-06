//! Local Git history, Restore, confirmed commit, conflict resolution,
//! explicit fetch/push, and Initiate Git.
//!
//! Open paths go through [`resolve_git_worktree`] (gitdir files are data).
//! Product code then opens with [`git2::Repository::open`] and walks commits.
//! Restore moves one local branch to a commit; it hard-resets the worktree
//! only when that branch is HEAD. Changes mode stages worktree bytes as data
//! and commits the index after UI confirm. [`load_worktree_sides`] reads
//! worktree and index bytes as data for A/B (conflicted paths error).
//! Conflicts mode writes a confirmed resolution as data. Fetch and push run
//! only from explicit UI via
//! `auth-git2`. Never fetch from open or from file monitors. No hooks.
//! [`init_repository`] creates a local worktree and writes local `user.name` /
//! `user.email` only. [`clone_repository`] is an explicit clone via `auth-git2`
//! (credential helper / SSH agent). Fetch/Push may use optional
//! [`HttpsPlaintextAuth`] for HTTPS github.com; the token is not written to
//! git config. SSH remotes still use the SSH agent.
//! [`classify_push_readiness`] compares HEAD to the upstream tip without
//! fetch, push, or merge. [`pull_upstream`] merges the tracking tip into
//! HEAD (no rebase, no push). [`add_origin`] sets `origin` once and refuses
//! userinfo.

use std::cmp::Ordering;
use std::collections::HashSet;
use std::fmt;
use std::fs;
use std::os::unix::fs::PermissionsExt;
use std::path::{Component, Path, PathBuf};

use auth_git2::GitAuthenticator;

/// SHA-1 hex length. [`git2::Oid::from_str`] zero-pads shorter strings.
const COMMIT_ID_HEX_LEN: usize = 40;

/// Distinct side-branch colors in the View-all list (wraps).
const LANE_COUNT: u8 = 8;

/// Conventional first-line length. Characters, including spaces.
pub const COMMIT_SUBJECT_LIMIT: usize = 50;
/// Conventional wrap width for the commit comment body.
pub const COMMIT_BODY_WIDTH: usize = 72;

/// A local branch name. Listing does not checkout or fetch.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BranchInfo {
    /// Short name (`main`), not `refs/heads/main`.
    pub name: String,
    pub is_head: bool,
}

/// One commit as shown in the history list.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CommitInfo {
    /// Full hex object id (40-character SHA-1).
    pub id: String,
    pub short_id: String,
    pub subject: String,
    pub author_name: String,
    pub time_seconds: i64,
    /// View-all only: side-branch color when the commit is not on main/master.
    pub lane: Option<CommitLane>,
}

/// Color index and local branch name for a View-all side-branch commit.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CommitLane {
    pub index: u8,
    pub branch: String,
}

/// Full commit message and unified diff versus the first parent.
///
/// `message` and `diff` are UTF-8 with lossy replacement (U+FFFD). They are
/// untrusted data: do not execute them. Binary blobs may appear as git2's
/// "Binary files … differ" marker rather than a text hunk.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CommitPreview {
    pub id: String,
    pub message: String,
    pub diff: String,
}

/// How a path changed versus the first parent.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FileChangeKind {
    Added,
    Deleted,
    Modified,
    Renamed,
    Copied,
}

/// One path in a commit’s first-parent diff.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CommitFile {
    /// Path to show and to read from the new tree (new name if renamed).
    pub path: String,
    pub old_path: Option<String>,
    pub kind: FileChangeKind,
}

/// Before/after blob text for one path. Untrusted data; `binary` means do not render bytes.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FileSides {
    pub path: String,
    pub old_text: Option<String>,
    pub new_text: Option<String>,
    pub binary: bool,
}

/// Highlight kind for a span of before/after text.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AlignKind {
    Removed,
    Added,
    Context,
}

/// Character offsets (GTK text offsets) of added or removed content.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TextMark {
    pub start: usize,
    pub end: usize,
    pub kind: AlignKind,
}

/// Line-aligned before/after text. Marks cover only added/removed spans, not context.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AlignedSides {
    pub left: String,
    pub right: String,
    pub left_marks: Vec<TextMark>,
    pub right_marks: Vec<TextMark>,
}

/// Pair old/new file text like a side-by-side editor (pad where the other side changed).
#[must_use]
pub fn align_sides(old: Option<&str>, new: Option<&str>) -> AlignedSides {
    let old_lines = split_display_lines(old.unwrap_or(""));
    let new_lines = split_display_lines(new.unwrap_or(""));
    let ops = line_diff(&old_lines, &new_lines);
    let mut left = SideBuf::default();
    let mut right = SideBuf::default();
    let mut i = 0;
    while i < ops.len() {
        match ops[i] {
            DiffOp::Equal(ai, bi) => {
                left.push_plain(old_lines[ai]);
                right.push_plain(new_lines[bi]);
                i += 1;
            }
            DiffOp::Delete(_) | DiffOp::Insert(_) => {
                let mut dels = Vec::new();
                let mut ins = Vec::new();
                while i < ops.len() {
                    match ops[i] {
                        DiffOp::Delete(ai) => dels.push(ai),
                        DiffOp::Insert(bi) => ins.push(bi),
                        DiffOp::Equal(_, _) => break,
                    }
                    i += 1;
                }
                let rows = dels.len().max(ins.len());
                for row in 0..rows {
                    let old_line = dels.get(row).copied().map(|ai| old_lines[ai]);
                    let new_line = ins.get(row).copied().map(|bi| new_lines[bi]);
                    push_change_row(&mut left, &mut right, old_line, new_line);
                }
            }
        }
    }
    let (left_text, left_marks) = left.finish();
    let (right_text, right_marks) = right.finish();
    AlignedSides {
        left: left_text,
        right: right_text,
        left_marks,
        right_marks,
    }
}

/// Drop context rows so only added/removed (and their pads) remain.
#[cfg(test)]
#[must_use]
fn keep_changed_lines(aligned: AlignedSides) -> AlignedSides {
    let flags = changed_line_flags(&aligned);
    if !flags.iter().any(|changed| *changed) {
        return aligned;
    }
    let (left, left_marks) = filter_side(&aligned.left, &aligned.left_marks, &flags);
    let (right, right_marks) = filter_side(&aligned.right, &aligned.right_marks, &flags);
    AlignedSides {
        left,
        right,
        left_marks,
        right_marks,
    }
}

/// Inclusive `[start, end]` runs of consecutive changed rows.
#[must_use]
pub fn changed_hunks(changed: &[bool]) -> Vec<(usize, usize)> {
    let mut hunks = Vec::new();
    let mut i = 0;
    while i < changed.len() {
        if !changed[i] {
            i += 1;
            continue;
        }
        let start = i;
        i += 1;
        while i < changed.len() && changed[i] {
            i += 1;
        }
        hunks.push((start, i - 1));
    }
    hunks
}

/// Buffer line indices (0-based) that get a space-rule-space gap after them:
/// the last row of each changed hunk except the final hunk.
#[must_use]
pub fn hunk_separator_lines(changed: &[bool]) -> Vec<usize> {
    changed_hunks(changed)
        .windows(2)
        .map(|pair| pair[0].1)
        .collect()
}

/// Per-row flags: true when that aligned row has an added or removed span.
#[must_use]
pub fn changed_line_flags(aligned: &AlignedSides) -> Vec<bool> {
    let n = split_display_lines(&aligned.left)
        .len()
        .max(split_display_lines(&aligned.right).len());
    let mut flags = vec![false; n];
    paint_changed(&aligned.left, &aligned.left_marks, &mut flags);
    paint_changed(&aligned.right, &aligned.right_marks, &mut flags);
    flags
}

fn paint_changed(text: &str, marks: &[TextMark], flags: &mut [bool]) {
    for mark in marks {
        if let Some(i) = line_index_at_char(text, mark.start) {
            if let Some(flag) = flags.get_mut(i) {
                *flag = true;
            }
        }
    }
}

fn line_index_at_char(text: &str, offset: usize) -> Option<usize> {
    let mut start = 0;
    for (i, line) in split_display_lines(text).into_iter().enumerate() {
        let end = start + line.chars().count() + 1;
        if offset < end {
            return Some(i);
        }
        start = end;
    }
    None
}

#[cfg(test)]
fn filter_side(text: &str, marks: &[TextMark], flags: &[bool]) -> (String, Vec<TextMark>) {
    let mut out = String::new();
    let mut out_marks = Vec::new();
    let mut src = 0;
    let mut dst = 0;
    for (i, line) in split_display_lines(text).into_iter().enumerate() {
        let len = line.chars().count() + 1;
        if flags.get(i).copied().unwrap_or(true) {
            for mark in marks {
                if mark.start >= src && mark.start < src + len {
                    out_marks.push(TextMark {
                        start: mark.start - src + dst,
                        end: mark.end - src + dst,
                        kind: mark.kind,
                    });
                }
            }
            out.push_str(line);
            out.push('\n');
            dst += len;
        }
        src += len;
    }
    (out, out_marks)
}

#[derive(Clone, Copy)]
enum DiffOp {
    Equal(usize, usize),
    Delete(usize),
    Insert(usize),
}

fn split_display_lines(text: &str) -> Vec<&str> {
    if text.is_empty() {
        return Vec::new();
    }
    let mut lines: Vec<&str> = text.split('\n').collect();
    if text.ends_with('\n') {
        lines.pop();
    }
    lines
}

#[derive(Default)]
struct SideBuf {
    text: String,
    marks: Vec<TextMark>,
    chars: usize,
}

impl SideBuf {
    fn push_plain(&mut self, line: &str) {
        self.text.push_str(line);
        self.chars += line.chars().count();
        self.text.push('\n');
        self.chars += 1;
    }

    fn push_pad(&mut self) {
        self.text.push('\n');
        self.chars += 1;
    }

    fn push_marked(&mut self, line: &str, kind: AlignKind) {
        if !line.is_empty() {
            let start = self.chars;
            self.text.push_str(line);
            self.chars += line.chars().count();
            self.marks.push(TextMark {
                start,
                end: self.chars,
                kind,
            });
        }
        self.text.push('\n');
        self.chars += 1;
    }

    fn push_spans(&mut self, pieces: &[(AlignKind, &str)]) {
        for &(kind, piece) in pieces {
            if piece.is_empty() {
                continue;
            }
            let start = self.chars;
            self.text.push_str(piece);
            self.chars += piece.chars().count();
            if matches!(kind, AlignKind::Removed | AlignKind::Added) {
                self.marks.push(TextMark {
                    start,
                    end: self.chars,
                    kind,
                });
            }
        }
        self.text.push('\n');
        self.chars += 1;
    }

    fn finish(self) -> (String, Vec<TextMark>) {
        (self.text, self.marks)
    }
}

fn push_change_row(
    left: &mut SideBuf,
    right: &mut SideBuf,
    old_line: Option<&str>,
    new_line: Option<&str>,
) {
    match (old_line, new_line) {
        (Some(old), Some(new)) if old == new => {
            left.push_plain(old);
            right.push_plain(new);
        }
        (Some(old), Some(new)) if lines_are_similar(old, new) => {
            left.push_spans(&inline_left(old, new));
            right.push_spans(&inline_right(old, new));
        }
        (Some(old), Some(new)) => {
            left.push_marked(old, AlignKind::Removed);
            right.push_marked(new, AlignKind::Added);
        }
        (Some(old), None) => {
            left.push_marked(old, AlignKind::Removed);
            right.push_pad();
        }
        (None, Some(new)) => {
            left.push_pad();
            right.push_marked(new, AlignKind::Added);
        }
        (None, None) => {}
    }
}

fn lines_are_similar(a: &str, b: &str) -> bool {
    if a == b || a.is_empty() || b.is_empty() {
        return a == b;
    }
    let max = a.chars().count().max(b.chars().count());
    let min = a.chars().count().min(b.chars().count());
    if max > 2000 {
        return false;
    }
    let common = char_lcs_len(a, b);
    common * 2 >= max && common * 5 >= min * 2
}

fn char_lcs_len(a: &str, b: &str) -> usize {
    let ac: Vec<char> = a.chars().collect();
    let bc: Vec<char> = b.chars().collect();
    let n = ac.len();
    let m = bc.len();
    if n.saturating_mul(m) > 80_000 {
        return 0;
    }
    let mut prev = vec![0usize; m + 1];
    let mut cur = vec![0usize; m + 1];
    for ch in ac {
        for (j, other) in bc.iter().enumerate() {
            cur[j + 1] = if ch == *other {
                prev[j] + 1
            } else {
                prev[j + 1].max(cur[j])
            };
        }
        std::mem::swap(&mut prev, &mut cur);
        cur.fill(0);
    }
    prev[m]
}

fn tokenize(s: &str) -> Vec<&str> {
    let mut out = Vec::new();
    let mut last = 0;
    let mut prev_word: Option<bool> = None;
    for (i, c) in s.char_indices() {
        let is_word = c.is_alphanumeric() || c == '_';
        if prev_word.is_some_and(|prev| prev != is_word) {
            out.push(&s[last..i]);
            last = i;
        }
        prev_word = Some(is_word);
    }
    if last < s.len() {
        out.push(&s[last..]);
    }
    out
}

fn inline_left<'a>(old: &'a str, new: &str) -> Vec<(AlignKind, &'a str)> {
    let ot = tokenize(old);
    let nt = tokenize(new);
    let mut out = Vec::new();
    for op in line_diff(&ot, &nt) {
        match op {
            DiffOp::Equal(i, _) => out.push((AlignKind::Context, ot[i])),
            DiffOp::Delete(i) => out.push((AlignKind::Removed, ot[i])),
            DiffOp::Insert(_) => {}
        }
    }
    out
}

fn inline_right<'a>(old: &str, new: &'a str) -> Vec<(AlignKind, &'a str)> {
    let ot = tokenize(old);
    let nt = tokenize(new);
    let mut out = Vec::new();
    for op in line_diff(&ot, &nt) {
        match op {
            DiffOp::Equal(_, j) => out.push((AlignKind::Context, nt[j])),
            DiffOp::Insert(j) => out.push((AlignKind::Added, nt[j])),
            DiffOp::Delete(_) => {}
        }
    }
    out
}

fn line_diff(a: &[&str], b: &[&str]) -> Vec<DiffOp> {
    let n = a.len();
    let m = b.len();
    if n == 0 && m == 0 {
        return Vec::new();
    }
    if n.saturating_mul(m) > 250_000 {
        let mut ops = Vec::with_capacity(n + m);
        for i in 0..n {
            ops.push(DiffOp::Delete(i));
        }
        for j in 0..m {
            ops.push(DiffOp::Insert(j));
        }
        return ops;
    }
    let mut dp = vec![vec![0u32; m + 1]; n + 1];
    for i in 0..n {
        for j in 0..m {
            dp[i + 1][j + 1] = if a[i] == b[j] {
                dp[i][j] + 1
            } else {
                dp[i + 1][j].max(dp[i][j + 1])
            };
        }
    }
    let mut ops = Vec::new();
    let mut i = n;
    let mut j = m;
    while i > 0 || j > 0 {
        if i > 0 && j > 0 && a[i - 1] == b[j - 1] {
            ops.push(DiffOp::Equal(i - 1, j - 1));
            i -= 1;
            j -= 1;
        } else if j > 0 && (i == 0 || dp[i][j - 1] >= dp[i - 1][j]) {
            ops.push(DiffOp::Insert(j - 1));
            j -= 1;
        } else {
            ops.push(DiffOp::Delete(i - 1));
            i -= 1;
        }
    }
    ops.reverse();
    ops
}

/// Why [`resolve_git_worktree`] refused a path.
#[derive(Debug)]
pub struct ResolveError {
    message: String,
}

impl ResolveError {
    fn not_found() -> Self {
        Self {
            message: "path not found".into(),
        }
    }

    fn not_a_repository() -> Self {
        Self {
            message: "not a Git repository".into(),
        }
    }

    fn unsafe_gitdir() -> Self {
        Self {
            message: "gitdir pointer is not allowed".into(),
        }
    }

    fn io(err: std::io::Error) -> Self {
        Self {
            message: err.to_string(),
        }
    }
}

impl fmt::Display for ResolveError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.message)
    }
}

impl std::error::Error for ResolveError {}

/// Resolve a CLI / Open / HANDLES_OPEN path to a Git worktree (or a bare repo).
///
/// A worktree directory that contains `.git` (dir or file) stays that path.
/// A `.git` **directory** argument opens its parent. A `.git` **file**
/// (`gitdir: …`) is read as data and opens the worktree; it is never executed.
/// Inner `gitdir` files that contain `..` are refused.
pub fn resolve_git_worktree(path: &Path) -> Result<PathBuf, ResolveError> {
    if !path.exists() {
        return Err(ResolveError::not_found());
    }
    if path.is_file() {
        return resolve_git_file(path);
    }
    if path.is_dir() {
        return resolve_git_directory(path);
    }
    Err(ResolveError::not_a_repository())
}

fn canon(path: &Path) -> Result<PathBuf, ResolveError> {
    fs::canonicalize(path).map_err(|_| ResolveError::not_found())
}

fn looks_like_git_dir(path: &Path) -> bool {
    path.join("HEAD").is_file()
        && (path.join("objects").is_dir() || path.join("commondir").is_file())
}

fn path_has_parent_or_prefix(path: &Path) -> bool {
    path.components()
        .any(|component| matches!(component, Component::ParentDir | Component::Prefix(_)))
}

/// Parse a worktree `.git` file. Relative `gitdir:` paths are joined to the
/// file's parent. NUL bytes are refused. Does not execute the file.
fn read_gitdir_pointer(file: &Path) -> Result<(PathBuf, bool), ResolveError> {
    let bytes = fs::read(file).map_err(ResolveError::io)?;
    if bytes.contains(&0) {
        return Err(ResolveError::unsafe_gitdir());
    }
    let text = String::from_utf8_lossy(&bytes);
    for line in text.lines() {
        let line = line.trim();
        if line.is_empty() {
            continue;
        }
        let Some(rest) = line.strip_prefix("gitdir:") else {
            return Err(ResolveError::not_a_repository());
        };
        let rest = rest.trim();
        if rest.is_empty() {
            return Err(ResolveError::unsafe_gitdir());
        }
        let raw = Path::new(rest);
        if raw.as_os_str().is_empty() {
            return Err(ResolveError::unsafe_gitdir());
        }
        let has_parent = path_has_parent_or_prefix(raw);
        let joined = if raw.is_absolute() {
            raw.to_path_buf()
        } else {
            file.parent()
                .map(|parent| parent.join(raw))
                .unwrap_or_else(|| raw.to_path_buf())
        };
        return Ok((joined, has_parent));
    }
    Err(ResolveError::not_a_repository())
}

fn validate_gitdir_target(target: &Path) -> Result<(), ResolveError> {
    let canon_target = fs::canonicalize(target).map_err(|_| ResolveError::not_a_repository())?;
    if looks_like_git_dir(&canon_target) {
        Ok(())
    } else {
        Err(ResolveError::not_a_repository())
    }
}

/// Canonical gitdir target when `worktree/.git` is a file. `None` if `.git` is
/// a directory (the git dir is inside the worktree).
#[allow(dead_code)] // `library::open_from_library` (P2 wires the UI).
pub(crate) fn worktree_gitdir_target(worktree: &Path) -> Result<Option<PathBuf>, ResolveError> {
    let dot_git = worktree.join(".git");
    if dot_git.is_dir() {
        return Ok(None);
    }
    if !dot_git.is_file() {
        return Ok(None);
    }
    let (target, _) = read_gitdir_pointer(&dot_git)?;
    let canon_target = fs::canonicalize(&target).map_err(|_| ResolveError::not_a_repository())?;
    Ok(Some(canon_target))
}

fn validate_dot_git(dot_git: &Path) -> Result<(), ResolveError> {
    if dot_git.is_dir() {
        if looks_like_git_dir(dot_git) {
            return Ok(());
        }
        return Err(ResolveError::not_a_repository());
    }
    if !dot_git.is_file() {
        return Err(ResolveError::not_a_repository());
    }
    let (target, _) = read_gitdir_pointer(dot_git)?;
    validate_gitdir_target(&target)
}

fn worktree_from_inner_gitdir(file: &Path) -> Result<PathBuf, ResolveError> {
    let bytes = fs::read(file).map_err(ResolveError::io)?;
    if bytes.contains(&0) {
        return Err(ResolveError::unsafe_gitdir());
    }
    let text = String::from_utf8_lossy(&bytes);
    let raw = text
        .lines()
        .map(str::trim)
        .find(|line| !line.is_empty())
        .unwrap_or("");
    if raw.is_empty() {
        return Err(ResolveError::unsafe_gitdir());
    }
    let pointed = Path::new(raw);
    if path_has_parent_or_prefix(pointed) {
        return Err(ResolveError::unsafe_gitdir());
    }
    let joined = if pointed.is_absolute() {
        pointed.to_path_buf()
    } else {
        file.parent()
            .map(|parent| parent.join(pointed))
            .unwrap_or_else(|| pointed.to_path_buf())
    };
    let git_file = canon(&joined)?;
    let parent = git_file
        .parent()
        .ok_or_else(ResolveError::not_a_repository)?;
    Ok(canon(parent)?)
}

fn resolve_git_directory(path: &Path) -> Result<PathBuf, ResolveError> {
    let path = canon(path)?;
    let dot_git = path.join(".git");
    if dot_git.exists() {
        validate_dot_git(&dot_git)?;
        return Ok(path);
    }
    if looks_like_git_dir(&path) {
        if path.file_name().is_some_and(|name| name == ".git") {
            let parent = path.parent().ok_or_else(ResolveError::not_a_repository)?;
            return Ok(canon(parent)?);
        }
        let inner = path.join("gitdir");
        if inner.is_file() {
            return worktree_from_inner_gitdir(&inner);
        }
        return Ok(path);
    }
    Err(ResolveError::not_a_repository())
}

fn resolve_git_file(path: &Path) -> Result<PathBuf, ResolveError> {
    let path = canon(path)?;
    if path.file_name().is_some_and(|name| name == "gitdir") {
        return worktree_from_inner_gitdir(&path);
    }
    let (target, has_parent) = read_gitdir_pointer(&path)?;
    if has_parent && path.file_name().is_some_and(|name| name != ".git") {
        return Err(ResolveError::unsafe_gitdir());
    }
    validate_gitdir_target(&target)?;
    let parent = path.parent().ok_or_else(ResolveError::not_a_repository)?;
    let parent_dot = parent.join(".git");
    let named_dot_git = path.file_name().is_some_and(|name| name == ".git");
    let is_worktree_git = named_dot_git
        || fs::canonicalize(&parent_dot)
            .ok()
            .is_some_and(|dot| dot == path);
    if !is_worktree_git {
        return Err(ResolveError::not_a_repository());
    }
    Ok(canon(parent)?)
}

/// Open a local repository. Does not create, clone, or discover a parent.
pub fn open_repository(path: &Path) -> Result<git2::Repository, git2::Error> {
    git2::Repository::open(path)
}

/// Trimmed Git identity is ready when name is non-empty and email is
/// `local@domain` with both sides non-empty and a single `@`.
#[must_use]
pub fn git_identity_ready(name: &str, email: &str) -> bool {
    normalize_git_identity(name, email).is_some()
}

/// Trimmed name and email when [`git_identity_ready`].
#[must_use]
pub fn normalize_git_identity(name: &str, email: &str) -> Option<(String, String)> {
    let name = name.trim();
    let email = email.trim();
    if name.is_empty() {
        return None;
    }
    match email.split_once('@') {
        Some((local, domain))
            if !local.is_empty()
                && !domain.is_empty()
                && !domain.contains('@')
                && !local.contains(char::is_whitespace)
                && !domain.contains(char::is_whitespace) =>
        {
            Some((name.to_string(), email.to_string()))
        }
        _ => None,
    }
}

/// `user.name` / `user.email` from Git's default config (read only).
#[must_use]
pub fn default_git_identity() -> (String, String) {
    let Ok(cfg) = git2::Config::open_default() else {
        return (String::new(), String::new());
    };
    (
        cfg.get_string("user.name").unwrap_or_default(),
        cfg.get_string("user.email").unwrap_or_default(),
    )
}

/// Create a Git worktree at an existing directory.
///
/// Writes **local** `user.name` / `user.email` only. Does not copy template
/// hooks, write global Git config, or create a commit.
pub fn init_repository(path: &Path, name: &str, email: &str) -> Result<PathBuf, git2::Error> {
    let Some((name, email)) = normalize_git_identity(name, email) else {
        return Err(git2::Error::from_str("name and email are required"));
    };
    if !path.is_dir() {
        return Err(git2::Error::from_str("path is not a directory"));
    }
    if path.join(".git").exists() {
        return Err(git2::Error::from_str("already a Git repository"));
    }
    let mut opts = git2::RepositoryInitOptions::new();
    opts.external_template(false);
    opts.initial_head("main");
    let repo = git2::Repository::init_opts(path, &opts)?;
    let config = repo.config()?;
    let mut local = config.open_level(git2::ConfigLevel::Local)?;
    local.set_str("user.name", &name)?;
    local.set_str("user.email", &email)?;
    Ok(path.to_path_buf())
}

/// Clone `url` into `dest` using `auth-git2`. Does not write a GitHub OAuth
/// token into the remote URL. Refuses an existing dest. Checkout disables
/// smudge/clean filters.
pub fn clone_repository(url: &str, dest: &Path) -> Result<PathBuf, git2::Error> {
    if url.is_empty() {
        return Err(git2::Error::from_str("clone URL is empty"));
    }
    if dest.exists() {
        return Err(git2::Error::from_str("destination already exists"));
    }
    let auth = GitAuthenticator::new();
    let git_config = git2::Config::open_default()?;
    let mut repo_builder = git2::build::RepoBuilder::new();
    let mut fetch_options = git2::FetchOptions::new();
    let mut remote_callbacks = git2::RemoteCallbacks::new();
    remote_callbacks.credentials(auth.credentials(&git_config));
    fetch_options.remote_callbacks(remote_callbacks);
    repo_builder.fetch_options(fetch_options);
    let mut checkout = git2::build::CheckoutBuilder::new();
    checkout.disable_filters(true);
    repo_builder.with_checkout(checkout);
    match repo_builder.clone(url, dest) {
        Ok(_) => Ok(dest.to_path_buf()),
        Err(err) => {
            if dest.exists() {
                let _ = fs::remove_dir_all(dest);
            }
            Err(err)
        }
    }
}

/// Add `origin` with `url`. Refuses an existing `origin` (no force). Refuses
/// URLs with userinfo (`@`) so a token cannot land in git config (T12).
pub fn add_origin(path: &Path, url: &str) -> Result<(), git2::Error> {
    let url = url.trim();
    if url.is_empty() {
        return Err(git2::Error::from_str("origin URL is empty"));
    }
    if url.contains('@') {
        return Err(git2::Error::from_str(
            "origin URL must not contain userinfo",
        ));
    }
    let repo = open_repository(path)?;
    if repo.find_remote("origin").is_ok() {
        return Err(git2::Error::from_str("origin already exists"));
    }
    repo.remote("origin", url)?;
    Ok(())
}

/// Open `path` and list commits reachable from HEAD, newest first.
pub fn load_commits(path: &Path) -> Result<Vec<CommitInfo>, git2::Error> {
    list_commits(&open_repository(path)?)
}

/// Open `path` and list local branches. Does not checkout or fetch.
pub fn load_local_branches(path: &Path) -> Result<Vec<BranchInfo>, git2::Error> {
    list_local_branches(&open_repository(path)?)
}

/// Preferred history default: `main`, else `master`.
pub fn primary_branch(branches: &[BranchInfo]) -> Option<&BranchInfo> {
    branches
        .iter()
        .find(|branch| branch.name.eq_ignore_ascii_case("main"))
        .or_else(|| {
            branches
                .iter()
                .find(|branch| branch.name.eq_ignore_ascii_case("master"))
        })
}

/// Branch shown when a repo opens: primary, else HEAD, else first listed.
pub fn default_history_branch(branches: &[BranchInfo]) -> Option<&str> {
    primary_branch(branches)
        .or_else(|| branches.iter().find(|branch| branch.is_head))
        .or_else(|| branches.first())
        .map(|branch| branch.name.as_str())
}

/// Current checkout when Changes has uncommitted work. Does not checkout.
#[must_use]
pub fn changes_auto_branch(status: &WorktreeStatus) -> Option<&str> {
    if status.is_clean() || status.detached || status.unborn {
        None
    } else {
        status.branch.as_deref()
    }
}

/// Branch to select on open: dirty HEAD, else [`default_history_branch`].
#[must_use]
pub fn open_branch_name<'a>(
    status: Option<&'a WorktreeStatus>,
    branches: &'a [BranchInfo],
) -> Option<&'a str> {
    status
        .and_then(changes_auto_branch)
        .or_else(|| default_history_branch(branches))
}

/// Local `refs/heads/*`. `main`/`master` first; others by creation then name.
pub fn list_local_branches(repo: &git2::Repository) -> Result<Vec<BranchInfo>, git2::Error> {
    let mut branches = Vec::new();
    for branch in repo.branches(Some(git2::BranchType::Local))? {
        let (branch, _) = branch?;
        let Some(name) = branch.name()? else {
            continue;
        };
        if name.is_empty() {
            continue;
        }
        branches.push(BranchInfo {
            name: name.to_string(),
            is_head: branch.is_head(),
        });
    }
    branches.sort_by(|a, b| {
        primary_rank(&a.name)
            .cmp(&primary_rank(&b.name))
            .then_with(|| {
                branch_created_seconds(repo, &a.name).cmp(&branch_created_seconds(repo, &b.name))
            })
            .then_with(|| natural_cmp(&a.name, &b.name))
    });
    Ok(branches)
}

/// Open `path` and list commits reachable from local branch `name`.
pub fn load_commits_for_branch(path: &Path, name: &str) -> Result<Vec<CommitInfo>, git2::Error> {
    list_commits_for_branch(&open_repository(path)?, name)
}

/// Walk a local branch like `git log <name>` (newest first). Empty if unborn.
pub fn list_commits_for_branch(
    repo: &git2::Repository,
    name: &str,
) -> Result<Vec<CommitInfo>, git2::Error> {
    let branch = repo.find_branch(name, git2::BranchType::Local)?;
    let Some(oid) = branch.get().target() else {
        return Ok(Vec::new());
    };
    list_commits_from_oid(repo, oid)
}

/// Open `path` and list commits on every local branch (newest first).
pub fn load_all_branch_commits(path: &Path) -> Result<Vec<CommitInfo>, git2::Error> {
    list_all_branch_commits(&open_repository(path)?)
}

/// Union of local branches. Commits not on main/master get a side-branch lane.
pub fn list_all_branch_commits(repo: &git2::Repository) -> Result<Vec<CommitInfo>, git2::Error> {
    let branches = list_local_branches(repo)?;
    if branches.is_empty() {
        return Ok(Vec::new());
    }
    let trunk = default_history_branch(&branches);
    let mut trunk_ids = HashSet::new();
    if let Some(name) = trunk {
        for commit in list_commits_for_branch(repo, name)? {
            trunk_ids.insert(commit.id);
        }
    }
    let side_names: Vec<&str> = branches
        .iter()
        .filter(|branch| trunk.is_none_or(|name| branch.name != name))
        .map(|branch| branch.name.as_str())
        .collect();
    let mut side_ids = Vec::new();
    for name in &side_names {
        let ids: HashSet<String> = list_commits_for_branch(repo, name)?
            .into_iter()
            .map(|commit| commit.id)
            .collect();
        side_ids.push(ids);
    }
    let mut walk = repo.revwalk()?;
    walk.set_sorting(git2::Sort::TOPOLOGICAL | git2::Sort::TIME)?;
    for branch in &branches {
        let git_branch = repo.find_branch(&branch.name, git2::BranchType::Local)?;
        if let Some(oid) = git_branch.get().target() {
            walk.push(oid)?;
        }
    }
    let mut commits = Vec::new();
    let mut seen = HashSet::new();
    for oid in walk {
        let oid = oid?;
        let id = oid.to_string();
        if !seen.insert(id) {
            continue;
        }
        let commit = repo.find_commit(oid)?;
        let mut info = commit_info(&commit);
        if !trunk_ids.contains(&info.id) {
            info.lane = side_ids
                .iter()
                .position(|ids| ids.contains(&info.id))
                .map(|index| CommitLane {
                    index: (index as u8) % LANE_COUNT,
                    branch: side_names[index].to_string(),
                });
        }
        commits.push(info);
    }
    Ok(commits)
}

/// Walk commits like `git log` (HEAD, newest first). Empty if HEAD is unborn.
pub fn list_commits(repo: &git2::Repository) -> Result<Vec<CommitInfo>, git2::Error> {
    let head_oid = match repo.head() {
        Ok(head) => head.target(),
        Err(err) if is_unborn_or_missing_head(&err) => return Ok(Vec::new()),
        Err(err) => return Err(err),
    };
    let Some(head_oid) = head_oid else {
        return Ok(Vec::new());
    };
    list_commits_from_oid(repo, head_oid)
}

fn list_commits_from_oid(
    repo: &git2::Repository,
    oid: git2::Oid,
) -> Result<Vec<CommitInfo>, git2::Error> {
    let mut walk = repo.revwalk()?;
    walk.set_sorting(git2::Sort::TOPOLOGICAL | git2::Sort::TIME)?;
    walk.push(oid)?;
    let mut commits = Vec::new();
    for oid in walk {
        let commit = repo.find_commit(oid?)?;
        commits.push(commit_info(&commit));
    }
    Ok(commits)
}

/// Open `path` and load the preview for a full hex object id.
pub fn load_commit_preview(path: &Path, id: &str) -> Result<CommitPreview, git2::Error> {
    commit_preview(&open_repository(path)?, parse_object_id(id)?)
}

/// Full raw message and first-parent unified diff. Root commits use an empty tree.
pub fn commit_preview(
    repo: &git2::Repository,
    oid: git2::Oid,
) -> Result<CommitPreview, git2::Error> {
    let commit = repo.find_commit(oid)?;
    let diff = first_parent_diff(repo, &commit)?;
    Ok(CommitPreview {
        id: commit.id().to_string(),
        message: String::from_utf8_lossy(commit.message_raw_bytes()).into_owned(),
        diff: format_unified_patch(&diff)?,
    })
}

/// Open `path` and list paths changed in `id` versus the first parent.
pub fn load_commit_files(path: &Path, id: &str) -> Result<Vec<CommitFile>, git2::Error> {
    commit_files(&open_repository(path)?, parse_object_id(id)?)
}

/// Paths in the first-parent diff (added/deleted/modified/renamed/copied).
pub fn commit_files(
    repo: &git2::Repository,
    oid: git2::Oid,
) -> Result<Vec<CommitFile>, git2::Error> {
    let commit = repo.find_commit(oid)?;
    let diff = first_parent_diff(repo, &commit)?;
    let mut files = Vec::new();
    for delta in diff.deltas() {
        let Some(kind) = file_change_kind(delta.status()) else {
            continue;
        };
        let new_path = path_from_diff_file(delta.new_file());
        let old_path = path_from_diff_file(delta.old_file());
        let path = new_path
            .clone()
            .or_else(|| old_path.clone())
            .unwrap_or_else(|| "(unknown)".to_string());
        files.push(CommitFile {
            path,
            old_path,
            kind,
        });
    }
    Ok(files)
}

/// Open `path` and load before/after text for `file_path` in commit `id`.
pub fn load_file_sides(path: &Path, id: &str, file_path: &str) -> Result<FileSides, git2::Error> {
    file_sides(&open_repository(path)?, parse_object_id(id)?, file_path)
}

/// Before (first parent) and after (commit tree) text for one path.
pub fn file_sides(
    repo: &git2::Repository,
    oid: git2::Oid,
    file_path: &str,
) -> Result<FileSides, git2::Error> {
    let files = commit_files(repo, oid)?;
    let file = files
        .iter()
        .find(|file| file.path == file_path || file.old_path.as_deref() == Some(file_path))
        .ok_or_else(|| git2::Error::from_str("path not in commit diff"))?;
    let commit = repo.find_commit(oid)?;
    let new_tree = commit.tree()?;
    let parent_tree = if commit.parent_count() == 0 {
        None
    } else {
        Some(commit.parent(0)?.tree()?)
    };
    let old_lookup = file.old_path.as_deref().unwrap_or(file.path.as_str());
    let (old_binary, old_text) = blob_text_at(repo, parent_tree.as_ref(), old_lookup)?;
    let (new_binary, new_text) = blob_text_at(repo, Some(&new_tree), file.path.as_str())?;
    Ok(FileSides {
        path: file.path.clone(),
        old_text,
        new_text,
        binary: old_binary || new_binary,
    })
}

/// Tip object id of a local branch.
pub fn branch_tip_id(path: &Path, branch: &str) -> Result<String, git2::Error> {
    let repo = open_repository(path)?;
    let git_branch = repo.find_branch(branch, git2::BranchType::Local)?;
    git_branch
        .get()
        .target()
        .map(|oid| oid.to_string())
        .ok_or_else(|| git2::Error::from_str("branch has no tip"))
}

/// Whether `branch` is the current HEAD.
pub fn branch_is_checked_out(path: &Path, branch: &str) -> Result<bool, git2::Error> {
    Ok(open_repository(path)?
        .find_branch(branch, git2::BranchType::Local)?
        .is_head())
}

/// Kind of a staged or unstaged path. Renames may appear as delete+add.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StatusKind {
    Untracked,
    Added,
    Modified,
    Deleted,
    Conflicted,
}

/// Unstaged (index vs worktree) or staged (HEAD vs index) A/B.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StatusSide {
    Unstaged,
    Staged,
}

/// Sidebar landing after a successful repository open. Not a Conflicts mode.
/// `GitHub` is never the open default (`default_sidebar_mode`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SidebarMode {
    GitHub,
    Changes,
    History,
}

/// Conflicts and dirty files land on Changes. A clean tree lands on History.
#[must_use]
pub fn default_sidebar_mode(has_conflicts: bool, has_changes: bool) -> SidebarMode {
    if has_conflicts || has_changes {
        SidebarMode::Changes
    } else {
        SidebarMode::History
    }
}

/// One worktree path as shown in Changes. `path` is relative to the worktree.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StatusEntry {
    pub path: String,
    pub staged: Option<StatusKind>,
    pub unstaged: Option<StatusKind>,
}

/// Working-tree status for Changes mode. No remotes.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WorktreeStatus {
    pub entries: Vec<StatusEntry>,
    pub branch: Option<String>,
    pub detached: bool,
    pub unborn: bool,
}

impl WorktreeStatus {
    #[must_use]
    pub fn is_clean(&self) -> bool {
        self.entries.is_empty()
    }

    #[must_use]
    pub fn has_conflicts(&self) -> bool {
        self.entries.iter().any(|entry| {
            entry.staged == Some(StatusKind::Conflicted)
                || entry.unstaged == Some(StatusKind::Conflicted)
        })
    }

    #[must_use]
    pub fn staged_count(&self) -> usize {
        self.entries
            .iter()
            .filter(|entry| entry.staged.is_some())
            .count()
    }

    #[must_use]
    pub fn default_sidebar_mode(&self) -> SidebarMode {
        default_sidebar_mode(self.has_conflicts(), !self.is_clean())
    }
}

/// Open `path` and list staged / unstaged / untracked paths. Ignored files
/// are omitted. Does not fetch.
pub fn load_status(path: &Path) -> Result<WorktreeStatus, git2::Error> {
    worktree_status(&open_repository(path)?)
}

fn worktree_status(repo: &git2::Repository) -> Result<WorktreeStatus, git2::Error> {
    let unborn = match repo.head() {
        Ok(_) => false,
        Err(err) if is_unborn_or_missing_head(&err) => true,
        Err(err) => return Err(err),
    };
    let detached = if unborn { false } else { repo.head_detached()? };
    let branch = if unborn || detached {
        None
    } else {
        repo.head()?.shorthand().map(str::to_owned)
    };
    let mut opts = git2::StatusOptions::new();
    opts.include_untracked(true)
        .recurse_untracked_dirs(true)
        .include_ignored(false)
        .include_unmodified(false)
        .exclude_submodules(true);
    let statuses = repo.statuses(Some(&mut opts))?;
    let mut entries = Vec::new();
    for entry in statuses.iter() {
        let Some(path) = entry.path() else {
            continue;
        };
        let (staged, unstaged) = status_kinds(entry.status());
        if staged.is_none() && unstaged.is_none() {
            continue;
        }
        entries.push(StatusEntry {
            path: path.to_string(),
            staged,
            unstaged,
        });
    }
    entries.sort_by(|a, b| a.path.cmp(&b.path));
    Ok(WorktreeStatus {
        entries,
        branch,
        detached,
        unborn,
    })
}

fn status_kinds(status: git2::Status) -> (Option<StatusKind>, Option<StatusKind>) {
    let conflicted = status.contains(git2::Status::CONFLICTED);
    let staged = if conflicted {
        Some(StatusKind::Conflicted)
    } else if status.contains(git2::Status::INDEX_NEW) {
        Some(StatusKind::Added)
    } else if status.contains(git2::Status::INDEX_DELETED) {
        Some(StatusKind::Deleted)
    } else if status.intersects(
        git2::Status::INDEX_MODIFIED | git2::Status::INDEX_TYPECHANGE | git2::Status::INDEX_RENAMED,
    ) {
        Some(StatusKind::Modified)
    } else {
        None
    };
    let unstaged = if conflicted {
        Some(StatusKind::Conflicted)
    } else if status.contains(git2::Status::WT_NEW) {
        Some(StatusKind::Untracked)
    } else if status.contains(git2::Status::WT_DELETED) {
        Some(StatusKind::Deleted)
    } else if status.intersects(
        git2::Status::WT_MODIFIED | git2::Status::WT_TYPECHANGE | git2::Status::WT_RENAMED,
    ) {
        Some(StatusKind::Modified)
    } else {
        None
    };
    (staged, unstaged)
}

/// Before/after text for one unstaged or staged path. Conflicted paths
/// error (the Changes wizard owns those). Worktree and index bytes are
/// data; no filters.
pub fn load_worktree_sides(
    path: &Path,
    file: &Path,
    side: StatusSide,
) -> Result<FileSides, git2::Error> {
    let repo = open_repository(path)?;
    let rel = worktree_rel(&repo, file)?;
    let index = repo.index()?;
    if index.has_conflicts() && index.conflict_get(&rel).is_ok() {
        return Err(git2::Error::from_str("path is conflicted"));
    }
    let (old_bin, old_text, new_bin, new_text) = match side {
        StatusSide::Unstaged => {
            let (old_bin, old_text) = match index.get_path(&rel, 0) {
                Some(entry) => blob_from_index(&repo, Some(&entry))?,
                None => head_text(&repo, &rel)?,
            };
            let workdir = repo
                .workdir()
                .ok_or_else(|| git2::Error::from_str("bare repository"))?;
            let (new_bin, new_text) = worktree_text(workdir, &rel)?;
            (old_bin, old_text, new_bin, new_text)
        }
        StatusSide::Staged => {
            let (old_bin, old_text) = head_text(&repo, &rel)?;
            let (new_bin, new_text) = index_text(&repo, &index, &rel)?;
            (old_bin, old_text, new_bin, new_text)
        }
    };
    Ok(FileSides {
        path: rel.to_string_lossy().into_owned(),
        old_text,
        new_text,
        binary: old_bin || new_bin,
    })
}

/// Stage one worktree path (whole file). Worktree bytes are data; no filters.
pub fn stage_path(repo_path: &Path, file: &Path) -> Result<(), git2::Error> {
    let repo = open_repository(repo_path)?;
    let rel = worktree_rel(&repo, file)?;
    let mut index = repo.index()?;
    stage_rel(&repo, &mut index, &rel)?;
    index.write()?;
    Ok(())
}

/// Stage every unstaged path (whole files). Conflicted paths are skipped.
/// Worktree bytes are data; no filters. One index write.
pub fn stage_unstaged(repo_path: &Path) -> Result<usize, git2::Error> {
    let status = load_status(repo_path)?;
    let repo = open_repository(repo_path)?;
    let mut index = repo.index()?;
    let mut n = 0;
    for entry in &status.entries {
        if entry.staged == Some(StatusKind::Conflicted)
            || entry.unstaged == Some(StatusKind::Conflicted)
        {
            continue;
        }
        if entry.unstaged.is_none() {
            continue;
        }
        let rel = worktree_rel(&repo, Path::new(&entry.path))?;
        stage_rel(&repo, &mut index, &rel)?;
        n += 1;
    }
    if n > 0 {
        index.write()?;
    }
    Ok(n)
}

fn stage_rel(
    repo: &git2::Repository,
    index: &mut git2::Index,
    rel: &Path,
) -> Result<(), git2::Error> {
    let workdir = repo
        .workdir()
        .ok_or_else(|| git2::Error::from_str("bare repository"))?;
    let abs = workdir.join(rel);
    if abs.is_dir() {
        return Err(git2::Error::from_str("path is a directory"));
    }
    if abs.is_file() {
        let bytes = std::fs::read(&abs).map_err(|err| git2::Error::from_str(&err.to_string()))?;
        let meta =
            std::fs::metadata(&abs).map_err(|err| git2::Error::from_str(&err.to_string()))?;
        let entry = buffer_index_entry(rel, blob_mode(&meta))?;
        index.add_frombuffer(&entry, &bytes)?;
    } else {
        index.remove_path(rel)?;
    }
    Ok(())
}

/// Unstage one path (mixed reset to HEAD, or drop a newly staged path).
pub fn unstage_path(repo_path: &Path, file: &Path) -> Result<(), git2::Error> {
    let repo = open_repository(repo_path)?;
    let rel = worktree_rel(&repo, file)?;
    match repo.head() {
        Ok(head) => {
            let object = head.peel(git2::ObjectType::Commit)?;
            repo.reset_default(Some(&object), std::iter::once(rel.as_path()))?;
        }
        Err(err) if is_unborn_or_missing_head(&err) => {
            let mut index = repo.index()?;
            let _ = index.remove_path(&rel);
            index.write()?;
        }
        Err(err) => return Err(err),
    }
    Ok(())
}

/// Unstage every staged path. Conflicted paths are skipped. One index write.
pub fn unstage_staged(repo_path: &Path) -> Result<usize, git2::Error> {
    let status = load_status(repo_path)?;
    let mut rels = Vec::new();
    for entry in &status.entries {
        if entry.staged == Some(StatusKind::Conflicted)
            || entry.unstaged == Some(StatusKind::Conflicted)
        {
            continue;
        }
        if entry.staged.is_none() {
            continue;
        }
        rels.push(PathBuf::from(&entry.path));
    }
    if rels.is_empty() {
        return Ok(0);
    }
    let n = rels.len();
    let repo = open_repository(repo_path)?;
    match repo.head() {
        Ok(head) => {
            let object = head.peel(git2::ObjectType::Commit)?;
            repo.reset_default(Some(&object), rels.iter().map(PathBuf::as_path))?;
        }
        Err(err) if is_unborn_or_missing_head(&err) => {
            let mut index = repo.index()?;
            for rel in &rels {
                let _ = index.remove_path(rel);
            }
            index.write()?;
        }
        Err(err) => return Err(err),
    }
    Ok(n)
}

/// Byte-independent character offset where a subject exceeds
/// [`COMMIT_SUBJECT_LIMIT`]. `None` if the subject fits.
#[must_use]
pub fn subject_overflow_offset(text: &str) -> Option<usize> {
    (text.chars().count() > COMMIT_SUBJECT_LIMIT).then_some(COMMIT_SUBJECT_LIMIT)
}

/// Wrap each line of a commit comment to [`COMMIT_BODY_WIDTH`].
/// Breaks on spaces when possible; over-long words are hard-split.
#[must_use]
pub fn wrap_commit_comment(text: &str) -> String {
    wrap_commit_comment_width(text, COMMIT_BODY_WIDTH)
}

fn wrap_commit_comment_width(text: &str, width: usize) -> String {
    if width == 0 {
        return text.to_string();
    }
    let trailing_nl = text.ends_with('\n');
    let mut lines = Vec::new();
    for line in text.split('\n') {
        lines.extend(wrap_comment_line(line, width));
    }
    let mut out = lines.join("\n");
    if trailing_nl {
        out.push('\n');
    }
    out
}

fn wrap_comment_line(line: &str, width: usize) -> Vec<String> {
    let chars: Vec<char> = line.chars().collect();
    if chars.len() <= width {
        return vec![line.to_string()];
    }
    let mut rows = Vec::new();
    let mut start = 0;
    while start < chars.len() {
        let remain = chars.len() - start;
        if remain <= width {
            rows.push(chars[start..].iter().collect());
            break;
        }
        let window = &chars[start..start + width];
        let split = window
            .iter()
            .rposition(|c| *c == ' ')
            .filter(|rel| *rel > 0)
            .map_or(start + width, |rel| start + rel);
        rows.push(chars[start..split].iter().collect());
        start = split;
        if start < chars.len() && chars[start] == ' ' {
            start += 1;
        }
    }
    rows
}

/// Trim subject and comment, wrap the comment, join with a blank line.
#[must_use]
pub fn format_commit_message(subject: &str, body: &str) -> String {
    let subject = subject.trim();
    let body = wrap_commit_comment(body.trim());
    if body.is_empty() {
        subject.to_string()
    } else {
        format!("{subject}\n\n{body}")
    }
}

/// Commit the current index on the current local branch. No hooks.
///
/// Refuses an empty message, nothing staged, detached HEAD, a conflicted
/// index, and a missing Git identity (`repo.signature()`).
///
/// When `MERGE_HEAD` exists, this is a merge commit (HEAD + merge head) and
/// merge state is cleared afterward.
pub fn commit_index(path: &Path, message: &str) -> Result<String, git2::Error> {
    let message = message.trim();
    if message.is_empty() {
        return Err(git2::Error::from_str("commit message is empty"));
    }
    let repo = open_repository(path)?;
    let unborn = match repo.head() {
        Ok(_) => false,
        Err(err) if is_unborn_or_missing_head(&err) => true,
        Err(err) => return Err(err),
    };
    if !unborn && repo.head_detached()? {
        return Err(git2::Error::from_str("detached HEAD"));
    }
    let mut index = repo.index()?;
    if index.has_conflicts() {
        return Err(git2::Error::from_str("index has conflicts"));
    }
    let tree_id = index.write_tree()?;
    let tree = repo.find_tree(tree_id)?;
    let sig = repo.signature()?;
    if unborn {
        if tree.is_empty() {
            return Err(git2::Error::from_str("nothing to commit"));
        }
        let oid = repo.commit(Some("HEAD"), &sig, &sig, message, &tree, &[])?;
        return Ok(oid.to_string());
    }
    let parent = repo.head()?.peel_to_commit()?;
    if let Some(merge_oid) = merge_head_oid(&repo)? {
        let merge_parent = repo.find_commit(merge_oid)?;
        let oid = repo.commit(
            Some("HEAD"),
            &sig,
            &sig,
            message,
            &tree,
            &[&parent, &merge_parent],
        )?;
        repo.cleanup_state()?;
        return Ok(oid.to_string());
    }
    if parent.tree_id() == tree_id {
        return Err(git2::Error::from_str("nothing to commit"));
    }
    let oid = repo.commit(Some("HEAD"), &sig, &sig, message, &tree, &[&parent])?;
    Ok(oid.to_string())
}

/// One conflicted path. Sides are untrusted data.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ConflictFile {
    pub path: String,
    pub binary: bool,
}

/// Ours / theirs / ancestor / worktree text for one conflicted path.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ConflictSides {
    pub path: String,
    pub ours: Option<String>,
    pub theirs: Option<String>,
    pub ancestor: Option<String>,
    pub result: Option<String>,
    pub binary: bool,
}

/// Conflicted index paths, sorted. Does not fetch.
pub fn load_conflicts(path: &Path) -> Result<Vec<ConflictFile>, git2::Error> {
    let repo = open_repository(path)?;
    let index = repo.index()?;
    if !index.has_conflicts() {
        return Ok(Vec::new());
    }
    let mut files = Vec::new();
    for conflict in index.conflicts()? {
        let conflict = conflict?;
        let Some(rel) = conflict_path(&conflict) else {
            continue;
        };
        let sides = conflict_sides_in(&repo, &rel, &conflict)?;
        files.push(ConflictFile {
            path: rel.to_string_lossy().into_owned(),
            binary: sides.binary,
        });
    }
    files.sort_by(|a, b| a.path.cmp(&b.path));
    Ok(files)
}

/// Load ours / theirs / worktree text for one conflicted path.
pub fn load_conflict_sides(path: &Path, file: &Path) -> Result<ConflictSides, git2::Error> {
    let repo = open_repository(path)?;
    let rel = worktree_rel(&repo, file)?;
    let index = repo.index()?;
    let conflict = index.conflict_get(&rel)?;
    conflict_sides_in(&repo, &rel, &conflict)
}

/// Write a confirmed resolution: worktree bytes as data, then stage and
/// drop the index conflict. No filters, mergetool, or checkout.
pub fn write_resolution(path: &Path, file: &Path, bytes: &[u8]) -> Result<(), git2::Error> {
    let repo = open_repository(path)?;
    let rel = worktree_rel(&repo, file)?;
    let mut index = repo.index()?;
    index.conflict_get(&rel)?;
    let workdir = repo
        .workdir()
        .ok_or_else(|| git2::Error::from_str("bare repository"))?;
    let abs = workdir.join(&rel);
    if let Some(parent) = abs.parent() {
        std::fs::create_dir_all(parent).map_err(|err| git2::Error::from_str(&err.to_string()))?;
    }
    std::fs::write(&abs, bytes).map_err(|err| git2::Error::from_str(&err.to_string()))?;
    let meta = std::fs::metadata(&abs).map_err(|err| git2::Error::from_str(&err.to_string()))?;
    let entry = buffer_index_entry(&rel, blob_mode(&meta))?;
    index.add_frombuffer(&entry, bytes)?;
    index.conflict_remove(&rel)?;
    index.write()?;
    Ok(())
}

/// Whether a merge is in progress (`MERGE_HEAD`).
pub fn merge_in_progress(path: &Path) -> Result<bool, git2::Error> {
    Ok(merge_head_oid(&open_repository(path)?)?.is_some())
}

/// A configured remote. Names and URLs come from local config only.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RemoteInfo {
    pub name: String,
    pub url: String,
}

/// Relative paths under `.git/` to watch for live local refresh. Not fetch.
pub const GIT_WATCH_RELATIVE: &[&str] = &["HEAD", "index", "packed-refs", "MERGE_HEAD", "refs"];

/// Open `path` and list remotes from local config. Does not connect.
pub fn list_remotes(path: &Path) -> Result<Vec<RemoteInfo>, git2::Error> {
    remotes_of(&open_repository(path)?)
}

fn remotes_of(repo: &git2::Repository) -> Result<Vec<RemoteInfo>, git2::Error> {
    let names = repo.remotes()?;
    let mut out = Vec::new();
    for name in names.iter().flatten() {
        if name.is_empty() {
            continue;
        }
        let remote = repo.find_remote(name)?;
        out.push(RemoteInfo {
            name: name.to_string(),
            url: remote.url().unwrap_or("").to_string(),
        });
    }
    Ok(out)
}

/// `origin` if present, else the first remote.
#[must_use]
pub fn default_remote_name(remotes: &[RemoteInfo]) -> Option<&str> {
    remotes
        .iter()
        .find(|remote| remote.name == "origin")
        .or(remotes.first())
        .map(|remote| remote.name.as_str())
}

/// Username + password for one HTTPS domain. Debug/Display redact the password.
#[derive(Clone, PartialEq, Eq)]
pub struct HttpsPlaintextAuth {
    domain: String,
    username: String,
    password: String,
}

impl HttpsPlaintextAuth {
    /// GitHub HTTPS git with an OAuth access token (`x-access-token`).
    #[must_use]
    pub fn github_oauth(token: impl Into<String>) -> Self {
        Self {
            domain: "github.com".into(),
            username: "x-access-token".into(),
            password: token.into(),
        }
    }

    #[must_use]
    pub fn domain(&self) -> &str {
        &self.domain
    }

    #[must_use]
    pub fn username(&self) -> &str {
        &self.username
    }

    #[must_use]
    pub fn password(&self) -> &str {
        &self.password
    }
}

impl fmt::Debug for HttpsPlaintextAuth {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("HttpsPlaintextAuth")
            .field("domain", &self.domain)
            .field("username", &self.username)
            .field("password", &"[redacted]")
            .finish()
    }
}

impl fmt::Display for HttpsPlaintextAuth {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "HttpsPlaintextAuth {{ domain: {}, username: {}, password: [redacted] }}",
            self.domain, self.username
        )
    }
}

fn git_authenticator(https_auth: Option<&HttpsPlaintextAuth>) -> GitAuthenticator {
    let mut auth = GitAuthenticator::new();
    if let Some(creds) = https_auth {
        auth = auth.add_plaintext_credentials(creds.domain(), creds.username(), creds.password());
    }
    auth
}

/// Fetch `remote` using `auth-git2`. Does not merge or checkout.
/// `https_auth` is optional GitHub HTTPS OAuth; SSH remotes ignore it.
pub fn fetch_remote(
    path: &Path,
    remote: &str,
    https_auth: Option<&HttpsPlaintextAuth>,
) -> Result<(), git2::Error> {
    let repo = open_repository(path)?;
    let mut remote = repo.find_remote(remote)?;
    git_authenticator(https_auth).fetch(&repo, &mut remote, &[], None)
}

/// Push the current local branch to its upstream, else `{default}/{branch}`.
/// No force. Refuses detached HEAD and missing remotes.
/// `https_auth` is optional GitHub HTTPS OAuth; SSH remotes ignore it.
pub fn push_current_branch(
    path: &Path,
    https_auth: Option<&HttpsPlaintextAuth>,
) -> Result<(String, String), git2::Error> {
    let repo = open_repository(path)?;
    if repo.head_detached()? {
        return Err(git2::Error::from_str("detached HEAD"));
    }
    let head = repo.head()?;
    if !head.is_branch() {
        return Err(git2::Error::from_str("detached HEAD"));
    }
    let branch = head
        .shorthand()
        .filter(|name| !name.is_empty())
        .ok_or_else(|| git2::Error::from_str("detached HEAD"))?
        .to_string();
    let remotes = remotes_of(&repo)?;
    let (remote_name, dst) = push_target(&repo, &branch, &remotes)?;
    let refspec = format!("refs/heads/{branch}:{dst}");
    let mut remote = repo.find_remote(&remote_name)?;
    git_authenticator(https_auth).push(&repo, &mut remote, &[&refspec])?;
    Ok((remote_name, dst))
}

fn push_target(
    repo: &git2::Repository,
    branch: &str,
    remotes: &[RemoteInfo],
) -> Result<(String, String), git2::Error> {
    let local_ref = format!("refs/heads/{branch}");
    if let (Ok(remote), Ok(upstream)) = (
        repo.branch_upstream_remote(&local_ref),
        repo.branch_upstream_name(&local_ref),
    ) {
        let remote = remote.as_str().unwrap_or("").to_string();
        let upstream = upstream.as_str().unwrap_or("");
        if !remote.is_empty() {
            let prefix = format!("refs/remotes/{remote}/");
            let dst = upstream
                .strip_prefix(&prefix)
                .map(|rest| format!("refs/heads/{rest}"))
                .unwrap_or_else(|| format!("refs/heads/{branch}"));
            return Ok((remote, dst));
        }
    }
    let remote = default_remote_name(remotes)
        .ok_or_else(|| git2::Error::from_str("no remotes configured"))?
        .to_string();
    Ok((remote, format!("refs/heads/{branch}")))
}

/// Short id length in Debug/Display (T4).
const TIP_SHORT_LEN: usize = 7;

/// One commit tip for Push classify (full id + subject). Debug shows the short id.
#[derive(Clone, PartialEq, Eq)]
pub struct CommitTip {
    id: String,
    subject: String,
}

impl CommitTip {
    fn from_commit(commit: &git2::Commit<'_>) -> Self {
        Self {
            id: commit.id().to_string(),
            subject: commit.summary().unwrap_or("").to_string(),
        }
    }

    #[must_use]
    #[allow(dead_code)]
    pub fn id(&self) -> &str {
        &self.id
    }

    #[must_use]
    pub fn short_id(&self) -> &str {
        let end = self.id.len().min(TIP_SHORT_LEN);
        &self.id[..end]
    }

    #[must_use]
    pub fn subject(&self) -> &str {
        &self.subject
    }
}

impl fmt::Debug for CommitTip {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("CommitTip")
            .field("id", &self.short_id())
            .field("subject", &self.subject)
            .finish()
    }
}

impl fmt::Display for CommitTip {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{} {}", self.short_id(), self.subject)
    }
}

/// HEAD versus the upstream tracking tip. Does not fetch, push, or merge.
#[derive(Clone, PartialEq, Eq)]
pub enum PushReadiness {
    Even {
        head: CommitTip,
        upstream: CommitTip,
    },
    Ahead {
        head: CommitTip,
        upstream: CommitTip,
    },
    Behind {
        head: CommitTip,
        upstream: CommitTip,
    },
    Diverged {
        head: CommitTip,
        upstream: CommitTip,
    },
    NoUpstream {
        head: CommitTip,
    },
}

impl PushReadiness {
    #[must_use]
    #[allow(dead_code)]
    pub fn may_push(&self) -> bool {
        matches!(self, Self::Ahead { .. } | Self::NoUpstream { .. })
    }

    #[must_use]
    pub fn head(&self) -> &CommitTip {
        match self {
            Self::Even { head, .. }
            | Self::Ahead { head, .. }
            | Self::Behind { head, .. }
            | Self::Diverged { head, .. }
            | Self::NoUpstream { head } => head,
        }
    }

    #[must_use]
    pub fn upstream(&self) -> Option<&CommitTip> {
        match self {
            Self::Even { upstream, .. }
            | Self::Ahead { upstream, .. }
            | Self::Behind { upstream, .. }
            | Self::Diverged { upstream, .. } => Some(upstream),
            Self::NoUpstream { .. } => None,
        }
    }
}

/// What Push should do after classify (T6–T8). There is no force action.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PushAction {
    SkipEven,
    ConfirmPush,
    PauseForPull,
}

/// Map readiness to the Push UI. Does not fetch, push, or merge.
#[must_use]
pub fn push_action(readiness: &PushReadiness) -> PushAction {
    match readiness {
        PushReadiness::Even { .. } => PushAction::SkipEven,
        PushReadiness::Ahead { .. } | PushReadiness::NoUpstream { .. } => PushAction::ConfirmPush,
        PushReadiness::Behind { .. } | PushReadiness::Diverged { .. } => PushAction::PauseForPull,
    }
}

/// Result of merging the upstream tracking tip into HEAD. Does not push.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PullResult {
    FastForward,
    Merged,
    Conflicts,
}

impl fmt::Debug for PushReadiness {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Even { head, upstream } => f
                .debug_struct("Even")
                .field("head", &head.short_id())
                .field("upstream", &upstream.short_id())
                .finish(),
            Self::Ahead { head, upstream } => f
                .debug_struct("Ahead")
                .field("head", &head.short_id())
                .field("upstream", &upstream.short_id())
                .finish(),
            Self::Behind { head, upstream } => f
                .debug_struct("Behind")
                .field("head", &head.short_id())
                .field("upstream", &upstream.short_id())
                .finish(),
            Self::Diverged { head, upstream } => f
                .debug_struct("Diverged")
                .field("head", &head.short_id())
                .field("upstream", &upstream.short_id())
                .finish(),
            Self::NoUpstream { head } => f
                .debug_struct("NoUpstream")
                .field("head", &head.short_id())
                .finish(),
        }
    }
}

impl fmt::Display for PushReadiness {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Even { head, upstream } => {
                write!(f, "Even {{ head: {head}, upstream: {upstream} }}")
            }
            Self::Ahead { head, upstream } => {
                write!(f, "Ahead {{ head: {head}, upstream: {upstream} }}")
            }
            Self::Behind { head, upstream } => {
                write!(f, "Behind {{ head: {head}, upstream: {upstream} }}")
            }
            Self::Diverged { head, upstream } => {
                write!(f, "Diverged {{ head: {head}, upstream: {upstream} }}")
            }
            Self::NoUpstream { head } => write!(f, "NoUpstream {{ head: {head} }}"),
        }
    }
}

fn commit_tip(repo: &git2::Repository, oid: git2::Oid) -> Result<CommitTip, git2::Error> {
    Ok(CommitTip::from_commit(&repo.find_commit(oid)?))
}

fn upstream_tracking_oid(
    repo: &git2::Repository,
    branch: &str,
) -> Result<Option<git2::Oid>, git2::Error> {
    let local_ref = format!("refs/heads/{branch}");
    if let Ok(name) = repo.branch_upstream_name(&local_ref) {
        if let Some(name) = name.as_str().filter(|name| !name.is_empty()) {
            match repo.refname_to_id(name) {
                Ok(oid) => return Ok(Some(oid)),
                Err(err) if err.code() == git2::ErrorCode::NotFound => {}
                Err(err) => return Err(err),
            }
        }
    }
    let remotes = remotes_of(repo)?;
    let Some(remote) = default_remote_name(&remotes) else {
        return Ok(None);
    };
    let tracking = format!("refs/remotes/{remote}/{branch}");
    match repo.refname_to_id(&tracking) {
        Ok(oid) => Ok(Some(oid)),
        Err(err) if err.code() == git2::ErrorCode::NotFound => Ok(None),
        Err(err) => Err(err),
    }
}

fn classify_oids(
    repo: &git2::Repository,
    head: git2::Oid,
    upstream: git2::Oid,
) -> Result<PushReadiness, git2::Error> {
    let head_tip = commit_tip(repo, head)?;
    let upstream_tip = commit_tip(repo, upstream)?;
    if head == upstream {
        return Ok(PushReadiness::Even {
            head: head_tip,
            upstream: upstream_tip,
        });
    }
    let (ahead, behind) = repo.graph_ahead_behind(head, upstream)?;
    Ok(match (ahead, behind) {
        (_, 0) => PushReadiness::Ahead {
            head: head_tip,
            upstream: upstream_tip,
        },
        (0, _) => PushReadiness::Behind {
            head: head_tip,
            upstream: upstream_tip,
        },
        _ => PushReadiness::Diverged {
            head: head_tip,
            upstream: upstream_tip,
        },
    })
}

/// Compare HEAD to the upstream tracking tip. Does not fetch, push, or merge.
pub fn classify_push_readiness(path: &Path) -> Result<PushReadiness, git2::Error> {
    let repo = open_repository(path)?;
    let head = match repo.head() {
        Ok(head) => head,
        Err(err) if is_unborn_or_missing_head(&err) => {
            return Err(git2::Error::from_str("unborn HEAD"));
        }
        Err(err) => return Err(err),
    };
    if repo.head_detached()? || !head.is_branch() {
        return Err(git2::Error::from_str("detached HEAD"));
    }
    let head_oid = head
        .target()
        .ok_or_else(|| git2::Error::from_str("unborn HEAD"))?;
    let branch = head
        .shorthand()
        .filter(|name| !name.is_empty())
        .ok_or_else(|| git2::Error::from_str("detached HEAD"))?;
    let Some(upstream_oid) = upstream_tracking_oid(&repo, branch)? else {
        return Ok(PushReadiness::NoUpstream {
            head: commit_tip(&repo, head_oid)?,
        });
    };
    classify_oids(&repo, head_oid, upstream_oid)
}

/// Merge the upstream tracking tip into HEAD. No rebase. Does not push (T11).
pub fn pull_upstream(path: &Path) -> Result<PullResult, git2::Error> {
    let repo = open_repository(path)?;
    let head = match repo.head() {
        Ok(head) => head,
        Err(err) if is_unborn_or_missing_head(&err) => {
            return Err(git2::Error::from_str("unborn HEAD"));
        }
        Err(err) => return Err(err),
    };
    if repo.head_detached()? || !head.is_branch() {
        return Err(git2::Error::from_str("detached HEAD"));
    }
    let head_oid = head
        .target()
        .ok_or_else(|| git2::Error::from_str("unborn HEAD"))?;
    let branch = head
        .shorthand()
        .filter(|name| !name.is_empty())
        .ok_or_else(|| git2::Error::from_str("detached HEAD"))?
        .to_string();
    if merge_head_oid(&repo)?.is_some() {
        return Err(git2::Error::from_str("merge in progress"));
    }
    let status = worktree_status(&repo)?;
    if status.has_conflicts() || !status.is_clean() {
        return Err(git2::Error::from_str("dirty worktree"));
    }
    let Some(upstream_oid) = upstream_tracking_oid(&repo, &branch)? else {
        return Err(git2::Error::from_str("no upstream"));
    };
    if head_oid == upstream_oid {
        return Ok(PullResult::FastForward);
    }
    let annotated = repo.find_annotated_commit(upstream_oid)?;
    let (analysis, _) = repo.merge_analysis(&[&annotated])?;
    if analysis.is_up_to_date() {
        return Ok(PullResult::FastForward);
    }
    let local_ref = format!("refs/heads/{branch}");
    if analysis.is_fast_forward() {
        let mut reference = repo.find_reference(&local_ref)?;
        reference.set_target(upstream_oid, "pull: fast-forward")?;
        repo.set_head(&local_ref)?;
        let mut checkout = git2::build::CheckoutBuilder::new();
        checkout.disable_filters(true);
        repo.checkout_head(Some(&mut checkout))?;
        return Ok(PullResult::FastForward);
    }
    if !analysis.is_normal() {
        return Err(git2::Error::from_str("cannot merge"));
    }
    let mut checkout = git2::build::CheckoutBuilder::new();
    checkout
        .allow_conflicts(true)
        .conflict_style_merge(true)
        .disable_filters(true);
    repo.merge(&[&annotated], None, Some(&mut checkout))?;
    let mut index = repo.index()?;
    if index.has_conflicts() {
        return Ok(PullResult::Conflicts);
    }
    index.write()?;
    let tree_id = index.write_tree()?;
    let tree = repo.find_tree(tree_id)?;
    let sig = repo.signature()?;
    let parent = repo.find_commit(head_oid)?;
    let merge_parent = repo.find_commit(upstream_oid)?;
    let label = repo
        .branch_upstream_name(&local_ref)
        .ok()
        .and_then(|name| name.as_str().map(str::to_owned))
        .unwrap_or_else(|| "upstream".to_string());
    let message = format!("Merge {label}");
    repo.commit(
        Some("HEAD"),
        &sig,
        &sig,
        &message,
        &tree,
        &[&parent, &merge_parent],
    )?;
    repo.cleanup_state()?;
    Ok(PullResult::Merged)
}

fn merge_head_oid(repo: &git2::Repository) -> Result<Option<git2::Oid>, git2::Error> {
    match repo.find_reference("MERGE_HEAD") {
        Ok(reference) => Ok(reference.target()),
        Err(err) if is_unborn_or_missing_head(&err) => Ok(None),
        Err(err) if err.code() == git2::ErrorCode::NotFound => Ok(None),
        Err(err) => Err(err),
    }
}

fn conflict_path(conflict: &git2::IndexConflict) -> Option<PathBuf> {
    conflict
        .our
        .as_ref()
        .or(conflict.their.as_ref())
        .or(conflict.ancestor.as_ref())
        .and_then(|entry| std::str::from_utf8(&entry.path).ok())
        .map(PathBuf::from)
}

fn conflict_sides_in(
    repo: &git2::Repository,
    rel: &Path,
    conflict: &git2::IndexConflict,
) -> Result<ConflictSides, git2::Error> {
    let (ours_bin, ours) = blob_from_index(repo, conflict.our.as_ref())?;
    let (theirs_bin, theirs) = blob_from_index(repo, conflict.their.as_ref())?;
    let (ancestor_bin, ancestor) = blob_from_index(repo, conflict.ancestor.as_ref())?;
    let workdir = repo
        .workdir()
        .ok_or_else(|| git2::Error::from_str("bare repository"))?;
    let (result_bin, result) = worktree_text(workdir, rel)?;
    Ok(ConflictSides {
        path: rel.to_string_lossy().into_owned(),
        ours,
        theirs,
        ancestor,
        result,
        binary: ours_bin || theirs_bin || ancestor_bin || result_bin,
    })
}

fn index_text(
    repo: &git2::Repository,
    index: &git2::Index,
    rel: &Path,
) -> Result<(bool, Option<String>), git2::Error> {
    blob_from_index(repo, index.get_path(rel, 0).as_ref())
}

fn head_text(repo: &git2::Repository, rel: &Path) -> Result<(bool, Option<String>), git2::Error> {
    let tree = match repo.head() {
        Ok(head) => Some(head.peel_to_tree()?),
        Err(err) if is_unborn_or_missing_head(&err) => None,
        Err(err) => return Err(err),
    };
    blob_text_at(repo, tree.as_ref(), &rel.to_string_lossy())
}

fn blob_from_index(
    repo: &git2::Repository,
    entry: Option<&git2::IndexEntry>,
) -> Result<(bool, Option<String>), git2::Error> {
    let Some(entry) = entry else {
        return Ok((false, None));
    };
    if entry.id.is_zero() {
        return Ok((false, None));
    }
    let blob = repo.find_blob(entry.id)?;
    if blob.is_binary() {
        Ok((true, None))
    } else {
        Ok((
            false,
            Some(String::from_utf8_lossy(blob.content()).into_owned()),
        ))
    }
}

fn worktree_text(workdir: &Path, rel: &Path) -> Result<(bool, Option<String>), git2::Error> {
    let abs = workdir.join(rel);
    if !abs.is_file() {
        return Ok((false, None));
    }
    let bytes = std::fs::read(&abs).map_err(|err| git2::Error::from_str(&err.to_string()))?;
    if bytes.contains(&0) {
        Ok((true, None))
    } else {
        Ok((false, Some(String::from_utf8_lossy(&bytes).into_owned())))
    }
}

fn worktree_rel(repo: &git2::Repository, file: &Path) -> Result<PathBuf, git2::Error> {
    let workdir = repo
        .workdir()
        .ok_or_else(|| git2::Error::from_str("bare repository"))?;
    let abs = if file.is_absolute() {
        file.to_path_buf()
    } else {
        workdir.join(file)
    };
    let rel = abs
        .strip_prefix(workdir)
        .map_err(|_| git2::Error::from_str("path outside worktree"))?;
    if rel.as_os_str().is_empty()
        || rel
            .components()
            .any(|component| matches!(component, Component::ParentDir | Component::Prefix(_)))
    {
        return Err(git2::Error::from_str("invalid path"));
    }
    Ok(rel.to_path_buf())
}

fn blob_mode(meta: &std::fs::Metadata) -> u32 {
    if meta.permissions().mode() & 0o111 != 0 {
        0o100755
    } else {
        0o100644
    }
}

fn buffer_index_entry(rel: &Path, mode: u32) -> Result<git2::IndexEntry, git2::Error> {
    let path = rel
        .to_str()
        .ok_or_else(|| git2::Error::from_str("path is not UTF-8"))?
        .replace('\\', "/")
        .into_bytes();
    if path.contains(&0) {
        return Err(git2::Error::from_str("path contains NUL"));
    }
    Ok(git2::IndexEntry {
        ctime: git2::IndexTime::new(0, 0),
        mtime: git2::IndexTime::new(0, 0),
        dev: 0,
        ino: 0,
        mode,
        uid: 0,
        gid: 0,
        file_size: 0,
        id: git2::Oid::zero(),
        flags: 0,
        flags_extended: 0,
        path,
    })
}

/// Move local `branch` to `id`. Other branch refs are not changed. No hooks.
///
/// If `branch` is HEAD, this is a confirmed-style hard reset (index and
/// worktree follow). If it is not HEAD, only `refs/heads/<branch>` moves.
pub fn restore_branch_to_commit(path: &Path, branch: &str, id: &str) -> Result<(), git2::Error> {
    let repo = open_repository(path)?;
    let oid = parse_object_id(id)?;
    let git_branch = repo.find_branch(branch, git2::BranchType::Local)?;
    if git_branch.is_head() {
        let object = repo.find_object(oid, Some(git2::ObjectType::Commit))?;
        let mut checkout = git2::build::CheckoutBuilder::new();
        checkout.force().disable_filters(true);
        repo.reset(&object, git2::ResetType::Hard, Some(&mut checkout))?;
    } else {
        let refname = format!("refs/heads/{branch}");
        let mut reference = repo.find_reference(&refname)?;
        reference.set_target(oid, "git-manager restore")?;
    }
    Ok(())
}

fn first_parent_diff<'repo>(
    repo: &'repo git2::Repository,
    commit: &git2::Commit<'repo>,
) -> Result<git2::Diff<'repo>, git2::Error> {
    let new_tree = commit.tree()?;
    let parent_tree = if commit.parent_count() == 0 {
        None
    } else {
        Some(commit.parent(0)?.tree()?)
    };
    let mut opts = git2::DiffOptions::new();
    opts.context_lines(3).id_abbrev(COMMIT_ID_HEX_LEN as u16);
    repo.diff_tree_to_tree(parent_tree.as_ref(), Some(&new_tree), Some(&mut opts))
}

fn file_change_kind(status: git2::Delta) -> Option<FileChangeKind> {
    match status {
        git2::Delta::Added => Some(FileChangeKind::Added),
        git2::Delta::Deleted => Some(FileChangeKind::Deleted),
        git2::Delta::Modified | git2::Delta::Typechange => Some(FileChangeKind::Modified),
        git2::Delta::Renamed => Some(FileChangeKind::Renamed),
        git2::Delta::Copied => Some(FileChangeKind::Copied),
        _ => None,
    }
}

fn path_from_diff_file(file: git2::DiffFile<'_>) -> Option<String> {
    file.path()
        .map(|path| path.to_string_lossy().into_owned())
        .filter(|path| !path.is_empty())
}

fn blob_text_at(
    repo: &git2::Repository,
    tree: Option<&git2::Tree<'_>>,
    path: &str,
) -> Result<(bool, Option<String>), git2::Error> {
    let Some(tree) = tree else {
        return Ok((false, None));
    };
    match tree.get_path(Path::new(path)) {
        Ok(entry) => {
            let object = entry.to_object(repo)?;
            let blob = object.peel_to_blob()?;
            if blob.is_binary() {
                Ok((true, None))
            } else {
                Ok((
                    false,
                    Some(String::from_utf8_lossy(blob.content()).into_owned()),
                ))
            }
        }
        Err(err) if err.code() == git2::ErrorCode::NotFound => Ok((false, None)),
        Err(err) => Err(err),
    }
}

fn parse_object_id(id: &str) -> Result<git2::Oid, git2::Error> {
    if id.len() != COMMIT_ID_HEX_LEN {
        return Err(git2::Error::from_str(
            "commit id must be a 40-character hex object id",
        ));
    }
    git2::Oid::from_str(id)
}

fn format_unified_patch(diff: &git2::Diff<'_>) -> Result<String, git2::Error> {
    let mut out = Vec::new();
    diff.print(git2::DiffFormat::Patch, |_delta, _hunk, line| {
        if matches!(line.origin(), '+' | '-' | ' ') {
            out.push(line.origin() as u8);
        }
        out.extend_from_slice(line.content());
        true
    })?;
    Ok(String::from_utf8_lossy(&out).into_owned())
}

fn commit_info(commit: &git2::Commit<'_>) -> CommitInfo {
    let id = commit.id().to_string();
    let short_id = id.chars().take(7).collect();
    let message = commit.message().map_or_else(
        || String::from_utf8_lossy(commit.message_bytes()).into_owned(),
        str::to_owned,
    );
    let author = commit.author();
    let author_name = author
        .name()
        .filter(|name| !name.is_empty())
        .or_else(|| author.email())
        .unwrap_or("Unknown")
        .to_string();
    CommitInfo {
        id,
        short_id,
        subject: subject_from_message(&message),
        author_name,
        time_seconds: commit.time().seconds(),
        lane: None,
    }
}

fn primary_rank(name: &str) -> u8 {
    if name.eq_ignore_ascii_case("main") {
        0
    } else if name.eq_ignore_ascii_case("master") {
        1
    } else {
        2
    }
}

fn branch_created_seconds(repo: &git2::Repository, name: &str) -> i64 {
    if let Ok(reflog) = repo.reflog(&format!("refs/heads/{name}")) {
        if let Some(entry) = reflog.len().checked_sub(1).and_then(|i| reflog.get(i)) {
            return entry.committer().when().seconds();
        }
    }
    repo.find_branch(name, git2::BranchType::Local)
        .ok()
        .and_then(|branch| branch.get().target())
        .and_then(|oid| repo.find_commit(oid).ok())
        .map(|commit| commit.time().seconds())
        .unwrap_or(i64::MAX)
}

fn natural_cmp(a: &str, b: &str) -> Ordering {
    let mut a_rest = a;
    let mut b_rest = b;
    loop {
        match (next_name_chunk(&mut a_rest), next_name_chunk(&mut b_rest)) {
            (None, None) => return Ordering::Equal,
            (None, Some(_)) => return Ordering::Less,
            (Some(_), None) => return Ordering::Greater,
            (Some(NameChunk::Num(left)), Some(NameChunk::Num(right))) => {
                if left != right {
                    return left.cmp(&right);
                }
            }
            (Some(NameChunk::Text(left)), Some(NameChunk::Text(right))) => {
                let order = left.cmp(right);
                if order != Ordering::Equal {
                    return order;
                }
            }
            (Some(NameChunk::Num(_)), Some(NameChunk::Text(_))) => return Ordering::Less,
            (Some(NameChunk::Text(_)), Some(NameChunk::Num(_))) => return Ordering::Greater,
        }
    }
}

enum NameChunk<'a> {
    Num(u64),
    Text(&'a str),
}

fn next_name_chunk<'a>(rest: &mut &'a str) -> Option<NameChunk<'a>> {
    if rest.is_empty() {
        return None;
    }
    let first = rest.chars().next()?;
    if first.is_ascii_digit() {
        let end = rest
            .find(|c: char| !c.is_ascii_digit())
            .unwrap_or(rest.len());
        let num = rest[..end].parse().unwrap_or(0);
        *rest = &rest[end..];
        Some(NameChunk::Num(num))
    } else {
        let end = rest
            .find(|c: char| c.is_ascii_digit())
            .unwrap_or(rest.len());
        let text = &rest[..end];
        *rest = &rest[end..];
        Some(NameChunk::Text(text))
    }
}

fn is_unborn_or_missing_head(err: &git2::Error) -> bool {
    matches!(
        err.code(),
        git2::ErrorCode::UnbornBranch | git2::ErrorCode::NotFound
    ) || (err.code() == git2::ErrorCode::GenericError && err.class() == git2::ErrorClass::Reference)
}

fn subject_from_message(message: &str) -> String {
    let subject = message.lines().next().unwrap_or("").trim();
    if subject.is_empty() {
        "(no subject)".to_string()
    } else {
        subject.to_string()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::Path;

    fn marked(text: &str, marks: &[TextMark]) -> Vec<(AlignKind, String)> {
        marks
            .iter()
            .map(|mark| {
                let piece: String = text
                    .chars()
                    .skip(mark.start)
                    .take(mark.end.saturating_sub(mark.start))
                    .collect();
                (mark.kind, piece)
            })
            .collect()
    }

    /// Oldest-first creation order. Walk / `git log` must reverse this.
    const FIXTURE_OLDEST_FIRST: [FixtureSpec; 3] = [
        FixtureSpec {
            subject: "first: initial commit",
            author_name: "Alice Example",
            author_email: "alice@example.test",
            time: 1_700_000_000,
            content: "one\n",
        },
        FixtureSpec {
            subject: "second: add file",
            author_name: "Bob Example",
            author_email: "bob@example.test",
            time: 1_700_000_060,
            content: "two\n",
        },
        FixtureSpec {
            subject: "third: add notes",
            author_name: "Carol Example",
            author_email: "carol@example.test",
            time: 1_700_000_120,
            content: "three\n",
        },
    ];

    const FIXTURE_SUBJECTS_NEWEST_FIRST: [&str; 3] = [
        "third: add notes",
        "second: add file",
        "first: initial commit",
    ];

    const FIXTURE_AUTHORS_NEWEST_FIRST: [&str; 3] =
        ["Carol Example", "Bob Example", "Alice Example"];

    /// Newest fixture commit (`two` → `three` on `note.txt`). Blob ids are SHA-1
    /// of `blob <len>\0<content>`; `id_abbrev(40)` so this does not follow
    /// `core.abbrev`.
    const FIXTURE_NEWEST_PATCH: &str = "\
diff --git a/note.txt b/note.txt
index f719efd430d52bcfc8566a43b2eb655688d38871..2bdf67abb163a4ffb2d7f3f0880c9fe5068ce782 100644
--- a/note.txt
+++ b/note.txt
@@ -1 +1 @@
-two
+three
";

    /// Root fixture commit (empty tree → `note.txt` with `one\n`).
    const FIXTURE_ROOT_PATCH: &str = "\
diff --git a/note.txt b/note.txt
new file mode 100644
index 0000000000000000000000000000000000000000..5626abf0f72e58d7a153368ba57db4c673c0e171
--- /dev/null
+++ b/note.txt
@@ -0,0 +1 @@
+one
";

    const NUL_BIN_BYTES: &[u8] = b"bin\x00ary\n";

    /// Root commit adding `nul.bin` (`bin\0ary\n`). git2 emits the binary
    /// marker; contents are data, never executed.
    const FIXTURE_NUL_BIN_PATCH: &str = "\
diff --git a/nul.bin b/nul.bin
new file mode 100644
index 0000000000000000000000000000000000000000..7989678ab4a6aa63e80faf3ec63f094f48d780f7
Binary files /dev/null and b/nul.bin differ
";

    struct FixtureSpec {
        subject: &'static str,
        author_name: &'static str,
        author_email: &'static str,
        time: i64,
        content: &'static str,
    }

    fn init_repo(dir: &Path) -> git2::Repository {
        let mut opts = git2::RepositoryInitOptions::new();
        opts.external_template(false);
        opts.initial_head("main");
        let repo = git2::Repository::init_opts(dir, &opts).expect("init fixture repo");
        let hooks = dir.join(".git").join("hooks-disabled");
        std::fs::create_dir_all(&hooks).expect("fixture hooks dir");
        let mut config = repo.config().expect("fixture config");
        let _ = config.set_bool("core.autocrlf", false);
        if let Some(hooks_path) = hooks.to_str() {
            let _ = config.set_str("core.hooksPath", hooks_path);
        }
        repo
    }

    fn write_commit(
        repo: &git2::Repository,
        spec: &FixtureSpec,
        parent: Option<git2::Oid>,
    ) -> git2::Oid {
        write_commit_ref(repo, spec, parent, Some("HEAD"))
    }

    fn write_commit_ref(
        repo: &git2::Repository,
        spec: &FixtureSpec,
        parent: Option<git2::Oid>,
        update_ref: Option<&str>,
    ) -> git2::Oid {
        let workdir = repo.workdir().expect("non-bare fixture");
        std::fs::write(workdir.join("note.txt"), spec.content).expect("write fixture file");
        let mut index = repo.index().expect("fixture index");
        index
            .add_path(Path::new("note.txt"))
            .expect("stage fixture file");
        index.write().expect("write fixture index");
        let tree_id = index.write_tree().expect("write fixture tree");
        let tree = repo.find_tree(tree_id).expect("find fixture tree");
        let sig = git2::Signature::new(
            spec.author_name,
            spec.author_email,
            &git2::Time::new(spec.time, 0),
        )
        .expect("fixture signature");
        let parent_commit = parent.map(|oid| repo.find_commit(oid).expect("parent commit"));
        let parents: Vec<&git2::Commit<'_>> = parent_commit.iter().collect();
        repo.commit(update_ref, &sig, &sig, spec.subject, &tree, &parents)
            .expect("create fixture commit")
    }

    fn build_fixture(dir: &Path) -> git2::Repository {
        let repo = init_repo(dir);
        let mut parent = None;
        for spec in &FIXTURE_OLDEST_FIRST {
            parent = Some(write_commit(&repo, spec, parent));
        }
        repo
    }

    fn git_log_subjects(dir: &Path) -> Option<Vec<String>> {
        let path = dir.to_str()?;
        let output = std::process::Command::new("git")
            .args(["-C", path, "-c", "safe.directory=*", "log", "--format=%s"])
            .output()
            .ok()?;
        if !output.status.success() {
            return None;
        }
        Some(
            String::from_utf8(output.stdout)
                .ok()?
                .lines()
                .map(str::to_string)
                .collect(),
        )
    }

    #[test]
    fn walk_matches_git_log_equivalent_order_and_subjects() {
        let tmp = tempfile::tempdir().expect("temp dir");
        let repo = build_fixture(tmp.path());
        let commits = list_commits(&repo).expect("walk fixture");
        drop(repo);

        let subjects: Vec<&str> = commits.iter().map(|c| c.subject.as_str()).collect();
        assert_eq!(subjects, FIXTURE_SUBJECTS_NEWEST_FIRST);

        let authors: Vec<&str> = commits.iter().map(|c| c.author_name.as_str()).collect();
        assert_eq!(authors, FIXTURE_AUTHORS_NEWEST_FIRST);

        let git_subjects = git_log_subjects(tmp.path()).expect("git log on fixture");
        assert_eq!(
            subjects,
            git_subjects.iter().map(String::as_str).collect::<Vec<_>>()
        );
    }

    #[test]
    fn load_commits_matches_fixture_contract() {
        let tmp = tempfile::tempdir().expect("temp dir");
        let repo = build_fixture(tmp.path());
        drop(repo);
        let commits = load_commits(tmp.path()).expect("open fixture");
        assert_eq!(commits.len(), 3);
        assert_eq!(commits[0].subject, "third: add notes");
        assert_eq!(commits[0].author_name, "Carol Example");
        assert_eq!(commits[0].time_seconds, 1_700_000_120);
        assert_eq!(commits[0].short_id.len(), 7);
        assert_eq!(commits[0].id.len(), COMMIT_ID_HEX_LEN);
        assert_eq!(&commits[0].id[..7], commits[0].short_id);
    }

    #[test]
    fn unborn_repo_lists_no_commits() {
        let tmp = tempfile::tempdir().expect("temp dir");
        let repo = init_repo(tmp.path());
        let commits = list_commits(&repo).expect("unborn walk");
        assert!(commits.is_empty());
    }

    #[test]
    fn local_branches_list_head_and_side_branch_without_checkout() {
        let tmp = tempfile::tempdir().expect("temp dir");
        let repo = build_fixture(tmp.path());
        let commits = list_commits(&repo).expect("walk fixture");
        let oldest = repo
            .find_commit(git2::Oid::from_str(&commits[2].id).expect("oldest oid"))
            .expect("oldest commit");
        repo.branch("topic", &oldest, false)
            .expect("create side branch");

        let branches = list_local_branches(&repo).expect("list branches");
        let names: Vec<&str> = branches.iter().map(|branch| branch.name.as_str()).collect();
        assert_eq!(names, ["main", "topic"]);
        assert!(branches[0].is_head);
        assert!(!branches[1].is_head);
        assert_eq!(repo.head().expect("head").shorthand(), Some("main"));
        assert_eq!(default_history_branch(&branches), Some("main"));

        let topic = list_commits_for_branch(&repo, "topic").expect("topic walk");
        assert_eq!(topic.len(), 1);
        assert_eq!(topic[0].subject, "first: initial commit");
        assert_eq!(list_commits(&repo).expect("head walk").len(), 3);

        repo.set_head("refs/heads/topic")
            .expect("point HEAD at topic");
        let switched = list_local_branches(&repo).expect("list after HEAD move");
        assert_eq!(
            switched
                .iter()
                .map(|branch| branch.name.as_str())
                .collect::<Vec<_>>(),
            ["main", "topic"]
        );
        assert!(!switched[0].is_head);
        assert!(switched[1].is_head);
        assert_eq!(default_history_branch(&switched), Some("main"));
    }

    #[test]
    fn primary_branch_stays_first_with_later_branches() {
        let tmp = tempfile::tempdir().expect("temp dir");
        let repo = build_fixture(tmp.path());
        let head = repo.head().expect("head").peel_to_commit().expect("commit");
        repo.branch("num-10", &head, false).expect("num-10");
        repo.branch("num-2", &head, false).expect("num-2");
        let names: Vec<String> = list_local_branches(&repo)
            .expect("list branches")
            .into_iter()
            .map(|branch| branch.name)
            .collect();
        assert_eq!(names[0], "main");
        assert_eq!(names.len(), 3);
        assert!(names.contains(&"num-10".to_string()));
        assert!(names.contains(&"num-2".to_string()));
    }

    #[test]
    fn view_all_lanes_side_branch_commits_only() {
        let tmp = tempfile::tempdir().expect("temp dir");
        let repo = build_fixture(tmp.path());
        let head = repo.head().expect("head").peel_to_commit().expect("commit");
        repo.branch("topic", &head, false).expect("topic");
        let side = FixtureSpec {
            subject: "topic: side work",
            author_name: "Dana Example",
            author_email: "dana@example.test",
            time: 1_700_000_180,
            content: "side\n",
        };
        write_commit_ref(&repo, &side, Some(head.id()), Some("refs/heads/topic"));
        assert_eq!(repo.head().expect("head").shorthand(), Some("main"));

        let all = list_all_branch_commits(&repo).expect("view all");
        assert_eq!(all.len(), 4);
        assert_eq!(all[0].subject, "topic: side work");
        assert_eq!(all[0].lane.as_ref().map(|lane| lane.index), Some(0));
        assert_eq!(
            all[0].lane.as_ref().map(|lane| lane.branch.as_str()),
            Some("topic")
        );
        assert!(all[1].lane.is_none());
        assert!(all[2].lane.is_none());
        assert!(all[3].lane.is_none());
        assert_eq!(all[1].subject, "third: add notes");
    }

    #[test]
    fn unborn_repo_lists_no_local_branches() {
        let tmp = tempfile::tempdir().expect("temp dir");
        let repo = init_repo(tmp.path());
        let branches = list_local_branches(&repo).expect("unborn branches");
        assert!(branches.is_empty());
    }

    #[test]
    fn open_non_repo_errors() {
        let tmp = tempfile::tempdir().expect("temp dir");
        assert!(load_commits(tmp.path()).is_err());
    }

    fn same_canon(left: &Path, right: &Path) -> bool {
        left.canonicalize().ok() == right.canonicalize().ok()
    }

    fn add_linked_worktree(repo: &git2::Repository, dest: &Path, name: &str) {
        let head = repo.head().expect("head").peel_to_commit().expect("commit");
        let branch = repo.branch(name, &head, false).expect("worktree branch");
        let mut opts = git2::WorktreeAddOptions::new();
        opts.reference(Some(branch.get()));
        repo.worktree(name, dest, Some(&opts))
            .expect("add linked worktree");
    }

    #[test]
    fn resolve_worktree_dot_git_dir_and_gitdir_file() {
        let tmp = tempfile::tempdir().expect("temp dir");
        let main = tmp.path().join("main");
        std::fs::create_dir(&main).expect("main");
        let repo = build_fixture(&main);
        let via_worktree = resolve_git_worktree(&main).expect("worktree");
        let via_git_dir = resolve_git_worktree(&main.join(".git")).expect(".git directory");
        assert!(same_canon(&via_worktree, &main));
        assert!(same_canon(&via_git_dir, &main));

        let linked = tmp.path().join("linked");
        add_linked_worktree(&repo, &linked, "linked");
        drop(repo);
        let via_link = resolve_git_worktree(&linked).expect("linked worktree");
        let via_git_file = resolve_git_worktree(&linked.join(".git")).expect("gitdir file");
        assert!(linked.join(".git").is_file());
        assert!(same_canon(&via_link, &linked));
        assert!(same_canon(&via_git_file, &linked));
        assert_eq!(via_worktree, via_git_dir);
        assert_eq!(via_link, via_git_file);
    }

    #[test]
    fn resolve_inner_gitdir_file_opens_linked_worktree() {
        let tmp = tempfile::tempdir().expect("temp dir");
        let main = tmp.path().join("main");
        std::fs::create_dir(&main).expect("main");
        let repo = build_fixture(&main);
        let linked = tmp.path().join("linked");
        add_linked_worktree(&repo, &linked, "linked");
        drop(repo);
        let inner = main.join(".git").join("worktrees").join("linked");
        let via_inner = resolve_git_worktree(&inner).expect("worktree git dir");
        let via_gitdir_file = resolve_git_worktree(&inner.join("gitdir")).expect("gitdir file");
        assert!(same_canon(&via_inner, &linked));
        assert!(same_canon(&via_gitdir_file, &linked));
    }

    #[test]
    fn resolve_rejects_non_repo_and_nul_gitdir() {
        let tmp = tempfile::tempdir().expect("temp dir");
        assert!(resolve_git_worktree(tmp.path()).is_err());
        let notes = tmp.path().join("notes.txt");
        std::fs::write(&notes, "hello\n").expect("notes");
        assert!(resolve_git_worktree(&notes).is_err());

        let fake = tmp.path().join("fake");
        std::fs::create_dir(&fake).expect("fake");
        std::fs::write(fake.join(".git"), b"gitdir: \0/tmp\n").expect("nul gitdir");
        assert!(resolve_git_worktree(&fake).is_err());
        assert!(resolve_git_worktree(&fake.join(".git")).is_err());
    }

    #[test]
    fn resolve_rejects_inner_gitdir_parent_dir() {
        let tmp = tempfile::tempdir().expect("temp dir");
        let main = tmp.path().join("main");
        std::fs::create_dir(&main).expect("main");
        drop(build_fixture(&main));
        let inner = main.join(".git").join("worktrees").join("evil");
        std::fs::create_dir_all(&inner).expect("inner");
        std::fs::write(inner.join("HEAD"), "ref: refs/heads/main\n").expect("HEAD");
        std::fs::write(inner.join("commondir"), "../..\n").expect("commondir");
        std::fs::write(inner.join("gitdir"), "../escape/.git\n").expect("gitdir ..");
        assert!(resolve_git_worktree(&inner.join("gitdir")).is_err());
    }

    #[test]
    fn resolve_bare_repo_is_the_git_dir() {
        let tmp = tempfile::tempdir().expect("temp dir");
        let mut opts = git2::RepositoryInitOptions::new();
        opts.bare(true);
        opts.external_template(false);
        git2::Repository::init_opts(tmp.path(), &opts).expect("bare");
        let resolved = resolve_git_worktree(tmp.path()).expect("bare");
        assert!(same_canon(&resolved, tmp.path()));
    }

    #[test]
    fn open_requires_repo_root_not_subdir() {
        let tmp = tempfile::tempdir().expect("temp dir");
        let repo = build_fixture(tmp.path());
        drop(repo);
        let sub = tmp.path().join("subdir");
        std::fs::create_dir(&sub).expect("subdir");
        assert!(load_commits(&sub).is_err());
    }

    fn write_nul_bin_commit(repo: &git2::Repository) -> git2::Oid {
        let workdir = repo.workdir().expect("non-bare fixture");
        std::fs::write(workdir.join("nul.bin"), NUL_BIN_BYTES).expect("write nul.bin");
        let mut index = repo.index().expect("fixture index");
        index.add_path(Path::new("nul.bin")).expect("stage nul.bin");
        index.write().expect("write fixture index");
        let tree_id = index.write_tree().expect("write fixture tree");
        let tree = repo.find_tree(tree_id).expect("find fixture tree");
        let sig = git2::Signature::new(
            "Dana Example",
            "dana@example.test",
            &git2::Time::new(1_700_000_180, 0),
        )
        .expect("fixture signature");
        repo.commit(Some("HEAD"), &sig, &sig, "binary: nul.bin", &tree, &[])
            .expect("create nul.bin commit")
    }

    #[test]
    fn newest_commit_preview_matches_fixture_patch() {
        let tmp = tempfile::tempdir().expect("temp dir");
        let repo = build_fixture(tmp.path());
        let commits = list_commits(&repo).expect("walk fixture");
        let newest = commit_preview(&repo, parse_object_id(&commits[0].id).expect("full id"))
            .expect("preview newest");
        drop(repo);

        assert_eq!(newest.id, commits[0].id);
        assert_eq!(newest.message.trim(), "third: add notes");
        assert!(newest.message.contains("third: add notes"));
        assert_eq!(newest.diff, FIXTURE_NEWEST_PATCH);

        let loaded = load_commit_preview(tmp.path(), &commits[0].id).expect("load preview");
        assert_eq!(loaded, newest);
    }

    #[test]
    fn root_commit_preview_adds_note_txt() {
        let tmp = tempfile::tempdir().expect("temp dir");
        let repo = build_fixture(tmp.path());
        let commits = list_commits(&repo).expect("walk fixture");
        assert_eq!(commits[2].subject, "first: initial commit");
        let root = commit_preview(&repo, parse_object_id(&commits[2].id).expect("full id"))
            .expect("preview root");
        assert!(root.message.contains("first: initial commit"));
        assert_eq!(root.diff, FIXTURE_ROOT_PATCH);
        assert!(root.diff.contains("+one\n"));
    }

    #[test]
    fn nul_file_preview_is_data_not_executed() {
        let tmp = tempfile::tempdir().expect("temp dir");
        let repo = init_repo(tmp.path());
        let oid = write_nul_bin_commit(&repo);
        let preview = commit_preview(&repo, oid).expect("preview nul.bin");
        assert!(preview.diff.contains("nul.bin"));
        assert_eq!(preview.diff, FIXTURE_NUL_BIN_PATCH);
        assert!(preview.diff.contains("Binary files"));
    }

    #[test]
    fn unborn_repo_preview_errors() {
        let tmp = tempfile::tempdir().expect("temp dir");
        let repo = init_repo(tmp.path());
        let commits = list_commits(&repo).expect("unborn walk");
        assert!(commits.is_empty());
        drop(repo);
        let missing = "0123456789abcdef0123456789abcdef01234567";
        assert!(load_commit_preview(tmp.path(), missing).is_err());
    }

    #[test]
    fn missing_commit_preview_errors() {
        let tmp = tempfile::tempdir().expect("temp dir");
        let repo = build_fixture(tmp.path());
        drop(repo);
        let missing = "0123456789abcdef0123456789abcdef01234567";
        assert!(load_commit_preview(tmp.path(), missing).is_err());
    }

    #[test]
    fn preview_requires_repo_root_not_subdir() {
        let tmp = tempfile::tempdir().expect("temp dir");
        let repo = build_fixture(tmp.path());
        let commits = list_commits(&repo).expect("walk fixture");
        drop(repo);
        let sub = tmp.path().join("subdir");
        std::fs::create_dir(&sub).expect("subdir");
        assert!(load_commit_preview(&sub, &commits[0].id).is_err());
    }

    #[test]
    fn short_commit_id_preview_errors() {
        let tmp = tempfile::tempdir().expect("temp dir");
        let repo = build_fixture(tmp.path());
        let commits = list_commits(&repo).expect("walk fixture");
        drop(repo);
        assert!(load_commit_preview(tmp.path(), &commits[0].short_id).is_err());
    }

    #[test]
    fn newest_commit_files_and_sides_match_note_txt() {
        let tmp = tempfile::tempdir().expect("temp dir");
        let repo = build_fixture(tmp.path());
        let commits = list_commits(&repo).expect("walk fixture");
        let files =
            commit_files(&repo, parse_object_id(&commits[0].id).expect("id")).expect("files");
        assert_eq!(files.len(), 1);
        assert_eq!(files[0].path, "note.txt");
        assert_eq!(files[0].kind, FileChangeKind::Modified);
        let sides = file_sides(
            &repo,
            parse_object_id(&commits[0].id).expect("id"),
            "note.txt",
        )
        .expect("sides");
        drop(repo);
        assert_eq!(sides.old_text.as_deref(), Some("two\n"));
        assert_eq!(sides.new_text.as_deref(), Some("three\n"));
        assert!(!sides.binary);
        let aligned = align_sides(sides.old_text.as_deref(), sides.new_text.as_deref());
        assert_eq!(aligned.left, "two\n");
        assert_eq!(aligned.right, "three\n");
        assert_eq!(
            marked(&aligned.left, &aligned.left_marks),
            vec![(AlignKind::Removed, "two".into())]
        );
        assert_eq!(
            marked(&aligned.right, &aligned.right_marks),
            vec![(AlignKind::Added, "three".into())]
        );
        let loaded = load_file_sides(tmp.path(), &commits[0].id, "note.txt").expect("load sides");
        assert_eq!(loaded, sides);
    }

    #[test]
    fn root_commit_file_is_added_note_txt() {
        let tmp = tempfile::tempdir().expect("temp dir");
        let repo = build_fixture(tmp.path());
        let commits = list_commits(&repo).expect("walk fixture");
        let files =
            commit_files(&repo, parse_object_id(&commits[2].id).expect("id")).expect("files");
        assert_eq!(files[0].path, "note.txt");
        assert_eq!(files[0].kind, FileChangeKind::Added);
        let sides = file_sides(
            &repo,
            parse_object_id(&commits[2].id).expect("id"),
            "note.txt",
        )
        .expect("sides");
        assert!(sides.old_text.is_none());
        assert_eq!(sides.new_text.as_deref(), Some("one\n"));
        assert!(!sides.binary);
        let aligned = align_sides(sides.old_text.as_deref(), sides.new_text.as_deref());
        assert!(aligned.left_marks.is_empty());
        assert_eq!(
            marked(&aligned.right, &aligned.right_marks),
            vec![(AlignKind::Added, "one".into())]
        );
    }

    #[test]
    fn align_sides_pads_unique_lines() {
        let aligned = align_sides(Some("keep\ngone\n"), Some("keep\nnew\n"));
        assert_eq!(aligned.left, "keep\ngone\n");
        assert_eq!(aligned.right, "keep\nnew\n");
        assert_eq!(
            marked(&aligned.left, &aligned.left_marks),
            vec![(AlignKind::Removed, "gone".into())]
        );
        assert_eq!(
            marked(&aligned.right, &aligned.right_marks),
            vec![(AlignKind::Added, "new".into())]
        );
        let extra = align_sides(Some("a\nb\n"), Some("a\n"));
        assert_eq!(
            marked(&extra.left, &extra.left_marks),
            vec![(AlignKind::Removed, "b".into())]
        );
        assert!(extra.right_marks.is_empty());
        assert_eq!(extra.right, "a\n\n");
    }

    #[test]
    fn align_sides_pairs_replacement_hunks() {
        let aligned = align_sides(
            Some("keep\nr1\nr2\nr3\nr4\nafter\n"),
            Some("keep\na1\na2\na3\na4\nafter\n"),
        );
        assert_eq!(aligned.left, "keep\nr1\nr2\nr3\nr4\nafter\n");
        assert_eq!(aligned.right, "keep\na1\na2\na3\na4\nafter\n");
        assert_eq!(
            marked(&aligned.left, &aligned.left_marks),
            vec![
                (AlignKind::Removed, "r1".into()),
                (AlignKind::Removed, "r2".into()),
                (AlignKind::Removed, "r3".into()),
                (AlignKind::Removed, "r4".into()),
            ]
        );
        assert_eq!(
            marked(&aligned.right, &aligned.right_marks),
            vec![
                (AlignKind::Added, "a1".into()),
                (AlignKind::Added, "a2".into()),
                (AlignKind::Added, "a3".into()),
                (AlignKind::Added, "a4".into()),
            ]
        );
        let uneven = align_sides(Some("keep\nr1\nr2\nr3\n"), Some("keep\na1\n"));
        assert_eq!(uneven.left, "keep\nr1\nr2\nr3\n");
        assert_eq!(uneven.right, "keep\na1\n\n\n");
        assert_eq!(
            marked(&uneven.left, &uneven.left_marks),
            vec![
                (AlignKind::Removed, "r1".into()),
                (AlignKind::Removed, "r2".into()),
                (AlignKind::Removed, "r3".into()),
            ]
        );
        assert_eq!(
            marked(&uneven.right, &uneven.right_marks),
            vec![(AlignKind::Added, "a1".into())]
        );
    }

    #[test]
    fn changed_line_flags_marks_only_change_rows() {
        let aligned = align_sides(Some("keep\ngone\nafter\n"), Some("keep\nnew\nafter\n"));
        assert_eq!(changed_line_flags(&aligned), vec![false, true, false]);
    }

    #[test]
    fn changed_hunks_groups_consecutive_change_rows() {
        assert!(changed_hunks(&[]).is_empty());
        assert_eq!(changed_hunks(&[true, true, true]), vec![(0, 2)]);
        assert_eq!(
            changed_hunks(&[false, true, true, false, false, true, false]),
            vec![(1, 2), (5, 5)]
        );
    }

    #[test]
    fn keep_changed_lines_drops_context_rows() {
        let aligned = align_sides(Some("keep\ngone\nafter\n"), Some("keep\nnew\nafter\n"));
        let filtered = keep_changed_lines(aligned);
        assert_eq!(filtered.left, "gone\n");
        assert_eq!(filtered.right, "new\n");
        assert_eq!(
            marked(&filtered.left, &filtered.left_marks),
            vec![(AlignKind::Removed, "gone".into())]
        );
        assert_eq!(
            marked(&filtered.right, &filtered.right_marks),
            vec![(AlignKind::Added, "new".into())]
        );
        let same = align_sides(Some("a\nb\n"), Some("a\nb\n"));
        let kept = keep_changed_lines(same);
        assert_eq!(kept.left, "a\nb\n");
        assert_eq!(kept.right, "a\nb\n");
        let hunk = keep_changed_lines(align_sides(
            Some("keep\nr1\nr2\nafter\n"),
            Some("keep\na1\na2\nafter\n"),
        ));
        assert_eq!(hunk.left, "r1\nr2\n");
        assert_eq!(hunk.right, "a1\na2\n");
    }

    #[test]
    fn two_non_adjacent_hunks_get_one_separator() {
        let aligned = align_sides(Some("a\nB\nc\nd\nE\nf\n"), Some("a\nX\nc\nd\nY\nf\n"));
        let flags = changed_line_flags(&aligned);
        assert_eq!(flags, vec![false, true, false, false, true, false]);
        assert_eq!(changed_hunks(&flags), vec![(1, 1), (4, 4)]);
        assert_eq!(hunk_separator_lines(&flags), vec![1]);
    }

    #[test]
    fn hide_in_place_numbers_differ_from_drop() {
        let aligned = align_sides(Some("a\nB\nc\nd\nE\nf\n"), Some("a\nX\nc\nd\nY\nf\n"));
        let flags = changed_line_flags(&aligned);
        let hide: Vec<usize> = flags
            .iter()
            .enumerate()
            .filter(|(_, changed)| **changed)
            .map(|(i, _)| i + 1)
            .collect();
        let filtered = keep_changed_lines(aligned);
        let drop: Vec<usize> = (1..=split_display_lines(&filtered.left).len()).collect();
        assert_eq!(hide, vec![2, 5]);
        assert_eq!(drop, vec![1, 2]);
        assert_ne!(hide, drop);
    }

    #[test]
    fn hide_keeps_align_sides_line_count_drop_shortens() {
        let aligned = align_sides(Some("a\nB\nc\nd\nE\nf\n"), Some("a\nX\nc\nd\nY\nf\n"));
        let aligned_n = split_display_lines(&aligned.left).len();
        assert_eq!(aligned_n, split_display_lines(&aligned.right).len());
        let filtered = keep_changed_lines(aligned);
        let drop_n = split_display_lines(&filtered.left).len();
        assert_eq!(drop_n, split_display_lines(&filtered.right).len());
        assert_eq!(aligned_n, 6);
        assert_eq!(drop_n, 2);
        assert!(drop_n < aligned_n);
    }

    #[test]
    fn no_separator_for_single_or_empty_hunks() {
        assert_eq!(changed_hunks(&[true, true, true]), vec![(0, 2)]);
        assert!(hunk_separator_lines(&[true, true, true]).is_empty());

        assert_eq!(changed_hunks(&[false, true, true, false]), vec![(1, 2)]);
        assert!(hunk_separator_lines(&[false, true, true, false]).is_empty());

        assert_eq!(changed_hunks(&[true, true, true, true]), vec![(0, 3)]);
        assert!(hunk_separator_lines(&[true, true, true, true]).is_empty());

        assert!(changed_hunks(&[]).is_empty());
        assert!(hunk_separator_lines(&[]).is_empty());
    }

    #[test]
    fn pad_rows_stay_inside_the_hunk() {
        let uneven = align_sides(Some("keep\nr1\nr2\nr3\n"), Some("keep\na1\n"));
        let flags = changed_line_flags(&uneven);
        assert_eq!(flags, vec![false, true, true, true]);
        assert_eq!(changed_hunks(&flags), vec![(1, 3)]);
        assert!(hunk_separator_lines(&flags).is_empty());
    }

    #[test]
    fn align_sides_inline_only_changed_tokens() {
        let aligned = align_sides(Some("hello world\n"), Some("hello earth\n"));
        assert_eq!(aligned.left, "hello world\n");
        assert_eq!(aligned.right, "hello earth\n");
        assert_eq!(
            marked(&aligned.left, &aligned.left_marks),
            vec![(AlignKind::Removed, "world".into())]
        );
        assert_eq!(
            marked(&aligned.right, &aligned.right_marks),
            vec![(AlignKind::Added, "earth".into())]
        );
        let same = align_sides(Some("unchanged\nsecond\n"), Some("unchanged\nsecond\n"));
        assert!(same.left_marks.is_empty());
        assert!(same.right_marks.is_empty());
    }

    #[test]
    fn nul_bin_file_sides_marked_binary() {
        let tmp = tempfile::tempdir().expect("temp dir");
        let repo = init_repo(tmp.path());
        let oid = write_nul_bin_commit(&repo);
        let files = commit_files(&repo, oid).expect("files");
        assert!(files.iter().any(|file| file.path == "nul.bin"));
        let sides = file_sides(&repo, oid, "nul.bin").expect("sides");
        assert!(sides.binary);
        assert!(sides.old_text.is_none());
        assert!(sides.new_text.is_none());
    }

    #[test]
    fn restore_to_oldest_drops_later_commits() {
        let tmp = tempfile::tempdir().expect("temp dir");
        let repo = build_fixture(tmp.path());
        let commits = list_commits(&repo).expect("walk fixture");
        assert_eq!(commits.len(), 3);
        let oldest = commits[2].id.clone();
        drop(repo);
        restore_branch_to_commit(tmp.path(), "main", &oldest).expect("restore");
        let after = load_commits(tmp.path()).expect("reload");
        assert_eq!(after.len(), 1);
        assert_eq!(after[0].id, oldest);
        assert_eq!(after[0].subject, "first: initial commit");
    }

    #[test]
    fn restore_side_branch_does_not_move_main_or_head() {
        let tmp = tempfile::tempdir().expect("temp dir");
        let repo = build_fixture(tmp.path());
        let main_tip = repo.head().expect("head").peel_to_commit().expect("commit");
        let main_tip_id = main_tip.id();
        repo.branch("topic", &main_tip, false).expect("topic");
        drop(main_tip);
        let side = FixtureSpec {
            subject: "topic: side work",
            author_name: "Dana Example",
            author_email: "dana@example.test",
            time: 1_700_000_180,
            content: "side\n",
        };
        write_commit_ref(&repo, &side, Some(main_tip_id), Some("refs/heads/topic"));
        let main_before = list_commits_for_branch(&repo, "main").expect("main before");
        assert_eq!(main_before.len(), 3);
        drop(repo);

        restore_branch_to_commit(tmp.path(), "topic", &main_before[0].id).expect("restore topic");

        let repo = git2::Repository::open(tmp.path()).expect("reopen");
        assert_eq!(repo.head().expect("head").shorthand(), Some("main"));
        let main_after = list_commits_for_branch(&repo, "main").expect("main after");
        assert_eq!(main_after.len(), 3);
        assert_eq!(main_after[0].id, main_before[0].id);
        let topic = list_commits_for_branch(&repo, "topic").expect("topic after");
        assert_eq!(topic[0].id, main_before[0].id);
        assert_eq!(topic[0].subject, "third: add notes");
    }

    fn set_identity(repo: &git2::Repository) {
        let mut config = repo.config().expect("config");
        config.set_str("user.name", "M1 Tester").expect("user.name");
        config
            .set_str("user.email", "m1@example.test")
            .expect("user.email");
    }

    fn blob_at_head(repo: &git2::Repository, path: &str) -> Vec<u8> {
        let tree = repo
            .head()
            .expect("head")
            .peel_to_commit()
            .expect("commit")
            .tree()
            .expect("tree");
        let entry = tree.get_path(Path::new(path)).expect("path in tree");
        repo.find_blob(entry.id()).expect("blob").content().to_vec()
    }

    fn conflict_index_entry(path: &[u8], id: git2::Oid, stage: u16) -> git2::IndexEntry {
        git2::IndexEntry {
            ctime: git2::IndexTime::new(0, 0),
            mtime: git2::IndexTime::new(0, 0),
            dev: 0,
            ino: 0,
            mode: 0o100644,
            uid: 0,
            gid: 0,
            file_size: 0,
            id,
            flags: stage << 12,
            flags_extended: 0,
            path: path.to_vec(),
        }
    }

    #[test]
    fn load_status_clean_fixture() {
        let tmp = tempfile::tempdir().expect("temp dir");
        drop(build_fixture(tmp.path()));
        let status = load_status(tmp.path()).expect("status");
        assert!(status.is_clean());
        assert_eq!(status.staged_count(), 0);
        assert!(!status.has_conflicts());
        assert!(!status.detached);
        assert!(!status.unborn);
        assert_eq!(status.branch.as_deref(), Some("main"));
    }

    #[test]
    fn modified_stage_commit_tip_matches() {
        let tmp = tempfile::tempdir().expect("temp dir");
        let repo = build_fixture(tmp.path());
        set_identity(&repo);
        drop(repo);
        std::fs::write(tmp.path().join("note.txt"), "changed\n").expect("modify");
        let status = load_status(tmp.path()).expect("status");
        assert_eq!(status.entries.len(), 1);
        assert_eq!(status.entries[0].path, "note.txt");
        assert_eq!(status.entries[0].unstaged, Some(StatusKind::Modified));
        assert_eq!(status.entries[0].staged, None);

        stage_path(tmp.path(), Path::new("note.txt")).expect("stage");
        let status = load_status(tmp.path()).expect("staged status");
        assert_eq!(status.staged_count(), 1);
        assert!(!status.has_conflicts());
        assert_eq!(status.entries[0].staged, Some(StatusKind::Modified));
        assert_eq!(status.entries[0].unstaged, None);

        let oid = commit_index(tmp.path(), "fourth: change notes").expect("commit");
        let after = load_commits(tmp.path()).expect("walk");
        assert_eq!(after[0].id, oid);
        assert_eq!(after[0].subject, "fourth: change notes");
        let repo = open_repository(tmp.path()).expect("reopen");
        assert_eq!(blob_at_head(&repo, "note.txt"), b"changed\n");
        assert!(load_status(tmp.path()).expect("clean").is_clean());
    }

    #[test]
    fn stage_unstaged_stages_all_non_conflicted() {
        let tmp = tempfile::tempdir().expect("temp dir");
        drop(build_fixture(tmp.path()));
        std::fs::write(tmp.path().join("note.txt"), "changed\n").expect("modify");
        std::fs::write(tmp.path().join("extra.txt"), "new\n").expect("untracked");
        let n = stage_unstaged(tmp.path()).expect("stage all");
        assert_eq!(n, 2);
        let status = load_status(tmp.path()).expect("status");
        assert_eq!(status.staged_count(), 2);
        assert!(status
            .entries
            .iter()
            .all(|entry| entry.unstaged.is_none() && entry.staged.is_some()));
        assert_eq!(stage_unstaged(tmp.path()).expect("idempotent"), 0);
    }

    #[test]
    fn unstage_staged_unstages_all() {
        let tmp = tempfile::tempdir().expect("temp dir");
        drop(build_fixture(tmp.path()));
        std::fs::write(tmp.path().join("note.txt"), "changed\n").expect("modify");
        std::fs::write(tmp.path().join("extra.txt"), "new\n").expect("untracked");
        assert_eq!(stage_unstaged(tmp.path()).expect("stage all"), 2);
        assert_eq!(unstage_staged(tmp.path()).expect("unstage all"), 2);
        let status = load_status(tmp.path()).expect("status");
        assert_eq!(status.staged_count(), 0);
        assert!(status.entries.iter().all(|entry| entry.staged.is_none()));
        assert_eq!(unstage_staged(tmp.path()).expect("idempotent"), 0);
    }

    #[test]
    fn unstage_returns_modified_worktree() {
        let tmp = tempfile::tempdir().expect("temp dir");
        let repo = build_fixture(tmp.path());
        set_identity(&repo);
        drop(repo);
        std::fs::write(tmp.path().join("note.txt"), "changed\n").expect("modify");
        stage_path(tmp.path(), Path::new("note.txt")).expect("stage");
        unstage_path(tmp.path(), Path::new("note.txt")).expect("unstage");
        let status = load_status(tmp.path()).expect("status");
        assert_eq!(status.entries[0].unstaged, Some(StatusKind::Modified));
        assert_eq!(status.entries[0].staged, None);
    }

    #[test]
    fn untracked_stage_commit() {
        let tmp = tempfile::tempdir().expect("temp dir");
        let repo = build_fixture(tmp.path());
        set_identity(&repo);
        drop(repo);
        std::fs::write(tmp.path().join("extra.txt"), "new\n").expect("untracked");
        let status = load_status(tmp.path()).expect("status");
        assert_eq!(status.entries[0].path, "extra.txt");
        assert_eq!(status.entries[0].unstaged, Some(StatusKind::Untracked));
        stage_path(tmp.path(), Path::new("extra.txt")).expect("stage");
        commit_index(tmp.path(), "add extra").expect("commit");
        let repo = open_repository(tmp.path()).expect("reopen");
        assert_eq!(blob_at_head(&repo, "extra.txt"), b"new\n");
    }

    #[test]
    fn deleted_stage_commit() {
        let tmp = tempfile::tempdir().expect("temp dir");
        let repo = build_fixture(tmp.path());
        set_identity(&repo);
        drop(repo);
        std::fs::remove_file(tmp.path().join("note.txt")).expect("delete");
        let status = load_status(tmp.path()).expect("status");
        assert_eq!(status.entries[0].unstaged, Some(StatusKind::Deleted));
        stage_path(tmp.path(), Path::new("note.txt")).expect("stage delete");
        commit_index(tmp.path(), "drop note").expect("commit");
        let repo = open_repository(tmp.path()).expect("reopen");
        let tree = repo
            .head()
            .expect("head")
            .peel_to_commit()
            .expect("commit")
            .tree()
            .expect("tree");
        assert!(tree.get_path(Path::new("note.txt")).is_err());
    }

    #[test]
    fn unborn_first_commit() {
        let tmp = tempfile::tempdir().expect("temp dir");
        let repo = init_repo(tmp.path());
        set_identity(&repo);
        drop(repo);
        std::fs::write(tmp.path().join("note.txt"), "one\n").expect("write");
        let status = load_status(tmp.path()).expect("status");
        assert!(status.unborn);
        assert_eq!(status.entries[0].unstaged, Some(StatusKind::Untracked));
        stage_path(tmp.path(), Path::new("note.txt")).expect("stage");
        commit_index(tmp.path(), "first: initial commit").expect("commit");
        let commits = load_commits(tmp.path()).expect("walk");
        assert_eq!(commits.len(), 1);
        assert_eq!(commits[0].subject, "first: initial commit");
    }

    #[test]
    fn subject_overflow_offset_counts_spaces() {
        let ok: String = "a".repeat(COMMIT_SUBJECT_LIMIT);
        assert_eq!(subject_overflow_offset(&ok), None);
        assert_eq!(subject_overflow_offset(""), None);
        let over = format!("{ok}x");
        assert_eq!(subject_overflow_offset(&over), Some(COMMIT_SUBJECT_LIMIT));
        let spaced = format!("{} ", "b".repeat(COMMIT_SUBJECT_LIMIT - 1));
        assert_eq!(subject_overflow_offset(&spaced), None);
        let spaced_over = format!("{spaced}c");
        assert_eq!(
            subject_overflow_offset(&spaced_over),
            Some(COMMIT_SUBJECT_LIMIT)
        );
    }

    #[test]
    fn wrap_commit_comment_uses_72_and_keeps_paragraphs() {
        let short = "one line";
        assert_eq!(wrap_commit_comment(short), short);
        let long = "x".repeat(COMMIT_BODY_WIDTH + 10);
        let wrapped = wrap_commit_comment(&long);
        let rows: Vec<&str> = wrapped.lines().collect();
        assert_eq!(rows.len(), 2);
        assert_eq!(rows[0].chars().count(), COMMIT_BODY_WIDTH);
        assert_eq!(rows[1].chars().count(), 10);
        let para = "hello world\n\nsecond";
        assert_eq!(wrap_commit_comment(para), para);
        let words = std::iter::repeat_n("word", 20)
            .collect::<Vec<_>>()
            .join(" ");
        assert!(words.chars().count() > COMMIT_BODY_WIDTH);
        let out = wrap_commit_comment(&words);
        let rows: Vec<&str> = out.lines().collect();
        assert!(rows.len() >= 2);
        for line in &rows {
            assert!(line.chars().count() <= COMMIT_BODY_WIDTH);
        }
    }

    #[test]
    fn format_commit_message_joins_wrapped_body() {
        assert_eq!(format_commit_message("  sub  ", "  "), "sub");
        let body = "x".repeat(COMMIT_BODY_WIDTH + 5);
        let msg = format_commit_message("sub", &body);
        assert!(msg.starts_with("sub\n\n"));
        let body_part = msg.strip_prefix("sub\n\n").expect("prefix");
        assert!(body_part.lines().next().unwrap().chars().count() <= COMMIT_BODY_WIDTH);
    }

    #[test]
    fn empty_message_and_nothing_staged_refuse() {
        let tmp = tempfile::tempdir().expect("temp dir");
        let repo = build_fixture(tmp.path());
        set_identity(&repo);
        drop(repo);
        let err = commit_index(tmp.path(), "   \n").expect_err("empty");
        assert!(err.message().contains("empty"));
        let err = commit_index(tmp.path(), "no changes").expect_err("clean");
        assert!(err.message().contains("nothing to commit"));
    }

    #[test]
    fn detached_head_refuses_commit() {
        let tmp = tempfile::tempdir().expect("temp dir");
        let repo = build_fixture(tmp.path());
        set_identity(&repo);
        let tip = repo.head().expect("head").peel_to_commit().expect("commit");
        repo.set_head_detached(tip.id()).expect("detach");
        drop(tip);
        drop(repo);
        std::fs::write(tmp.path().join("note.txt"), "changed\n").expect("modify");
        stage_path(tmp.path(), Path::new("note.txt")).expect("stage");
        let err = commit_index(tmp.path(), "nope").expect_err("detached");
        assert!(err.message().contains("detached"));
    }

    #[test]
    fn missing_signature_refuses_commit() {
        let tmp = tempfile::tempdir().expect("temp dir");
        drop(build_fixture(tmp.path()));
        std::fs::write(tmp.path().join("note.txt"), "changed\n").expect("modify");
        stage_path(tmp.path(), Path::new("note.txt")).expect("stage");
        let repo = open_repository(tmp.path()).expect("open");
        if repo.signature().is_ok() {
            return;
        }
        drop(repo);
        assert!(commit_index(tmp.path(), "nope").is_err());
    }

    #[test]
    fn conflicted_index_refuses_commit() {
        let tmp = tempfile::tempdir().expect("temp dir");
        let repo = build_fixture(tmp.path());
        set_identity(&repo);
        let ours = repo.blob(b"ours\n").expect("ours blob");
        let theirs = repo.blob(b"theirs\n").expect("theirs blob");
        let base = repo.blob(b"base\n").expect("base blob");
        let mut index = repo.index().expect("index");
        index
            .add(&conflict_index_entry(b"note.txt", base, 1))
            .expect("stage 1");
        index
            .add(&conflict_index_entry(b"note.txt", ours, 2))
            .expect("stage 2");
        index
            .add(&conflict_index_entry(b"note.txt", theirs, 3))
            .expect("stage 3");
        index.write().expect("write index");
        assert!(index.has_conflicts());
        drop(index);
        drop(repo);
        let err = commit_index(tmp.path(), "merge").expect_err("conflicts");
        assert!(err.message().contains("conflict"));
    }

    #[test]
    fn default_sidebar_mode_clean_is_history() {
        assert_eq!(default_sidebar_mode(false, false), SidebarMode::History);
        assert_ne!(default_sidebar_mode(false, false), SidebarMode::GitHub);
        let tmp = tempfile::tempdir().expect("temp dir");
        drop(build_fixture(tmp.path()));
        let status = load_status(tmp.path()).expect("status");
        assert_eq!(status.default_sidebar_mode(), SidebarMode::History);
    }

    #[test]
    fn default_sidebar_mode_dirty_or_conflicts_is_changes() {
        assert_eq!(default_sidebar_mode(false, true), SidebarMode::Changes);
        assert_eq!(default_sidebar_mode(true, false), SidebarMode::Changes);
        assert_eq!(default_sidebar_mode(true, true), SidebarMode::Changes);
        assert_ne!(default_sidebar_mode(false, true), SidebarMode::GitHub);
        assert_ne!(default_sidebar_mode(true, false), SidebarMode::GitHub);
        assert_ne!(default_sidebar_mode(true, true), SidebarMode::GitHub);
    }

    fn status_with(
        branch: Option<&str>,
        dirty: bool,
        detached: bool,
        unborn: bool,
    ) -> WorktreeStatus {
        WorktreeStatus {
            entries: if dirty {
                vec![StatusEntry {
                    path: "note.txt".into(),
                    staged: None,
                    unstaged: Some(StatusKind::Modified),
                }]
            } else {
                Vec::new()
            },
            branch: branch.map(str::to_owned),
            detached,
            unborn,
        }
    }

    #[test]
    fn changes_auto_branch_selects_dirty_head() {
        let status = status_with(Some("topic"), true, false, false);
        assert_eq!(changes_auto_branch(&status), Some("topic"));
        assert_eq!(
            changes_auto_branch(&status_with(Some("topic"), false, false, false)),
            None
        );
        assert_eq!(
            changes_auto_branch(&status_with(None, true, true, false)),
            None
        );
        assert_eq!(
            changes_auto_branch(&status_with(None, true, false, true)),
            None
        );
    }

    #[test]
    fn open_branch_name_prefers_dirty_head_over_primary() {
        let branches = [
            BranchInfo {
                name: "main".into(),
                is_head: false,
            },
            BranchInfo {
                name: "topic".into(),
                is_head: true,
            },
        ];
        let dirty = status_with(Some("topic"), true, false, false);
        assert_eq!(open_branch_name(Some(&dirty), &branches), Some("topic"));
        let clean = status_with(Some("topic"), false, false, false);
        assert_eq!(open_branch_name(Some(&clean), &branches), Some("main"));
        assert_eq!(open_branch_name(None, &branches), Some("main"));
    }

    #[test]
    fn worktree_sides_unstaged_modified() {
        let tmp = tempfile::tempdir().expect("temp dir");
        drop(build_fixture(tmp.path()));
        std::fs::write(tmp.path().join("note.txt"), "changed\n").expect("modify");
        let sides = load_worktree_sides(tmp.path(), Path::new("note.txt"), StatusSide::Unstaged)
            .expect("sides");
        assert_eq!(sides.path, "note.txt");
        assert_eq!(sides.old_text.as_deref(), Some("three\n"));
        assert_eq!(sides.new_text.as_deref(), Some("changed\n"));
        assert!(!sides.binary);
        let aligned = align_sides(sides.old_text.as_deref(), sides.new_text.as_deref());
        assert!(aligned
            .left_marks
            .iter()
            .any(|mark| mark.kind == AlignKind::Removed));
        assert!(aligned
            .right_marks
            .iter()
            .any(|mark| mark.kind == AlignKind::Added));
        let status = load_status(tmp.path()).expect("status");
        assert_eq!(status.default_sidebar_mode(), SidebarMode::Changes);
    }

    #[test]
    fn worktree_sides_untracked() {
        let tmp = tempfile::tempdir().expect("temp dir");
        drop(build_fixture(tmp.path()));
        std::fs::write(tmp.path().join("extra.txt"), "new\n").expect("untracked");
        let sides = load_worktree_sides(tmp.path(), Path::new("extra.txt"), StatusSide::Unstaged)
            .expect("sides");
        assert_eq!(sides.old_text, None);
        assert_eq!(sides.new_text.as_deref(), Some("new\n"));
        assert!(!sides.binary);
    }

    #[test]
    fn worktree_sides_deleted() {
        let tmp = tempfile::tempdir().expect("temp dir");
        drop(build_fixture(tmp.path()));
        std::fs::remove_file(tmp.path().join("note.txt")).expect("delete");
        let sides = load_worktree_sides(tmp.path(), Path::new("note.txt"), StatusSide::Unstaged)
            .expect("sides");
        assert_eq!(sides.old_text.as_deref(), Some("three\n"));
        assert_eq!(sides.new_text, None);
        assert!(!sides.binary);
    }

    #[test]
    fn worktree_sides_staged_only() {
        let tmp = tempfile::tempdir().expect("temp dir");
        drop(build_fixture(tmp.path()));
        std::fs::write(tmp.path().join("note.txt"), "staged\n").expect("modify");
        stage_path(tmp.path(), Path::new("note.txt")).expect("stage");
        let sides = load_worktree_sides(tmp.path(), Path::new("note.txt"), StatusSide::Staged)
            .expect("staged");
        assert_eq!(sides.old_text.as_deref(), Some("three\n"));
        assert_eq!(sides.new_text.as_deref(), Some("staged\n"));
        assert!(!sides.binary);
        let unstaged = load_worktree_sides(tmp.path(), Path::new("note.txt"), StatusSide::Unstaged)
            .expect("unstaged");
        assert_eq!(unstaged.old_text.as_deref(), Some("staged\n"));
        assert_eq!(unstaged.new_text.as_deref(), Some("staged\n"));
    }

    #[test]
    fn worktree_sides_conflicted_errors() {
        let tmp = tempfile::tempdir().expect("temp dir");
        let repo = build_fixture(tmp.path());
        set_identity(&repo);
        let ours = repo.blob(b"ours\n").expect("ours blob");
        let theirs = repo.blob(b"theirs\n").expect("theirs blob");
        let base = repo.blob(b"base\n").expect("base blob");
        let mut index = repo.index().expect("index");
        index
            .add(&conflict_index_entry(b"note.txt", base, 1))
            .expect("stage 1");
        index
            .add(&conflict_index_entry(b"note.txt", ours, 2))
            .expect("stage 2");
        index
            .add(&conflict_index_entry(b"note.txt", theirs, 3))
            .expect("stage 3");
        index.write().expect("write index");
        drop(index);
        drop(repo);
        let err = load_worktree_sides(tmp.path(), Path::new("note.txt"), StatusSide::Unstaged)
            .expect_err("conflicted");
        assert!(err.message().contains("conflicted"));
        let err = load_worktree_sides(tmp.path(), Path::new("note.txt"), StatusSide::Staged)
            .expect_err("conflicted staged");
        assert!(err.message().contains("conflicted"));
    }

    #[test]
    fn worktree_sides_nul_is_binary() {
        let tmp = tempfile::tempdir().expect("temp dir");
        drop(build_fixture(tmp.path()));
        std::fs::write(tmp.path().join("note.txt"), NUL_BIN_BYTES).expect("nul");
        let sides = load_worktree_sides(tmp.path(), Path::new("note.txt"), StatusSide::Unstaged)
            .expect("sides");
        assert!(sides.binary);
        assert_eq!(sides.new_text, None);
    }

    fn commit_paths(
        repo: &git2::Repository,
        files: &[(&str, &str)],
        subject: &str,
        parent: Option<git2::Oid>,
        update_ref: Option<&str>,
        time: i64,
    ) -> git2::Oid {
        let workdir = repo.workdir().expect("workdir");
        let mut index = repo.index().expect("index");
        for (path, content) in files {
            let abs = workdir.join(path);
            if let Some(dir) = abs.parent() {
                std::fs::create_dir_all(dir).expect("parent dir");
            }
            std::fs::write(&abs, content).expect("write");
            index.add_path(Path::new(path)).expect("stage");
        }
        index.write().expect("write index");
        let tree_id = index.write_tree().expect("tree");
        let tree = repo.find_tree(tree_id).expect("find tree");
        let sig = git2::Signature::new("M1 Tester", "m1@example.test", &git2::Time::new(time, 0))
            .expect("sig");
        let parent_commit = parent.map(|oid| repo.find_commit(oid).expect("parent"));
        let parents: Vec<&git2::Commit<'_>> = parent_commit.iter().collect();
        repo.commit(update_ref, &sig, &sig, subject, &tree, &parents)
            .expect("commit")
    }

    fn two_file_merge_conflict(dir: &Path) -> git2::Repository {
        let repo = init_repo(dir);
        set_identity(&repo);
        let base = commit_paths(
            &repo,
            &[("alpha.txt", "base-a\n"), ("beta.txt", "base-b\n")],
            "base",
            None,
            Some("HEAD"),
            1_700_000_300,
        );
        let base_commit = repo.find_commit(base).expect("base commit");
        repo.branch("topic", &base_commit, false).expect("topic");
        drop(base_commit);
        let theirs = commit_paths(
            &repo,
            &[("alpha.txt", "theirs-a\n"), ("beta.txt", "theirs-b\n")],
            "theirs",
            Some(base),
            Some("refs/heads/topic"),
            1_700_000_360,
        );
        commit_paths(
            &repo,
            &[("alpha.txt", "ours-a\n"), ("beta.txt", "ours-b\n")],
            "ours",
            Some(base),
            Some("HEAD"),
            1_700_000_420,
        );
        let annotated = repo.find_annotated_commit(theirs).expect("annotated");
        let mut checkout = git2::build::CheckoutBuilder::new();
        checkout
            .allow_conflicts(true)
            .conflict_style_merge(true)
            .disable_filters(true);
        repo.merge(&[&annotated], None, Some(&mut checkout))
            .expect("merge");
        drop(annotated);
        assert!(repo.index().expect("index").has_conflicts());
        repo
    }

    #[test]
    fn two_file_merge_resolve_and_merge_commit() {
        let tmp = tempfile::tempdir().expect("temp dir");
        drop(two_file_merge_conflict(tmp.path()));
        assert!(merge_in_progress(tmp.path()).expect("merge state"));
        let files = load_conflicts(tmp.path()).expect("conflicts");
        let paths: Vec<&str> = files.iter().map(|file| file.path.as_str()).collect();
        assert_eq!(paths, ["alpha.txt", "beta.txt"]);
        assert!(files.iter().all(|file| !file.binary));

        let alpha = load_conflict_sides(tmp.path(), Path::new("alpha.txt")).expect("alpha");
        assert_eq!(alpha.ours.as_deref(), Some("ours-a\n"));
        assert_eq!(alpha.theirs.as_deref(), Some("theirs-a\n"));
        assert!(!alpha.binary);

        write_resolution(tmp.path(), Path::new("alpha.txt"), b"resolved-a\n").expect("alpha");
        write_resolution(tmp.path(), Path::new("beta.txt"), b"resolved-b\n").expect("beta");
        let repo = open_repository(tmp.path()).expect("reopen");
        assert!(!repo.index().expect("index").has_conflicts());
        drop(repo);

        let oid = commit_index(tmp.path(), "Merge topic").expect("merge commit");
        let repo = open_repository(tmp.path()).expect("reopen");
        let commit = repo
            .find_commit(git2::Oid::from_str(&oid).expect("oid"))
            .expect("commit");
        assert_eq!(commit.parent_count(), 2);
        assert_eq!(commit.summary(), Some("Merge topic"));
        assert!(!merge_in_progress(tmp.path()).expect("cleaned"));
        assert_eq!(blob_at_head(&repo, "alpha.txt"), b"resolved-a\n");
        assert_eq!(blob_at_head(&repo, "beta.txt"), b"resolved-b\n");
        assert!(load_conflicts(tmp.path()).expect("none").is_empty());
    }

    fn file_url(dir: &Path) -> String {
        let abs = dir.canonicalize().expect("canonicalize");
        format!("file://{}", abs.display())
    }

    #[test]
    fn git_watch_relative_lists_git_metadata() {
        assert_eq!(
            GIT_WATCH_RELATIVE,
            ["HEAD", "index", "packed-refs", "MERGE_HEAD", "refs"]
        );
    }

    #[test]
    fn list_remotes_is_local_config_only() {
        let tmp = tempfile::tempdir().expect("temp dir");
        let repo = build_fixture(tmp.path());
        assert!(list_remotes(tmp.path()).expect("none").is_empty());
        repo.remote("origin", "file:///tmp/git-manager-no-connect")
            .expect("remote");
        repo.remote("other", "file:///tmp/git-manager-other")
            .expect("other");
        drop(repo);
        let remotes = list_remotes(tmp.path()).expect("list");
        assert_eq!(remotes.len(), 2);
        assert_eq!(default_remote_name(&remotes), Some("origin"));
    }

    #[test]
    fn file_url_fetch_updates_tracking_ref() {
        let src = tempfile::tempdir().expect("src");
        let dst = tempfile::tempdir().expect("dst");
        let src_repo = build_fixture(src.path());
        set_identity(&src_repo);
        drop(src_repo);
        let dst_repo = init_repo(dst.path());
        dst_repo
            .remote("origin", &file_url(src.path()))
            .expect("remote");
        drop(dst_repo);
        fetch_remote(dst.path(), "origin", None).expect("fetch");
        let repo = open_repository(dst.path()).expect("reopen");
        let oid = repo
            .refname_to_id("refs/remotes/origin/main")
            .expect("origin/main");
        let src_oid = open_repository(src.path())
            .expect("src")
            .refname_to_id("refs/heads/main")
            .expect("src main");
        assert_eq!(oid, src_oid);
    }

    #[test]
    fn clone_repository_from_file_url() {
        let src = tempfile::tempdir().expect("src");
        let dst_parent = tempfile::tempdir().expect("dst parent");
        let src_repo = build_fixture(src.path());
        set_identity(&src_repo);
        drop(src_repo);
        let dest = dst_parent.path().join("app");
        clone_repository(&file_url(src.path()), &dest).expect("clone");
        assert!(dest.join(".git").exists());
        let remotes = list_remotes(&dest).expect("remotes");
        assert_eq!(remotes.len(), 1);
        assert!(remotes[0].url.starts_with("file://"), "{}", remotes[0].url);
        assert!(!remotes[0].url.contains('@'));
        assert!(clone_repository(&file_url(src.path()), &dest).is_err());
    }

    #[test]
    fn add_origin_refuses_existing_and_userinfo() {
        let tmp = tempfile::tempdir().expect("tmp");
        drop(init_repo(tmp.path()));
        add_origin(tmp.path(), "https://github.com/acme/app.git").expect("add");
        let remotes = list_remotes(tmp.path()).expect("list");
        assert_eq!(remotes.len(), 1);
        assert_eq!(remotes[0].name, "origin");
        assert_eq!(remotes[0].url, "https://github.com/acme/app.git");
        assert!(!remotes[0].url.contains('@'));
        assert!(add_origin(tmp.path(), "https://github.com/acme/app.git").is_err());
        let other = tempfile::tempdir().expect("other");
        drop(init_repo(other.path()));
        assert!(add_origin(other.path(), "https://ghu_leak@github.com/acme/app.git").is_err());
        assert!(list_remotes(other.path()).expect("none").is_empty());
    }

    #[test]
    fn https_plaintext_auth_debug_redacts_password() {
        let auth = HttpsPlaintextAuth::github_oauth("ghu_secretfixture");
        let debug = format!("{auth:?}");
        let display = format!("{auth}");
        assert_eq!(auth.username(), "x-access-token");
        assert_eq!(auth.domain(), "github.com");
        assert_eq!(auth.password(), "ghu_secretfixture");
        assert!(!debug.contains("ghu_"));
        assert!(!display.contains("ghu_"));
        assert!(debug.contains("[redacted]"));
    }

    fn clone_fixture() -> (tempfile::TempDir, tempfile::TempDir, PathBuf) {
        let origin = tempfile::tempdir().expect("origin");
        let parent = tempfile::tempdir().expect("parent");
        let origin_repo = build_fixture(origin.path());
        set_identity(&origin_repo);
        drop(origin_repo);
        let dest = parent.path().join("app");
        clone_repository(&file_url(origin.path()), &dest).expect("clone");
        (origin, parent, dest)
    }

    fn extra_commit(
        dir: &Path,
        subject: &'static str,
        content: &'static str,
        time: i64,
    ) -> git2::Oid {
        let repo = open_repository(dir).expect("open");
        set_identity(&repo);
        let parent = repo
            .head()
            .expect("head")
            .peel_to_commit()
            .expect("commit")
            .id();
        write_commit(
            &repo,
            &FixtureSpec {
                subject,
                author_name: "M1 Tester",
                author_email: "m1@example.test",
                time,
                content,
            },
            Some(parent),
        )
    }

    #[test]
    fn t1_file_url_tips_even_ahead_behind_diverged() {
        let (origin, _parent, dest) = clone_fixture();
        let even = classify_push_readiness(&dest).expect("even");
        assert!(matches!(even, PushReadiness::Even { .. }), "{even:?}");
        assert!(!even.may_push());

        extra_commit(&dest, "local ahead", "ahead\n", 1_800_000_000);
        let ahead = classify_push_readiness(&dest).expect("ahead");
        assert!(matches!(ahead, PushReadiness::Ahead { .. }), "{ahead:?}");
        assert!(ahead.may_push());

        let (origin_b, _parent_b, dest_b) = clone_fixture();
        extra_commit(origin_b.path(), "origin behind", "behind\n", 1_800_000_060);
        fetch_remote(&dest_b, "origin", None).expect("fetch behind");
        let behind = classify_push_readiness(&dest_b).expect("behind");
        assert!(matches!(behind, PushReadiness::Behind { .. }), "{behind:?}");
        assert!(!behind.may_push());

        extra_commit(&dest, "local diverge", "diverge-local\n", 1_800_000_120);
        extra_commit(
            origin.path(),
            "origin diverge",
            "diverge-origin\n",
            1_800_000_180,
        );
        fetch_remote(&dest, "origin", None).expect("fetch diverge");
        let diverged = classify_push_readiness(&dest).expect("diverged");
        assert!(
            matches!(diverged, PushReadiness::Diverged { .. }),
            "{diverged:?}"
        );
        assert!(!diverged.may_push());
    }

    #[test]
    fn t2_detached_unborn_missing_upstream_are_not_ahead() {
        let unborn = tempfile::tempdir().expect("unborn");
        drop(init_repo(unborn.path()));
        let err = classify_push_readiness(unborn.path()).expect_err("unborn");
        assert!(err.message().contains("unborn"), "{}", err.message());

        let detached = tempfile::tempdir().expect("detached");
        let repo = build_fixture(detached.path());
        let tip = repo.head().expect("head").peel_to_commit().expect("commit");
        repo.set_head_detached(tip.id()).expect("detach");
        drop(tip);
        drop(repo);
        let err = classify_push_readiness(detached.path()).expect_err("detached");
        assert!(err.message().contains("detached"), "{}", err.message());

        let missing = tempfile::tempdir().expect("missing");
        drop(build_fixture(missing.path()));
        let none = classify_push_readiness(missing.path()).expect("no upstream");
        assert!(matches!(none, PushReadiness::NoUpstream { .. }), "{none:?}");
        assert!(none.may_push());
        assert!(none.upstream().is_none());
    }

    #[test]
    fn t3_classify_does_not_fetch_push_or_merge() {
        let (_origin, _parent, dest) = clone_fixture();
        extra_commit(&dest, "local only", "local\n", 1_800_000_240);
        let head_before = open_repository(&dest)
            .expect("open")
            .refname_to_id("HEAD")
            .expect("head");
        let origin_before = open_repository(&dest)
            .expect("open")
            .refname_to_id("refs/remotes/origin/main")
            .expect("origin/main");
        let config_before = fs::read_to_string(dest.join(".git/config")).expect("config");
        let classified = classify_push_readiness(&dest).expect("ahead");
        assert!(matches!(classified, PushReadiness::Ahead { .. }));
        let head_after = open_repository(&dest)
            .expect("open")
            .refname_to_id("HEAD")
            .expect("head");
        let origin_after = open_repository(&dest)
            .expect("open")
            .refname_to_id("refs/remotes/origin/main")
            .expect("origin/main");
        assert_eq!(head_before, head_after);
        assert_eq!(origin_before, origin_after);
        assert!(!merge_in_progress(&dest).expect("merge"));
        let config_after = fs::read_to_string(dest.join(".git/config")).expect("config");
        assert_eq!(config_before, config_after);
    }

    #[test]
    fn t4_readiness_debug_uses_short_ids_never_tokens() {
        let (_origin, _parent, dest) = clone_fixture();
        let even = classify_push_readiness(&dest).expect("even");
        let debug = format!("{even:?}");
        let display = format!("{even}");
        let full = even.head().id();
        let short = even.head().short_id();
        assert_eq!(short.len(), 7);
        assert!(full.starts_with(short));
        assert!(debug.contains(short));
        assert!(display.contains(short));
        assert!(!even.head().subject().is_empty());
        assert!(!debug.contains("ghu_"));
        assert!(!display.contains("ghu_"));
        assert!(!debug.contains("ghr_"));
        assert!(!display.contains("ghr_"));
        let tokenish = CommitTip {
            id: "abc1234deadbeef".into(),
            subject: "msg".into(),
        };
        let leaked = PushReadiness::NoUpstream {
            head: CommitTip {
                id: "aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa".into(),
                subject: "ghu_secretfixture".into(),
            },
        };
        let leaked_debug = format!("{leaked:?}");
        assert!(leaked_debug.contains("aaaaaaa"));
        assert!(!leaked_debug.contains("aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa"));
        assert_eq!(tokenish.short_id(), "abc1234");
    }

    #[test]
    fn t6_t7_t8_push_action_pauses_behind_and_never_forces() {
        let (origin, _parent, dest) = clone_fixture();
        let even = classify_push_readiness(&dest).expect("even");
        assert_eq!(push_action(&even), PushAction::SkipEven);

        extra_commit(&dest, "ahead", "ahead\n", 1_800_000_300);
        let ahead = classify_push_readiness(&dest).expect("ahead");
        assert_eq!(push_action(&ahead), PushAction::ConfirmPush);
        assert_ne!(push_action(&ahead), PushAction::PauseForPull);

        extra_commit(origin.path(), "behind", "behind\n", 1_800_000_360);
        fetch_remote(&dest, "origin", None).expect("fetch");
        let diverged = classify_push_readiness(&dest).expect("diverged");
        assert_eq!(push_action(&diverged), PushAction::PauseForPull);

        let (origin_b, _parent_b, dest_b) = clone_fixture();
        extra_commit(origin_b.path(), "only behind", "ob\n", 1_800_000_380);
        fetch_remote(&dest_b, "origin", None).expect("fetch behind");
        let behind = classify_push_readiness(&dest_b).expect("behind");
        assert_eq!(push_action(&behind), PushAction::PauseForPull);

        let missing = tempfile::tempdir().expect("missing");
        drop(build_fixture(missing.path()));
        let none = classify_push_readiness(missing.path()).expect("none");
        assert_eq!(push_action(&none), PushAction::ConfirmPush);
    }

    #[test]
    fn t9_pull_refuses_dirty_or_conflicted() {
        let (_origin, _parent, dest) = clone_fixture();
        std::fs::write(dest.join("note.txt"), "dirty\n").expect("dirty");
        let err = pull_upstream(&dest).expect_err("dirty");
        assert!(err.message().contains("dirty"), "{}", err.message());

        let tmp = tempfile::tempdir().expect("conflicted");
        drop(two_file_merge_conflict(tmp.path()));
        let err = pull_upstream(tmp.path()).expect_err("conflicted");
        assert!(
            err.message().contains("dirty") || err.message().contains("merge"),
            "{}",
            err.message()
        );
    }

    #[test]
    fn t10_t11_pull_merges_without_push() {
        let (origin, _parent, dest) = clone_fixture();
        extra_commit(origin.path(), "origin behind", "behind\n", 1_800_000_460);
        fetch_remote(&dest, "origin", None).expect("fetch");
        let origin_oid = open_repository(origin.path())
            .expect("origin")
            .refname_to_id("HEAD")
            .expect("origin head");
        assert_eq!(pull_upstream(&dest).expect("ff"), PullResult::FastForward);
        assert!(!merge_in_progress(&dest).expect("no merge"));
        let origin_after = open_repository(origin.path())
            .expect("origin")
            .refname_to_id("HEAD")
            .expect("origin head");
        assert_eq!(origin_oid, origin_after);

        let (origin_d, _parent_d, dest_d) = clone_fixture();
        extra_commit(&dest_d, "local diverge", "local-d\n", 1_800_000_520);
        extra_commit(
            origin_d.path(),
            "origin diverge",
            "origin-d\n",
            1_800_000_580,
        );
        fetch_remote(&dest_d, "origin", None).expect("fetch");
        assert_eq!(
            pull_upstream(&dest_d).expect("conflicts"),
            PullResult::Conflicts
        );
        assert!(merge_in_progress(&dest_d).expect("MERGE_HEAD"));
        let origin_d_oid = open_repository(origin_d.path())
            .expect("origin")
            .refname_to_id("HEAD")
            .expect("head");
        let origin_d_after = open_repository(origin_d.path())
            .expect("origin")
            .refname_to_id("HEAD")
            .expect("head");
        assert_eq!(origin_d_oid, origin_d_after);
    }

    #[test]
    fn fetch_with_https_auth_does_not_write_token_to_config() {
        let src = tempfile::tempdir().expect("src");
        let dst = tempfile::tempdir().expect("dst");
        let src_repo = build_fixture(src.path());
        set_identity(&src_repo);
        drop(src_repo);
        let dst_repo = init_repo(dst.path());
        dst_repo
            .remote("origin", &file_url(src.path()))
            .expect("remote");
        drop(dst_repo);
        let auth = HttpsPlaintextAuth::github_oauth("ghu_secretfixture");
        fetch_remote(dst.path(), "origin", Some(&auth)).expect("fetch");
        let remotes = list_remotes(dst.path()).expect("remotes");
        assert!(!remotes[0].url.contains('@'), "{}", remotes[0].url);
        assert!(!remotes[0].url.contains("ghu_"), "{}", remotes[0].url);
        let text = fs::read_to_string(dst.path().join(".git/config")).expect("config");
        assert!(!text.contains("ghu_"));
        assert!(!text.contains("x-access-token"));
        assert!(!text.contains("secretfixture"));
    }

    #[test]
    fn file_url_push_updates_other_repo() {
        let dest = tempfile::tempdir().expect("dest");
        let src = tempfile::tempdir().expect("src");
        let mut opts = git2::RepositoryInitOptions::new();
        opts.external_template(false)
            .bare(true)
            .initial_head("main");
        drop(git2::Repository::init_opts(dest.path(), &opts).expect("bare"));
        let src_repo = build_fixture(src.path());
        set_identity(&src_repo);
        src_repo
            .remote("origin", &file_url(dest.path()))
            .expect("remote");
        drop(src_repo);
        let (remote, dst) = push_current_branch(src.path(), None).expect("push");
        assert_eq!(remote, "origin");
        assert_eq!(dst, "refs/heads/main");
        let dest_repo = git2::Repository::open(dest.path()).expect("open dest");
        let dest_oid = dest_repo
            .refname_to_id("refs/heads/main")
            .expect("dest main");
        let src_oid = open_repository(src.path())
            .expect("src")
            .refname_to_id("refs/heads/main")
            .expect("src main");
        assert_eq!(dest_oid, src_oid);
    }

    #[test]
    fn push_detached_head_refuses() {
        let tmp = tempfile::tempdir().expect("temp dir");
        let repo = build_fixture(tmp.path());
        set_identity(&repo);
        repo.remote("origin", "file:///tmp/git-manager-no-push")
            .expect("remote");
        let tip = repo.head().expect("head").peel_to_commit().expect("commit");
        repo.set_head_detached(tip.id()).expect("detach");
        drop(tip);
        drop(repo);
        let err = push_current_branch(tmp.path(), None).expect_err("detached");
        assert!(err.message().contains("detached"));
    }

    #[test]
    fn git_identity_ready_requires_name_and_email() {
        assert!(!git_identity_ready("", "a@b.test"));
        assert!(!git_identity_ready("Ada", ""));
        assert!(!git_identity_ready("Ada", "not-an-email"));
        assert!(!git_identity_ready("Ada", "@b.test"));
        assert!(!git_identity_ready("Ada", "ada@"));
        assert!(!git_identity_ready("Ada", "ada@ example.test"));
        assert!(git_identity_ready(" Ada ", " ada@example.test "));
        assert_eq!(
            normalize_git_identity(" Ada ", " ada@example.test "),
            Some(("Ada".into(), "ada@example.test".into()))
        );
    }

    #[test]
    fn init_repository_sets_local_identity_and_leaves_unborn() {
        let tmp = tempfile::tempdir().expect("temp");
        let global_before = git2::Config::find_global()
            .ok()
            .and_then(|path| git2::Config::open(&path).ok())
            .and_then(|cfg| cfg.get_string("user.name").ok());
        let opened =
            init_repository(tmp.path(), "S2 Init Tester", "s2@example.test").expect("init");
        assert_eq!(opened, tmp.path());
        assert!(tmp.path().join(".git").exists());
        let repo = git2::Repository::open(tmp.path()).expect("open");
        assert!(repo.head().is_err());
        let cfg = repo.config().expect("cfg");
        let local = cfg.open_level(git2::ConfigLevel::Local).expect("local");
        assert_eq!(
            local.get_string("user.name").expect("name"),
            "S2 Init Tester"
        );
        assert_eq!(
            local.get_string("user.email").expect("email"),
            "s2@example.test"
        );
        let global_after = git2::Config::find_global()
            .ok()
            .and_then(|path| git2::Config::open(&path).ok())
            .and_then(|cfg| cfg.get_string("user.name").ok());
        assert_eq!(global_before, global_after);
    }

    #[test]
    fn init_repository_refuses_existing_and_bad_identity() {
        let tmp = tempfile::tempdir().expect("temp");
        init_repository(tmp.path(), "Ada", "ada@example.test").expect("first");
        let err = init_repository(tmp.path(), "Ada", "ada@example.test").expect_err("exists");
        assert!(err.message().contains("already"));
        let empty = tempfile::tempdir().expect("empty");
        assert!(init_repository(empty.path(), "", "ada@example.test").is_err());
        let file = tempfile::NamedTempFile::new().expect("file");
        assert!(init_repository(file.path(), "Ada", "ada@example.test").is_err());
    }
}
