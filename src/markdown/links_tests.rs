use std::path::Path;

use super::{
    classify_target, leaves_repository, markdown_image, plan_click, repo_link, web_link, ClickPlan,
};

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
