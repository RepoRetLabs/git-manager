use super::*;

struct Row<'a> {
    ignored: bool,
    is_dir: bool,
    path: &'a str,
}

struct Case {
    name: &'static str,
    files: &'static [(&'static str, &'static [u8])],
    info: Option<&'static [u8]>,
    excludes: Option<&'static [u8]>,
    ignore_case: bool,
    rows: Vec<Row<'static>>,
}

fn row(ignored: bool, is_dir: bool, path: &'static str) -> Row<'static> {
    Row {
        ignored,
        is_dir,
        path,
    }
}

fn cases() -> Vec<Case> {
    vec![
        Case {
            name: "basic",
            files: &[(
                ".gitignore",
                b"*.log\nbuild/\n!keep.log\n/root.o\nsub/only.txt\n\\#hash.txt\n\\!bang.txt\n",
            )],
            info: None,
            excludes: None,
            ignore_case: false,
            rows: vec![
                row(true, false, "a.log"),
                row(true, false, "dir/a.log"),
                row(false, false, "keep.log"),
                row(true, true, "build"),
                row(true, false, "build/a"),
                row(true, false, "root.o"),
                row(false, false, "nested/root.o"),
                row(true, false, "sub/only.txt"),
                row(false, false, "sub/other.txt"),
                row(true, false, "#hash.txt"),
                row(true, false, "!bang.txt"),
                row(true, false, "note.log"),
                row(false, false, "keep.log.bak"),
            ],
        },
        Case {
            name: "logs-file",
            files: &[(".gitignore", b"logs/\nbuild\n")],
            info: None,
            excludes: None,
            ignore_case: false,
            rows: vec![
                row(false, false, "logs"),
                row(false, false, "blog"),
                row(true, false, "build"),
            ],
        },
        Case {
            name: "spaces",
            files: &[(
                ".gitignore",
                b"trim   \nkeep\\ \n# comment\n\\#not-comment\n  lead\n",
            )],
            info: None,
            excludes: None,
            ignore_case: false,
            rows: vec![
                row(true, false, "trim"),
                row(false, false, "trim "),
                row(true, false, "keep "),
                row(false, false, "keep"),
                row(true, false, "#not-comment"),
                row(false, false, "comment"),
                row(true, false, "  lead"),
                row(false, false, "lead"),
            ],
        },
        Case {
            name: "globs",
            files: &[(
                ".gitignore",
                b"foo*\nba?\nqu[a-c]x\nfile.[ch]\n[[:digit:]]num\nstar/a*b\ndir/*.c\n",
            )],
            info: None,
            excludes: None,
            ignore_case: false,
            rows: vec![
                row(true, false, "foo"),
                row(true, false, "foo2"),
                row(false, false, "fo"),
                row(true, false, "bar"),
                row(false, false, "ba"),
                row(false, false, "barr"),
                row(true, false, "quax"),
                row(true, false, "qubx"),
                row(true, false, "qucx"),
                row(false, false, "qudx"),
                row(false, false, "qux"),
                row(true, false, "file.c"),
                row(true, false, "file.h"),
                row(false, false, "file.ch"),
                row(false, false, "file.d"),
                row(true, false, "5num"),
                row(false, false, "anum"),
                row(true, false, "star/axb"),
                row(true, false, "star/ab"),
                row(false, false, "star/a/b"),
                row(true, false, "dir/a.c"),
                row(false, false, "dir/sub/a.c"),
                row(false, false, "other/a.c"),
            ],
        },
        Case {
            name: "dirslash",
            files: &[(".gitignore", b"logs/\n")],
            info: None,
            excludes: None,
            ignore_case: false,
            rows: vec![
                row(true, true, "logs"),
                row(true, false, "logs/a"),
                row(true, false, "logs/b/c"),
            ],
        },
        Case {
            name: "dstar",
            files: &[(".gitignore", b"**/secret\ndocs/**\na/**/b\nc/**/**\n")],
            info: None,
            excludes: None,
            ignore_case: false,
            rows: vec![
                row(true, false, "secret"),
                row(true, false, "x/secret"),
                row(true, false, "x/y/secret"),
                row(false, true, "docs"),
                row(true, false, "docs/a/b"),
                row(true, true, "a/b"),
                row(true, false, "a/b/c"),
                row(true, false, "a/x/b"),
                row(true, false, "a/x/y/b"),
                row(false, false, "a/z/c"),
                row(false, false, "ab"),
                row(false, true, "c"),
                row(true, false, "c/d/e"),
            ],
        },
        Case {
            name: "nested-bang",
            files: &[
                (".gitignore", b"*\n!/keep\n!/re\n"),
                ("keep/.gitignore", b"!wanted.txt\n"),
                ("re/.gitignore", b"*\n!*.keep\n"),
            ],
            info: None,
            excludes: None,
            ignore_case: false,
            rows: vec![
                row(false, true, "keep"),
                row(false, false, "keep/wanted.txt"),
                row(true, false, "keep/other.txt"),
                row(false, true, "re"),
                row(false, false, "re/a.keep"),
                row(true, false, "re/a.txt"),
                row(true, true, "re/sub"),
                row(true, false, "re/sub/x.keep"),
                row(true, false, "re/sub/x.txt"),
                row(true, false, "plain.txt"),
            ],
        },
        Case {
            name: "parent",
            files: &[(
                ".gitignore",
                b"secret/\n!secret/visible\npub/*\n!pub/visible\n",
            )],
            info: None,
            excludes: None,
            ignore_case: false,
            rows: vec![
                row(true, true, "secret"),
                row(true, false, "secret/visible"),
                row(true, false, "secret/other"),
                row(false, true, "pub"),
                row(false, false, "pub/visible"),
                row(true, false, "pub/hidden"),
            ],
        },
        Case {
            name: "precedence",
            files: &[(".gitignore", b"!from-info\nfrom-root\n")],
            info: Some(b"from-info\n!shared\n"),
            excludes: Some(b"from-global\nshared\n"),
            ignore_case: false,
            rows: vec![
                row(true, false, "from-global"),
                row(false, false, "shared"),
                row(false, false, "from-info"),
                row(true, false, "from-root"),
                row(false, false, "other"),
            ],
        },
        Case {
            name: "nested-override",
            files: &[
                (".gitignore", b"*.secret\n"),
                ("nested/.gitignore", b"!ok.secret\n"),
            ],
            info: None,
            excludes: None,
            ignore_case: false,
            rows: vec![
                row(false, false, "nested/ok.secret"),
                row(true, false, "nested/no.secret"),
                row(true, false, "ok.secret"),
                row(false, true, "nested/deep"),
                row(false, false, "nested/deep/ok.secret"),
            ],
        },
        Case {
            name: "anchor",
            files: &[(".gitignore", b"/top\nmid/file\n*/star\n")],
            info: None,
            excludes: None,
            ignore_case: false,
            rows: vec![
                row(true, false, "top"),
                row(false, false, "a/top"),
                row(true, false, "mid/file"),
                row(false, false, "a/mid/file"),
                row(true, false, "x/star"),
                row(false, false, "star"),
                row(false, false, "a/b/star"),
            ],
        },
        Case {
            name: "bom",
            files: &[(".gitignore", b"\xef\xbb\xbfbom.txt\ncrlf.txt\r\n")],
            info: None,
            excludes: None,
            ignore_case: false,
            rows: vec![
                row(true, false, "bom.txt"),
                row(true, false, "crlf.txt"),
                row(false, false, "bom"),
            ],
        },
        Case {
            name: "icase",
            files: &[(".gitignore", b"Foo\n[A]bar\n")],
            info: None,
            excludes: None,
            ignore_case: true,
            rows: vec![
                row(true, false, "foo"),
                row(true, false, "Foo"),
                row(true, false, "FOO"),
                row(false, false, "abar"),
                row(false, false, "Abar"),
                row(false, false, "bbar"),
            ],
        },
        Case {
            name: "csense",
            files: &[(".gitignore", b"Foo\n")],
            info: None,
            excludes: None,
            ignore_case: false,
            rows: vec![row(false, false, "foo"), row(true, false, "Foo")],
        },
        Case {
            name: "nocross",
            files: &[(".gitignore", b"a*b\na?b\n")],
            info: None,
            excludes: None,
            ignore_case: false,
            rows: vec![
                row(true, false, "axb"),
                row(true, false, "ab"),
                row(false, false, "a/b"),
                row(false, false, "a/xb"),
                row(true, false, "axxb"),
            ],
        },
        Case {
            name: "classic",
            files: &[(".gitignore", b"*\n!*/\n!*.wanted\n")],
            info: None,
            excludes: None,
            ignore_case: false,
            rows: vec![
                row(false, true, "foo"),
                row(false, true, "foo/bar"),
                row(false, false, "foo/a.wanted"),
                row(true, false, "foo/a.txt"),
                row(false, false, "foo/bar/a.wanted"),
                row(false, false, "a.wanted"),
                row(true, false, "a.txt"),
            ],
        },
        Case {
            name: "morestar",
            files: &[(".gitignore", b"/**/foo\nbar/**\nxyz/**/end\n")],
            info: None,
            excludes: None,
            ignore_case: false,
            rows: vec![
                row(true, false, "foo"),
                row(true, false, "a/foo"),
                row(true, false, "a/b/foo"),
                row(false, false, "notfoo"),
                row(false, true, "bar"),
                row(true, false, "bar/x"),
                row(true, false, "bar/y/z"),
                row(false, true, "xyz"),
                row(true, false, "xyz/end"),
                row(true, false, "xyz/a/end"),
            ],
        },
        Case {
            name: "classneg",
            files: &[(".gitignore", b"file[!ab].txt\npre\\*.txt\nq[\\]a].txt\n")],
            info: None,
            excludes: None,
            ignore_case: false,
            rows: vec![
                row(true, false, "filec.txt"),
                row(false, false, "filea.txt"),
                row(false, false, "fileb.txt"),
                row(true, false, "pre*.txt"),
                row(false, false, "preX.txt"),
                row(true, false, "q].txt"),
                row(true, false, "qa.txt"),
                row(false, false, "qb.txt"),
            ],
        },
        Case {
            name: "nested-deeper",
            files: &[
                (".gitignore", b"vendor/*\n!vendor/keep/\n"),
                ("vendor/keep/.gitignore", b"*\n!*.rs\n"),
            ],
            info: None,
            excludes: None,
            ignore_case: false,
            rows: vec![
                row(false, true, "vendor"),
                row(true, false, "vendor/drop"),
                row(false, true, "vendor/keep"),
                row(false, false, "vendor/keep/a.rs"),
                row(true, false, "vendor/keep/a.txt"),
            ],
        },
        Case {
            name: "info-only",
            files: &[],
            info: Some(b"*.tmp\n"),
            excludes: None,
            ignore_case: false,
            rows: vec![row(true, false, "a.tmp"), row(false, false, "a.txt")],
        },
        Case {
            name: "global-only",
            files: &[],
            info: None,
            excludes: Some(b"*.tmp\n!keep.tmp\n"),
            ignore_case: false,
            rows: vec![
                row(true, false, "a.tmp"),
                row(false, false, "keep.tmp"),
                row(false, false, "a.txt"),
            ],
        },
        Case {
            name: "escaped-mid",
            files: &[(".gitignore", b"a\\!b\n\\#c\n")],
            info: None,
            excludes: None,
            ignore_case: false,
            rows: vec![
                row(true, false, "a!b"),
                row(false, false, "ab"),
                row(true, false, "#c"),
            ],
        },
        Case {
            name: "negated-class",
            files: &[(".gitignore", b"![[:digit:]]x\n[:digit:]\n")],
            info: None,
            excludes: None,
            ignore_case: false,
            rows: vec![
                row(false, false, "5x"),
                row(false, false, "ax"),
                row(false, false, "55x"),
                row(true, false, "d"),
                row(false, false, "5"),
            ],
        },
        Case {
            name: "nested-anchor",
            files: &[("sub/.gitignore", b"inner/x\n")],
            info: None,
            excludes: None,
            ignore_case: false,
            rows: vec![
                row(true, false, "sub/inner/x"),
                row(false, false, "inner/x"),
                row(false, false, "sub/inner/y"),
                row(false, false, "sub/z/inner/x"),
            ],
        },
    ]
}

fn write_repo(dir: &Path, case: &Case) -> PathBuf {
    let repo = {
        let mut opts = git2::RepositoryInitOptions::new();
        opts.external_template(false);
        opts.initial_head("main");
        git2::Repository::init_opts(dir, &opts).expect("init")
    };
    let excludes = dir.join("excludes-file");
    std::fs::write(&excludes, case.excludes.unwrap_or(b"")).expect("excludes");
    let mut config = repo.config().expect("config");
    config
        .set_str(
            "core.excludesFile",
            excludes.to_str().expect("excludes path"),
        )
        .expect("set excludes");
    config
        .set_bool("core.ignorecase", case.ignore_case)
        .expect("set ignorecase");
    drop(config);
    drop(repo);
    if let Some(info) = case.info {
        let info_dir = dir.join(".git").join("info");
        std::fs::create_dir_all(&info_dir).expect("info dir");
        std::fs::write(info_dir.join("exclude"), info).expect("info exclude");
    }
    for (rel, bytes) in case.files {
        let path = dir.join(rel);
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent).expect("parent");
        }
        std::fs::write(path, bytes).expect("write rules");
    }
    excludes
}

fn rules_for(dir: &Path) -> IgnoreRules {
    let _lock = crate::worktree::app_ignore::snapshot_test_lock();
    let repo = git2::Repository::open(dir).expect("reopen");
    IgnoreRules::from_parts_with_app(&repo, None, &[])
}

#[test]
fn expected_table_matches_gitignore_rules() {
    let cases = cases();
    let total: usize = cases.iter().map(|case| case.rows.len()).sum();
    assert!(
        total >= 90,
        "the expected table has {total} paths, want at least 90"
    );
    for case in &cases {
        let tmp = tempfile::TempDir::new().expect("tmp");
        write_repo(tmp.path(), case);
        let rules = rules_for(tmp.path());
        for row in &case.rows {
            let got = rules.is_ignored(row.path, row.is_dir);
            assert_eq!(
                got, row.ignored,
                "{} path {} dir {} expected ignored {}",
                case.name, row.path, row.is_dir, row.ignored
            );
        }
    }
}

#[test]
fn colon_inside_a_class_is_literal() {
    assert!(wildmatch(b"[:]", b":", 0));
    assert!(wildmatch(b"[:digit:]", b":", 0));
    assert!(wildmatch(b"[:digit:]", b"d", 0));
    assert!(!wildmatch(b"[:digit:]", b"5", 0));
    assert!(wildmatch(b"[[:digit:]]", b"5", 0));
    assert!(!wildmatch(b"[[:digit:]]", b"d", 0));
}

#[test]
fn space_class_matches_git_ctype() {
    let samples: &[(u8, bool)] = &[
        (b' ', true),
        (b'\t', true),
        (b'\n', true),
        (b'\r', true),
        (0x0B, false),
        (0x0C, false),
        (b'a', false),
    ];
    for (byte, hit) in samples {
        assert_eq!(wildmatch(b"[[:space:]]", &[*byte], 0), *hit, "byte {byte}");
    }
    if !git_on_path() {
        eprintln!("space_class_matches_git_ctype: git is not on PATH; skipping the git compare");
        return;
    }
    let tmp = tempfile::tempdir().expect("tmp");
    let repo = {
        let mut opts = git2::RepositoryInitOptions::new();
        opts.external_template(false);
        opts.initial_head("main");
        git2::Repository::init_opts(tmp.path(), &opts).expect("init")
    };
    let excludes = tmp.path().join("excludes-file");
    std::fs::write(&excludes, b"").expect("excludes");
    repo.config()
        .expect("config")
        .set_str("core.excludesFile", excludes.to_str().expect("path"))
        .expect("set excludes");
    drop(repo);
    std::fs::write(tmp.path().join(".gitignore"), b"[[:space:]]\n").expect("rules");
    for (byte, hit) in samples {
        if matches!(*byte, b'\n' | b'\r') {
            continue;
        }
        let path = String::from_utf8(vec![*byte]).expect("ascii");
        let status = std::process::Command::new("git")
            .arg("-C")
            .arg(tmp.path())
            .args(["check-ignore", "--no-index", "-q", "--"])
            .arg(&path)
            .status()
            .expect("git check-ignore");
        assert_eq!(status.success(), *hit, "git byte {byte}");
    }
}

fn git_on_path() -> bool {
    std::process::Command::new("git")
        .arg("--version")
        .output()
        .is_ok_and(|out| out.status.success())
}

fn materialize(dir: &Path, rows: &[Row<'_>]) {
    let dirs: Vec<&str> = rows
        .iter()
        .filter(|row| row.is_dir)
        .map(|row| row.path)
        .collect();
    for rel in dirs {
        let path = dir.join(rel);
        if path.is_file() {
            panic!("file blocks dir {rel}");
        }
        std::fs::create_dir_all(path).expect("mkdir");
    }
    for row in rows {
        if row.is_dir {
            continue;
        }
        let path = dir.join(row.path);
        if let Some(parent) = path.parent() {
            if parent.is_file() {
                panic!("file blocks parent of {}", row.path);
            }
            std::fs::create_dir_all(parent).expect("parent");
        }
        if path.is_dir() {
            panic!("dir blocks file {}", row.path);
        }
        if !path.exists() {
            std::fs::write(&path, b"x\n").expect("file");
        }
    }
}

fn git_ignored(dir: &Path, rows: &[Row<'_>]) -> Vec<bool> {
    let mut stdin = String::new();
    for row in rows {
        stdin.push_str(row.path);
        stdin.push('\n');
    }
    let output = std::process::Command::new("git")
        .arg("-C")
        .arg(dir)
        .args(["check-ignore", "--no-index", "-v", "-n", "--stdin"])
        .stdin(std::process::Stdio::piped())
        .stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::piped())
        .spawn()
        .and_then(|mut child| {
            use std::io::Write;
            if let Some(mut pipe) = child.stdin.take() {
                pipe.write_all(stdin.as_bytes())?;
            }
            child.wait_with_output()
        })
        .expect("git check-ignore");
    let text = String::from_utf8_lossy(&output.stdout);
    let lines: Vec<&str> = text.lines().collect();
    assert_eq!(
        lines.len(),
        rows.len(),
        "git check-ignore lines {}\nstderr {}",
        text,
        String::from_utf8_lossy(&output.stderr)
    );
    lines
        .into_iter()
        .map(|line| match pattern_after_lineno(line) {
            None => false,
            Some(pattern) => !pattern.starts_with('!'),
        })
        .collect()
}

/// `source:lineno:pattern`, then a tab. The pattern may contain colons.
fn pattern_after_lineno(line: &str) -> Option<&str> {
    if line.starts_with("::") {
        return None;
    }
    let meta = line.split('\t').next().unwrap_or(line);
    let bytes = meta.as_bytes();
    let mut index = 0;
    while index < bytes.len() {
        if bytes[index] == b':' {
            let start = index + 1;
            let mut cursor = start;
            while cursor < bytes.len() && bytes[cursor].is_ascii_digit() {
                cursor += 1;
            }
            if cursor > start && cursor < bytes.len() && bytes[cursor] == b':' {
                return Some(&meta[cursor + 1..]);
            }
        }
        index += 1;
    }
    None
}

#[test]
fn git_check_ignore_agrees_when_git_is_present() {
    if !git_on_path() {
        eprintln!("git_check_ignore_agrees_when_git_is_present: git is not on PATH; skipping");
        return;
    }
    for case in &cases() {
        let tmp = tempfile::TempDir::new().expect("tmp");
        write_repo(tmp.path(), case);
        materialize(tmp.path(), &case.rows);
        let rules = rules_for(tmp.path());
        let git = git_ignored(tmp.path(), &case.rows);
        for (row, git_ignored) in case.rows.iter().zip(git) {
            let ours = rules.is_ignored(row.path, row.is_dir);
            assert_eq!(
                ours, git_ignored,
                "git mismatch {} {} dir {}",
                case.name, row.path, row.is_dir
            );
            assert_eq!(ours, row.ignored, "table drift {}", case.name);
        }
    }
}

struct Rng(u64);

impl Rng {
    fn next(&mut self) -> u64 {
        self.0 = self.0.wrapping_mul(6364136223846793005).wrapping_add(1);
        self.0
    }

    fn below(&mut self, count: usize) -> usize {
        (self.next() >> 33) as usize % count
    }
}

#[test]
fn fixed_seed_fuzz_matches_git_check_ignore() {
    if !git_on_path() {
        eprintln!("fixed_seed_fuzz_matches_git_check_ignore: git is not on PATH; skipping");
        return;
    }
    let mut rng = Rng(0x5035_0A10_2026);
    let words = ["a", "b", "c", "d", "file", "x", "secret", "keep"];
    let pieces = [
        "*.log",
        "foo",
        "*",
        "a*",
        "a?",
        "[abc]",
        "**/secret",
        "docs/**",
        "a/**/b",
        "/root",
        "mid/file",
        "dir/",
        "!keep",
        "!*/",
        "\\#hash",
        "name\\ ",
        "foo*",
        "bar/**",
        "[:digit:]",
    ];
    for index in 0..50 {
        let tmp = tempfile::TempDir::new().expect("tmp");
        let mut lines = String::new();
        let line_count = 1 + rng.below(5);
        for _ in 0..line_count {
            if rng.below(7) == 0 {
                lines.push_str("# comment\n");
                continue;
            }
            if rng.below(5) == 0 {
                lines.push('!');
            }
            lines.push_str(pieces[rng.below(pieces.len())]);
            if rng.below(6) == 0 {
                lines.push_str("   ");
            }
            lines.push('\n');
        }
        let nested = rng.below(2) == 0;
        let mut files: Vec<(String, Vec<u8>)> =
            vec![(".gitignore".to_string(), lines.into_bytes())];
        if nested {
            let mut nested_rules = String::new();
            nested_rules.push_str(pieces[rng.below(pieces.len())]);
            nested_rules.push('\n');
            if rng.below(2) == 0 {
                nested_rules.push('!');
                nested_rules.push_str(pieces[rng.below(pieces.len())]);
                nested_rules.push('\n');
            }
            files.push(("nest/.gitignore".to_string(), nested_rules.into_bytes()));
        }
        let mut leaves = Vec::new();
        let leaf_count = 4 + rng.below(5);
        for _ in 0..leaf_count {
            let depth = 1 + rng.below(3);
            let mut parts = Vec::new();
            for _ in 0..depth {
                parts.push(words[rng.below(words.len())]);
            }
            if nested && rng.below(2) == 0 {
                parts.insert(0, "nest");
            }
            leaves.push(parts.join("/"));
        }
        leaves.sort();
        leaves.dedup();
        let snapshot = leaves.clone();
        leaves.retain(|leaf| {
            !snapshot.iter().any(|other| {
                other.len() > leaf.len()
                    && other.starts_with(leaf.as_str())
                    && other.as_bytes().get(leaf.len()) == Some(&b'/')
            })
        });
        let mut rows = Vec::new();
        for leaf in &leaves {
            let mut acc = String::new();
            let parts: Vec<&str> = leaf.split('/').collect();
            for (part_index, part) in parts.iter().enumerate() {
                if !acc.is_empty() {
                    acc.push('/');
                }
                acc.push_str(part);
                let is_dir = part_index + 1 != parts.len();
                if rows.iter().any(|(path, _)| path == &acc) {
                    continue;
                }
                rows.push((acc.clone(), is_dir));
            }
        }
        let case_files: Vec<(&str, &[u8])> = files
            .iter()
            .map(|(name, bytes)| (name.as_str(), bytes.as_slice()))
            .collect();
        let owned_rows: Vec<Row> = rows
            .iter()
            .map(|(path, is_dir)| Row {
                ignored: false,
                is_dir: *is_dir,
                path: path.as_str(),
            })
            .collect();
        // write_repo wants 'static. Write this fuzz repo directly.
        {
            let mut opts = git2::RepositoryInitOptions::new();
            opts.external_template(false);
            opts.initial_head("main");
            let repo = git2::Repository::init_opts(tmp.path(), &opts).expect("init");
            let excludes = tmp.path().join("excludes-file");
            std::fs::write(&excludes, b"").expect("excludes");
            let mut config = repo.config().expect("config");
            config
                .set_str("core.excludesFile", excludes.to_str().expect("path"))
                .expect("excludes");
            config.set_bool("core.ignorecase", false).expect("case");
            drop(config);
            drop(repo);
            for (name, bytes) in &case_files {
                let path = tmp.path().join(name);
                if let Some(parent) = path.parent() {
                    std::fs::create_dir_all(parent).expect("parent");
                }
                std::fs::write(path, bytes).expect("rules");
            }
        }
        materialize(tmp.path(), &owned_rows);
        let rules = rules_for(tmp.path());
        let git = git_ignored(tmp.path(), &owned_rows);
        for (row, git_ignored) in owned_rows.iter().zip(git) {
            let ours = rules.is_ignored(row.path, row.is_dir);
            assert_eq!(
                ours,
                git_ignored,
                "fuzz {index} path {} dir {} rules {:?}",
                row.path,
                row.is_dir,
                files
                    .iter()
                    .map(|(name, bytes)| {
                        (name.clone(), String::from_utf8_lossy(bytes).into_owned())
                    })
                    .collect::<Vec<_>>()
            );
        }
    }
}

fn open_repo(dir: &Path) -> git2::Repository {
    let mut opts = git2::RepositoryInitOptions::new();
    opts.external_template(false);
    opts.initial_head("main");
    let repo = git2::Repository::init_opts(dir, &opts).expect("init");
    let mut config = repo.config().expect("config");
    config.set_str("user.name", "Tester").expect("name");
    config
        .set_str("user.email", "tester@example.com")
        .expect("email");
    let _ = config.set_bool("core.autocrlf", false);
    drop(config);
    repo
}

fn commit_all(repo: &git2::Repository, rels: &[&str]) {
    let mut index = repo.index().expect("index");
    for rel in rels {
        index.add_path(Path::new(rel)).expect(rel);
    }
    index.write().expect("index write");
    let tree = repo
        .find_tree(index.write_tree().expect("tree"))
        .expect("tree");
    let sig = git2::Signature::now("Tester", "tester@example.com").expect("sig");
    repo.commit(Some("HEAD"), &sig, &sig, "track", &tree, &[])
        .expect("commit");
}

#[test]
fn ignore_set_keeps_tracked_folders_and_git_mgr() {
    let tmp = tempfile::tempdir().expect("temp");
    let work = tmp.path().join("repo");
    std::fs::create_dir(&work).expect("repo");
    let repo = open_repo(&work);
    let excludes = tmp.path().join("global-ignore");
    std::fs::write(&excludes, "*.log\n").expect("global");
    repo.config()
        .expect("config")
        .set_str("core.excludesFile", excludes.to_str().expect("path"))
        .expect("excludes");
    std::fs::write(
        work.join(".gitignore"),
        "build/\n.hidden/\n.git-mgr/\n*.svg\n",
    )
    .expect("gitignore");
    std::fs::create_dir_all(work.join("build")).expect("build");
    std::fs::write(work.join("build").join("keep.txt"), "keep\n").expect("keep");
    std::fs::write(work.join("build").join("out"), "out\n").expect("out");
    std::fs::create_dir_all(work.join(".hidden")).expect("hidden");
    std::fs::write(work.join(".hidden").join("keep.txt"), "keep\n").expect("dot keep");
    std::fs::write(work.join(".hidden").join("out"), "out\n").expect("dot out");
    std::fs::write(work.join("notes.log"), "notes\n").expect("notes");
    std::fs::write(work.join("other.log"), "other\n").expect("other");
    std::fs::write(work.join("pic.svg"), "<svg/>\n").expect("svg");
    std::fs::create_dir_all(work.join(".git-mgr").join("data")).expect("mgr");
    std::fs::write(
        work.join(".git-mgr").join("data").join("icon.svg"),
        "<svg/>\n",
    )
    .expect("icon");
    commit_all(&repo, &["build/keep.txt", ".hidden/keep.txt", "notes.log"]);
    let first = IgnoreSet::from_repo(&repo);
    assert!(!first.is_dimmed("build", true));
    assert!(!first.is_dimmed("build/keep.txt", false));
    assert!(first.is_dimmed("build/out", false));
    assert!(!first.is_dimmed(".hidden", true));
    assert!(!first.is_dimmed(".hidden/keep.txt", false));
    assert!(first.is_dimmed(".hidden/out", false));
    assert!(!first.is_dimmed(".git-mgr", true));
    assert!(!first.is_dimmed(".git-mgr/data", true));
    assert!(!first.is_dimmed(".git-mgr/data/icon.svg", false));
    assert!(first.is_dimmed("pic.svg", false));
    assert!(!first.is_dimmed("notes.log", false));
    assert!(first.is_dimmed("other.log", false));
    assert!(first.is_dimmed("build/out", false), "memo keeps the dim");

    std::fs::write(work.join(".gitignore"), "# none\n").expect("clear rules");
    std::fs::write(&excludes, "# none\n").expect("clear global");
    let second = IgnoreSet::from_repo(&repo);
    assert!(second.gen > first.gen);
    assert!(!second.is_dimmed("build/out", false));
    assert!(!second.is_dimmed("other.log", false));
    assert!(!second.is_dimmed("pic.svg", false));
    assert!(!second.is_dimmed(".git-mgr/data/icon.svg", false));
}

#[test]
fn note_source_drops_one_gitignore_or_every_shared_rule() {
    let tmp = tempfile::tempdir().expect("temp");
    let work = tmp.path().join("repo");
    std::fs::create_dir(&work).expect("repo");
    let repo = open_repo(&work);
    let excludes = tmp.path().join("global-ignore");
    std::fs::write(&excludes, "from-global\n").expect("global");
    repo.config()
        .expect("config")
        .set_str("core.excludesFile", excludes.to_str().expect("path"))
        .expect("excludes");
    std::fs::create_dir_all(repo.path().join("info")).expect("info");
    std::fs::write(repo.path().join("info").join("exclude"), "from-info\n").expect("info");
    std::fs::write(work.join(".gitignore"), "from-root\n").expect("root");
    std::fs::create_dir(work.join("nested")).expect("nested");
    std::fs::write(work.join("nested").join(".gitignore"), "from-nest\n").expect("nest");
    let set = IgnoreSet::from_repo(&repo);
    assert!(set.is_dimmed("from-global", false));
    assert!(set.is_dimmed("from-info", false));
    assert!(set.is_dimmed("from-root", false));
    assert!(set.is_dimmed("nested/from-nest", false));

    std::fs::write(work.join("nested").join(".gitignore"), "# none\n").expect("clear nest");
    set.note_source(&repo, IgnoreSource::Gitignore("nested".to_string()), None);
    assert!(!set.is_dimmed("nested/from-nest", false));
    assert!(set.is_dimmed("from-root", false));
    assert!(set.is_dimmed("from-global", false));

    std::fs::write(&excludes, "# none\n").expect("clear global");
    std::fs::write(repo.path().join("info").join("exclude"), "# none\n").expect("clear info");
    repo.config()
        .expect("config")
        .set_bool("core.ignorecase", true)
        .expect("case");
    set.note_source(&repo, IgnoreSource::AllRules, None);
    assert!(!set.is_dimmed("from-global", false));
    assert!(!set.is_dimmed("from-info", false));
    assert!(set.is_dimmed("from-root", false));
    std::fs::write(work.join(".gitignore"), "From-Root\n").expect("case pattern");
    set.note_source(&repo, IgnoreSource::Gitignore(String::new()), None);
    assert!(set.is_dimmed("from-root", false));

    std::fs::create_dir(work.join("logs")).expect("logs");
    std::fs::write(work.join("logs").join("keep.txt"), "keep\n").expect("keep");
    std::fs::write(work.join(".gitignore"), "logs/\n").expect("logs rule");
    set.note_source(&repo, IgnoreSource::Gitignore(String::new()), None);
    assert!(set.is_dimmed("logs", true));
    let mut index = repo.index().expect("index");
    index.add_path(Path::new("logs/keep.txt")).expect("stage");
    index.write().expect("index");
    set.note_source(&repo, IgnoreSource::Index, None);
    assert!(!set.is_dimmed("logs", true));
    assert!(!set.is_dimmed("logs/keep.txt", false));
}
