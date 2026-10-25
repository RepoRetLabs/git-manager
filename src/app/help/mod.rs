//! Repository-icon template. **Icon info** fills it and writes `.git-mgr/data/README.md`.

/// User-facing repository icon how-to, including its YAML header.
const REPOSITORY_ICON_HELP: &str = include_str!("repository_icon.md");

/// Body after the YAML header. This is what the preview paints.
#[must_use]
pub(crate) fn repository_icon_help_body() -> &'static str {
    help_after_frontmatter(REPOSITORY_ICON_HELP)
}

fn help_after_frontmatter(raw: &str) -> &str {
    let Some(rest) = raw.strip_prefix("---\n") else {
        return raw;
    };
    let Some(end) = rest.find("\n---\n") else {
        return raw;
    };
    rest[end + 5..].trim_start_matches(['\n', '\r'])
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn repository_icon_help_is_embedded_and_preview_only() {
        const SRC: &str = include_str!("mod.rs");
        assert!(SRC.contains("include_str!(\"repository_icon.md\")"));
        let body = repository_icon_help_body();
        assert!(body.starts_with("# Repository icon"));
        assert!(body.contains(".git-mgr/data/icon.svg"));
        assert!(body.contains("write only that SVG to .git-mgr/data/icon.svg"));
        assert!(body.contains("{{REPO_NAME}}"));
        assert!(body.contains("{{REPO_PURPOSE}}"));
        let fields = crate::worktree::data::RepoIconReadmeFields {
            name: "git-manager",
            workdir: "/tmp/git-manager",
            icon_path: "/tmp/git-manager/.git-mgr/data/icon.svg",
            slug: None,
            purpose: "widgets",
        };
        let readme = crate::worktree::data::render_repo_icon_readme(body, &fields);
        let prompt = crate::worktree::data::repo_icon_gen_prompt(body, &fields).expect("prompt");
        let fence = crate::worktree::data::repo_icon_prompt_fence(&readme).expect("fence");
        assert!(fence.contains(&prompt));
        assert!(readme.contains(&prompt));
        assert!(prompt.starts_with("You design the mark for git-manager."));
        assert!(prompt.contains("means widgets at 16px"));
        assert!(!prompt.contains('`'));
        assert!(!prompt.contains("{{"));
        assert!(!prompt.contains("GTK"));
        assert!(!prompt.contains("dark"));
        assert!(body.contains("Local / Pull"));
        assert!(!body.contains("status:"));
        assert!(!body.contains("include_str!"));
        const EDITOR: &str = include_str!("../../host/linux/common/worktree/editor.rs");
        let start = EDITOR
            .find("pub(crate) fn show_repository_icon_help")
            .expect("show");
        let show = &EDITOR[start..start + 2400];
        assert!(show.contains("fill_markdown_preview"));
        assert!(show.contains("embedded_help.set(true)"));
        assert!(show.contains("current_rel.borrow_mut().take()"));
        assert!(!show.contains("write_file"));
        assert!(!show.contains("load_file_buffer"));
    }
}
