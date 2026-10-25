use std::path::{Path, PathBuf};

use super::{
    classify_target, duo_click, duo_scrolls_this_half, file_address, heading_fields,
    leaves_repository, link_at, link_write, markdown_image, markdown_link, plan_click, repo_link,
    web_link, ClickPlan, DuoClick,
};

#[test]
fn link_at_reads_a_text_link_and_skips_a_picture() {
    let text = "See [Docs](./a.md) now";
    let inside = text.find("Docs").expect("label");
    let span = link_at(text, inside).expect("text link");
    assert_eq!(span.label, "Docs");
    assert_eq!(span.target, "./a.md");
    assert!(
        link_at(text, 0).is_none(),
        "the caret before the link is not inside it"
    );
    let end = text.find("now").expect("after");
    assert!(
        link_at(text, end).is_none(),
        "the caret after the link is not inside it"
    );
    let picture = "See ![Pic](./a.png) now";
    let pic = picture.find("Pic").expect("picture");
    assert!(
        link_at(picture, pic).is_none(),
        "a picture link is not a text link"
    );
}

#[test]
fn readme_from_a_nested_note_is_a_relative_link() {
    let link = repo_link(
        Path::new("/home/ada/repo"),
        Path::new("docs/research/note.md"),
        Path::new("README.md"),
    )
    .expect("the repository README is inside");
    assert_eq!(link, "../../README.md");
    assert!(link.contains('/'), "{link}");
    assert!(!link.contains("home"), "{link}");
    assert!(!link.contains('~'), "{link}");
    assert!(!link.contains('\\'), "{link}");
}

#[test]
fn a_target_outside_the_repository_is_none() {
    let link = repo_link(
        Path::new("/home/ada/repo"),
        Path::new("docs/research/note.md"),
        Path::new("/tmp/other.md"),
    );
    assert!(link.is_none());
}

#[test]
fn markdown_image_keeps_a_relative_target_and_refuses_a_machine_path() {
    assert_eq!(
        markdown_image("Shore", "pics/shore.png"),
        "![Shore](pics/shore.png)"
    );
    assert_eq!(
        markdown_image("Shore", "../img/shore.png"),
        "![Shore](../img/shore.png)"
    );
    assert_eq!(
        markdown_image("My Photo", "pics/my photo.png"),
        "![My Photo](<pics/my photo.png>)"
    );
    assert!(markdown_image("Shore", "/home/ada/shore.png").is_empty());
    assert!(markdown_image("Shore", "~/shore.png").is_empty());
    assert!(markdown_image("Shore", r"C:\shore.png").is_empty());
    assert!(markdown_image("Shore", "pics\\shore.png").is_empty());
    let relative = markdown_image("Shore", "pics/shore.png");
    assert!(relative.contains('/'), "{relative}");
    assert!(!relative.contains('\\'), "{relative}");
    assert!(!relative.contains("home"), "{relative}");
}

fn function_body<'a>(src: &'a str, name: &str) -> Option<&'a str> {
    let at = src.find(name)?;
    let rest = &src[at..];
    let end = rest.find("\nfn ").unwrap_or(rest.len());
    Some(&rest[..end])
}

#[test]
fn link_helper_blank_heading_and_file_fill() {
    assert_eq!(markdown_link("link", "path"), "[link](path)");
    let heading = heading_fields("Hello World", "hello-world");
    assert_eq!(heading.display, "Hello World");
    assert_eq!(heading.address, "#hello-world");
    assert_eq!(
        link_write(&heading.display, &heading.address, None, None).as_deref(),
        Some("[Hello World](#hello-world)")
    );
    let links = include_str!("links.rs");
    let write = function_body(links, "fn link_write").expect("link_write");
    assert!(write.contains("in_file_link"));
    assert!(write.contains("markdown_link"));
    assert!(
        !write.contains("format!(\"["),
        "link text must come from the existing helpers"
    );

    let display = "Keep me".to_string();
    let root = Path::new("/home/ada/repo");
    let from = Path::new("docs/note.md");
    let rel = file_address(root, from, Path::new("/home/ada/repo/README.md")).expect("inside");
    assert_eq!(rel, "../README.md");
    assert!(rel.contains('/'));
    assert!(!rel.contains("home"), "{rel}");
    assert_eq!(
        display, "Keep me",
        "a file choice does not change display text"
    );
    let written = link_write(&display, &rel, Some(root), Some(from)).expect("relative");
    assert_eq!(written, "[Keep me](../README.md)");
    assert!(!written.contains("/home"), "{written}");
    assert!(file_address(root, from, Path::new("/tmp/outside.md")).is_none());
    assert!(file_address(root, from, Path::new("/home/ada/note.md")).is_none());
    assert!(file_address(root, from, Path::new("~/note.md")).is_none());
    assert!(file_address(root, from, Path::new(r"C:\note.md")).is_none());
    assert!(link_write("Keep me", "", Some(root), Some(from)).is_none());
    assert!(link_write("Keep me", "/home/ada/note.md", Some(root), Some(from)).is_none());
    assert!(link_write("Keep me", "~/note.md", Some(root), Some(from)).is_none());
    assert!(link_write("Keep me", r"C:\note.md", Some(root), Some(from)).is_none());
    assert!(link_write("Keep me", "../../outside.md", Some(root), Some(from)).is_none());

    let helper = include_str!("../host/linux/common/markdown/helper.rs");
    let panel_src = include_str!("../host/linux/common/markdown/link_panel.rs");
    assert!(
        helper.contains("\"Insert Blank\"") && helper.contains("\"Link Helper\""),
        "the Link button does not open a dropdown"
    );
    let blank = function_body(helper, "fn insert_blank_link");
    assert!(
        blank.is_some_and(|body| {
            body.contains("markdown_link(\"link\", \"path\")") && body.contains("insert_user_text")
        }),
        "Insert Blank is not [link](path) as one undo step"
    );
    let open = function_body(helper, "fn open_link_dropdown");
    assert!(
        open.is_some_and(|body| {
            !body.contains("slug_for_heading") && !body.contains("insert_user_text")
        }),
        "Link still inserts a heading from the caret"
    );
    assert!(
        panel_src.contains("\"display text\"") && panel_src.contains("\"hyperlink address\""),
        "the helper fields are missing"
    );
    let heading_fill = function_body(panel_src, "fn fill_link_heading");
    assert!(
        heading_fill.is_some_and(|body| {
            body.contains("heading_fields")
                && body.contains("display.set_text")
                && body.contains("address.set_text")
        }),
        "a heading choice does not fill both fields"
    );
    let choose = function_body(panel_src, "fn choose_link_heading");
    assert!(
        choose.is_some_and(|body| {
            body.contains("slug_for_heading") && body.contains("fill_link_heading")
        }),
        "a heading choice does not use the #slug"
    );
    let file = function_body(panel_src, "fn fill_link_file");
    assert!(
        file.is_some_and(|body| {
            body.contains("file_address")
                && body.contains("address.set_text")
                && !body.contains("display")
        }),
        "a file choice must fill the address and leave display text"
    );
    let keys = function_body(panel_src, "fn bind_link_panel_keys");
    assert!(
        keys.is_some_and(|body| {
            let escape = body.find("Key::Escape");
            let commit = body.find("commit_link_panel");
            match (escape, commit) {
                (Some(escape_at), Some(commit_at)) => {
                    escape_at < commit_at
                        && body[escape_at..commit_at].contains("dismiss_link_panel")
                        && body[escape_at..commit_at].contains("return")
                }
                _ => false,
            }
        }),
        "Escape must discard the helper without writing"
    );
    let commit = function_body(panel_src, "fn commit_link_panel");
    assert!(
        commit.is_some_and(|body| body.contains("link_write") && body.contains("insert_user_text")),
        "Insert does not use the link helpers"
    );
    let place = function_body(panel_src, "fn point_link_panel");
    assert!(
        place.is_some_and(|body| {
            body.contains("PositionType::Top") && body.contains("PositionType::Bottom")
        }),
        "the panel does not prefer above the caret"
    );
    assert!(
        function_body(panel_src, "fn bind_link_handle")
            .is_some_and(|body| body.contains("GestureDrag")),
        "the panel handle does not move the caret"
    );
}

#[test]
fn web_link_is_only_the_markdown_text() {
    assert_eq!(
        web_link("Docs", "https://md.invalid/a"),
        "[Docs](https://md.invalid/a)"
    );
}

#[test]
fn javascript_is_copy_only() {
    let class = classify_target("javascript:alert(1)", true);
    assert!(class.copy_only);
    assert!(!class.may_open);
    assert!(!class.open_in_editor);
}

#[test]
fn https_has_an_open_flag_and_does_not_perform_io() {
    let class = classify_target("https://md.invalid/a", false);
    assert!(class.may_open);
    assert!(!class.copy_only);
    let plan = plan_click(
        "https://md.invalid/a",
        Some(Path::new("/home/ada/repo")),
        Some(Path::new("docs/research/note.md")),
        |_| panic!("https must not stat a directory"),
        |_| panic!("https must not stat a file"),
    );
    assert!(matches!(
        plan,
        ClickPlan::Review {
            executable: false,
            editor_rel: None,
            ..
        }
    ));
}

#[test]
fn plain_click_stays_in_this_half_and_ctrl_click_of_a_markdown_file_uses_the_other() {
    let root = Path::new("/home/ada/repo");
    let from = Path::new("docs/a.md");
    let href = "other.md";
    let plain = duo_click(false, href, Some(root), Some(from), |_| false, |_| false);
    assert_eq!(
        plain,
        DuoClick::Stay,
        "a plain click does not choose the other half"
    );
    let ctrl = duo_click(true, href, Some(root), Some(from), |_| false, |_| false);
    assert_eq!(
        ctrl,
        DuoClick::Other {
            rel: PathBuf::from("docs/other.md"),
            slug: None,
        },
        "a ctrl click of an in-repository markdown file chooses the other half"
    );
    let web = duo_click(
        true,
        "https://md.invalid/a",
        Some(root),
        Some(from),
        |_| panic!("a website must not stat a directory"),
        |_| panic!("a website must not stat a file"),
    );
    assert_eq!(web, DuoClick::Stay, "a website stays on this half");
    let folder = duo_click(
        true,
        "pics",
        Some(root),
        Some(from),
        |path| path.ends_with("pics"),
        |_| false,
    );
    assert_eq!(folder, DuoClick::Stay, "a folder stays on this half");
    let heading = duo_click(true, "#Notes", Some(root), Some(from), |_| false, |_| false);
    assert_eq!(
        heading,
        DuoClick::ScrollThis("Notes".to_string()),
        "a same-file heading is a scroll of this half and not an open of the other half"
    );
    assert!(
        duo_scrolls_this_half(from, from),
        "a same-file heading is a scroll of this half and not an open of the other half"
    );
    assert!(!duo_scrolls_this_half(from, Path::new("docs/other.md")));
    let headed = duo_click(
        true,
        "other.md#Notes",
        Some(root),
        Some(from),
        |_| false,
        |_| false,
    );
    assert_eq!(
        headed,
        DuoClick::Other {
            rel: PathBuf::from("docs/other.md"),
            slug: Some("Notes".to_string()),
        },
        "another file opens in the other half and keeps the heading"
    );
}

#[test]
fn a_parent_climb_out_of_the_repository_is_refused() {
    assert!(leaves_repository(
        Path::new("/home/ada/repo"),
        Path::new("docs/research/note.md"),
        "../../../../etc/passwd",
    ));
    assert!(!leaves_repository(
        Path::new("/home/ada/repo"),
        Path::new("docs/research/note.md"),
        "../../README.md",
    ));
}
