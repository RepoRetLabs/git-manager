use std::fs;

use super::*;
use crate::markdown::syntax::{parse_markdown, MdBlock, MdInline};

#[test]
fn t1_is_markdown_path() {
    assert!(is_markdown_path(Path::new("README.md")));
    assert!(is_markdown_path(Path::new("docs/a.markdown")));
    assert!(is_markdown_path(Path::new("note.mdown")));
    assert!(is_markdown_path(Path::new("ReadMe.MD")));
    assert!(!is_markdown_path(Path::new("src/main.rs")));
    assert!(!is_markdown_path(Path::new("notes.txt")));
    assert!(!is_markdown_path(Path::new("app.mdx")));
    assert!(!is_markdown_path(Path::new("LICENSE")));
}

#[test]
fn t7_sanitize_keeps_script_link_drops_data_and_empty() {
    assert_eq!(
        sanitize_md_ref("javascript:alert(1)"),
        Some("javascript:alert(1)")
    );
    assert_eq!(sanitize_md_ref("JAVASCRIPT:foo"), Some("JAVASCRIPT:foo"));
    assert!(sanitize_md_ref("data:text/html,x").is_none());
    assert!(sanitize_md_ref("").is_none());
    assert!(sanitize_md_ref("   ").is_none());
    assert_eq!(sanitize_md_ref("./a.png"), Some("./a.png"));
    let blocks =
        parse_markdown("[x](javascript:alert(1)) ![y](data:image/png,aa) ![ok](./a.png)\n");
    let MdBlock::Paragraph(children) = &blocks[0] else {
        panic!("paragraph");
    };
    assert!(children.iter().any(|n| matches!(
        n,
        MdInline::Link { href, .. } if href == "javascript:alert(1)"
    )));
    assert!(!children
        .iter()
        .any(|n| matches!(n, MdInline::Text(t) if t == "x")));
    assert!(!children
        .iter()
        .any(|n| matches!(n, MdInline::Image { src, .. } if src.starts_with("data:"))));
    assert!(children
        .iter()
        .any(|n| matches!(n, MdInline::Image { src, .. } if src == "./a.png")));
    assert!(sanitize_md_ref("blob:foo").is_none());
    assert!(sanitize_md_ref("vbscript:x").is_none());
}

#[test]
fn t36_titled_image_keeps_dest_without_title() {
    let blocks = parse_markdown("![Sample](./IMAGE_1.jpg \"Sample diagram\")\n");
    let MdBlock::Paragraph(children) = &blocks[0] else {
        panic!("paragraph");
    };
    assert!(children.iter().any(|n| matches!(
        n,
        MdInline::Image { src, alt } if src == "./IMAGE_1.jpg" && alt == "Sample"
    )));
    assert!(!children.iter().any(|n| matches!(
        n,
        MdInline::Image { src, .. } if src.contains("Sample diagram") || src.contains('"')
    )));
    assert_eq!(
        strip_md_image_title("./IMAGE_1.jpg \"Sample diagram\""),
        "./IMAGE_1.jpg"
    );
    assert_eq!(strip_md_image_title("./IMAGE_1.jpg"), "./IMAGE_1.jpg");
    assert_eq!(
        strip_md_image_title("./foo bar.jpg \"title\""),
        "./foo bar.jpg \"title\"",
        "title strip must not mint a different whitespace path"
    );

    let tmp = tempfile::tempdir().expect("tmp");
    fs::write(tmp.path().join("note.md"), "#\n").expect("md");
    fs::write(tmp.path().join("IMAGE_1.jpg"), b"jpg").expect("jpg");
    let decoy = tmp.path().join("IMAGE_1.jpg \"Sample diagram\"");
    fs::write(&decoy, b"decoy").expect("decoy");
    let parsed = children
        .iter()
        .find_map(|n| match n {
            MdInline::Image { src, .. } => Some(src.as_str()),
            _ => None,
        })
        .expect("image");
    let abs = resolve_md_image(tmp.path(), Path::new("note.md"), parsed).expect("resolve dest");
    assert!(abs.ends_with("IMAGE_1.jpg"));
    assert!(!abs.as_os_str().to_string_lossy().contains("Sample diagram"));
    let dirty = resolve_md_image(
        tmp.path(),
        Path::new("note.md"),
        "./IMAGE_1.jpg \"Sample diagram\"",
    )
    .expect("strip title then jail");
    assert_eq!(dirty, abs);
    assert_ne!(dirty, decoy);
    assert!(resolve_md_image(tmp.path(), Path::new("note.md"), "http://ex/a.png").is_none());
    assert!(resolve_md_image(tmp.path(), Path::new("note.md"), "data:image/png,aa").is_none());
    assert!(resolve_md_image(tmp.path(), Path::new("note.md"), "javascript:x").is_none());
}

#[test]
fn t36_classify_fragment_and_external_links() {
    assert_eq!(
        classify_md_link("#Hello-World", None, None),
        MdLinkTarget::Fragment("Hello-World".into())
    );
    assert_eq!(
        classify_md_link("#foo%20bar", None, None),
        MdLinkTarget::Fragment("foo bar".into())
    );
    assert!(matches!(
        classify_md_link("https://example.com/a", None, None),
        MdLinkTarget::External(uri) if uri == "https://example.com/a"
    ));
    assert!(matches!(
        classify_md_link("mailto:a@b.c", None, None),
        MdLinkTarget::External(_)
    ));
    assert_eq!(
        classify_md_link("file:///etc/passwd", None, None),
        MdLinkTarget::Deny
    );
    assert_eq!(
        classify_md_link("javascript:alert(1)", None, None),
        MdLinkTarget::Deny
    );
    let blocks = parse_markdown("[here](#intro)\n");
    let MdBlock::Paragraph(children) = &blocks[0] else {
        panic!("paragraph");
    };
    assert!(children
        .iter()
        .any(|n| matches!(n, MdInline::Link { href, .. } if href == "#intro")));
}

#[test]
fn t37_resolve_md_file_jails_relative_and_dotdot() {
    let tmp = tempfile::tempdir().expect("tmp");
    std::fs::create_dir_all(tmp.path().join("docs")).expect("docs");
    std::fs::write(tmp.path().join("README.md"), "root").expect("readme");
    std::fs::write(tmp.path().join("docs/a.md"), "a").expect("a");
    std::fs::write(tmp.path().join("docs/b.md"), "b").expect("b");
    assert_eq!(
        resolve_md_file(tmp.path(), Path::new("docs/a.md"), "b.md").as_deref(),
        Some(Path::new("docs/b.md"))
    );
    assert_eq!(
        resolve_md_file(tmp.path(), Path::new("docs/a.md"), "../README.md").as_deref(),
        Some(Path::new("README.md"))
    );
    assert_eq!(
        resolve_md_file(tmp.path(), Path::new("docs/a.md"), "/README.md").as_deref(),
        Some(Path::new("README.md"))
    );
    assert!(resolve_md_file(tmp.path(), Path::new("docs/a.md"), "../../etc/passwd").is_none());
    assert!(resolve_md_file(tmp.path(), Path::new("docs/a.md"), ".git/config").is_none());
    assert_eq!(
        classify_md_link(
            "../README.md#Hello",
            Some(tmp.path()),
            Some(Path::new("docs/a.md"))
        ),
        MdLinkTarget::Worktree {
            rel: PathBuf::from("README.md"),
            fragment: Some("Hello".into()),
        }
    );
    assert_eq!(
        classify_md_link("#intro", Some(tmp.path()), Some(Path::new("docs/a.md"))),
        MdLinkTarget::Fragment("intro".into())
    );
}

#[test]
fn t18_relative_image_jails_from_file_dir() {
    let tmp = tempfile::tempdir().expect("tmp");
    fs::create_dir_all(tmp.path().join("docs")).expect("docs");
    fs::write(tmp.path().join("docs/note.md"), "#\n").expect("md");
    fs::write(tmp.path().join("docs/pic.png"), b"png").expect("png");
    let abs =
        resolve_md_image(tmp.path(), Path::new("docs/note.md"), "./pic.png").expect("relative");
    assert!(abs.ends_with("pic.png"));
    assert!(abs.starts_with(tmp.path()));
    let also = resolve_md_image(tmp.path(), Path::new("docs/note.md"), "pic.png");
    assert!(also.is_some());
}

#[test]
fn t19_image_src_dotdot_absolute_git_http_omitted() {
    let tmp = tempfile::tempdir().expect("tmp");
    fs::create_dir_all(tmp.path().join("docs")).expect("docs");
    fs::create_dir_all(tmp.path().join(".git")).expect("git");
    fs::write(tmp.path().join("docs/note.md"), "#\n").expect("md");
    fs::write(tmp.path().join("root.png"), b"png").expect("root");
    fs::write(tmp.path().join(".git/x.png"), b"png").expect("gitpng");
    fs::write(tmp.path().join("docs/pic.png"), b"png").expect("pic");
    let in_tree =
        resolve_md_image(tmp.path(), Path::new("docs/note.md"), "../root.png").expect("in-tree ..");
    assert!(in_tree.ends_with("root.png"));
    let rooted =
        resolve_md_image(tmp.path(), Path::new("docs/note.md"), "/root.png").expect("worktree /");
    assert!(rooted.ends_with("root.png"));
    assert!(resolve_md_image(tmp.path(), Path::new("docs/note.md"), "/tmp/x.png").is_none());
    assert!(resolve_md_image(tmp.path(), Path::new("docs/note.md"), ".git/x.png").is_none());
    assert!(resolve_md_image(tmp.path(), Path::new("docs/note.md"), "http://ex/a.png").is_none());
    assert!(resolve_md_image(tmp.path(), Path::new("docs/note.md"), "https://ex/a.png").is_none());
    assert!(resolve_md_image(tmp.path(), Path::new("docs/note.md"), "../../escape.png").is_none());
}

#[test]
fn image_outside_the_repo_is_refused() {
    let tmp = tempfile::tempdir().expect("tmp");
    let repo = tmp.path().join("repo");
    fs::create_dir(&repo).expect("repo");
    fs::write(repo.join("note.md"), b"#\n").expect("note");
    let outside = tmp.path().join("outside.png");
    fs::write(&outside, b"png").expect("outside");
    assert!(resolve_md_image(&repo, Path::new("note.md"), "../outside.png").is_none());
    assert!(crate::preview::safety::jail_preview_src(&repo, "../outside.png").is_err());
    let abs = outside.to_str().expect("utf8 path");
    assert!(resolve_md_image(&repo, Path::new("note.md"), abs).is_none());
    assert!(crate::preview::safety::jail_preview_src(&repo, abs).is_err());
}

#[test]
fn remote_image_address_is_not_a_local_file() {
    let mut src = String::from("https");
    src.push_str("://");
    src.push_str("md.invalid/a.png");
    assert!(remote_md_image(&src));
    assert!(!remote_md_image("pic.png"));
    assert!(resolve_md_image(Path::new("repo"), Path::new("note.md"), &src).is_none());
    const EDITOR: &str = concat!(
        include_str!("../host/linux/common/worktree/editor.rs"),
        include_str!("../host/linux/common/markdown/preview.rs"),
        include_str!("../host/linux/common/markdown/split.rs"),
        include_str!("../worktree/policy.rs"),
    );
    let start = EDITOR.find("fn md_inlines_widget").expect("inlines");
    let body = &EDITOR[start..EDITOR.find("struct MdCodeColors").expect("colors")];
    assert!(body.contains("resolve_md_image"));
    assert!(body.contains("md_image_picture"));
    assert!(body.contains("Picture"));
    assert!(!body.contains("Picture::for_filename"));
}

#[test]
fn dotdot_climb_to_in_repo_picture_resolves_and_outside_climb_is_refused() {
    let tmp = tempfile::tempdir().expect("tmp");
    let repo = tmp.path().join("repo");
    fs::create_dir_all(repo.join("docs/research")).expect("dirs");
    fs::write(
        repo.join("docs/note.md"),
        "![Screenshot](../../Screenshot.png)\n",
    )
    .expect("md");
    fs::write(
        repo.join("docs/research/note.md"),
        "![Screenshot](../../Screenshot.png)\n",
    )
    .expect("deep md");
    fs::write(repo.join("Screenshot.png"), b"png").expect("root png");
    fs::write(tmp.path().join("outside.png"), b"png").expect("outside png");

    let climbed = resolve_md_image(&repo, Path::new("docs/note.md"), "../../Screenshot.png")
        .expect("in-repo ../../Screenshot.png from docs/note.md");
    assert!(climbed.ends_with("Screenshot.png"));
    assert!(climbed.starts_with(&repo));

    let abs_from = resolve_md_image(
        &repo,
        &repo.join("docs/research/note.md"),
        "../../Screenshot.png",
    )
    .expect("in-repo ../../Screenshot.png with absolute in-repo file_rel");
    assert!(abs_from.ends_with("Screenshot.png"));

    fs::remove_file(repo.join("Screenshot.png")).expect("remove root png");
    fs::write(repo.join("docs/Screenshot.png"), b"png").expect("docs png");
    let docs_climbed = resolve_md_image(
        &repo,
        Path::new("docs/research/note.md"),
        "../../Screenshot.png",
    )
    .expect("in-repo docs/Screenshot.png from docs/research/note.md");
    assert!(docs_climbed.ends_with("docs/Screenshot.png"));

    assert!(resolve_md_image(&repo, Path::new("docs/note.md"), "../../outside.png").is_none());
    assert!(resolve_md_image(&repo, Path::new("docs/note.md"), "../../escape.png").is_none());
    assert!(resolve_md_image(&repo, Path::new("note.md"), "../outside.png").is_none());
}
