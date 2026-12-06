//! Section and composer visibility, discard and stash copy, and one sync graph.
//! No widgets. The GitHub changes pane paints from these facts.

use crate::git::{self};

/// Space above Conflicts, Files Pending Commit, Unstaged, or Staged
/// when another of those sections is already showing.
pub(crate) const CHANGE_SECTION_GAP: i32 = 12;

/// Top margin for each section. Hidden sections stay at 0 and do not
/// count as a section that the next one follows.
#[must_use]
pub(crate) fn change_section_margins(visible: &[bool]) -> Vec<i32> {
    let mut out = Vec::with_capacity(visible.len());
    let mut seen = false;
    for &on in visible {
        let gap = seen && on;
        out.push(if gap { CHANGE_SECTION_GAP } else { 0 });
        if on {
            seen = true;
        }
    }
    out
}

/// Which GitHub file sections are on screen.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct ChangeSectionShows {
    pub unstaged: bool,
    pub staged: bool,
    pub pending: bool,
}

/// Conflicts replace Unstaged and Staged with one pending-file count.
#[must_use]
pub(crate) fn change_section_shows(
    conflicted: bool,
    unstaged: usize,
    staged: usize,
    pending: usize,
    commits_allowed: bool,
) -> ChangeSectionShows {
    if !commits_allowed {
        return ChangeSectionShows {
            unstaged: false,
            staged: false,
            pending: false,
        };
    }
    if conflicted {
        ChangeSectionShows {
            unstaged: false,
            staged: false,
            pending: pending > 0,
        }
    } else {
        ChangeSectionShows {
            unstaged: unstaged > 0,
            staged: staged > 0,
            pending: false,
        }
    }
}

/// The commit box stays on the GitHub tab whenever there is something to commit.
#[must_use]
pub(crate) fn composer_shows(
    on_github: bool,
    stash_open: bool,
    clean: bool,
    commits_allowed: bool,
) -> bool {
    on_github && !stash_open && !clean && commits_allowed
}

/// The GitHub work page is for commits and stashes. A linked clone keeps
/// added files out of that page.
#[must_use]
pub(crate) fn github_changes_show_work(
    clean: bool,
    conflicts: bool,
    stash_n: usize,
    commits_allowed: bool,
) -> bool {
    stash_n > 0 || conflicts || (!clean && commits_allowed)
}

/// Uncommitted mark on the GitHub tab. Linked clones cannot commit.
#[must_use]
pub(crate) fn github_uncommitted_mark(clean: bool, commits_allowed: bool) -> bool {
    !clean && commits_allowed
}

/// Subject, comment, and Commit accept input only after conflicts are gone.
#[must_use]
pub(crate) fn composer_inputs_enabled(conflicted: bool) -> bool {
    !conflicted
}

/// Ahead, behind, and catalog need from one stored `ls-remote` result.
///
/// Repository Center and Repository Management both use this so the primary
/// label and the pull count stay the same.
#[must_use]
pub(crate) fn github_sync_graph(
    facts: Option<git::CatalogSyncFacts>,
    local_ahead: usize,
    local_behind: usize,
) -> (usize, usize, Option<git::CatalogUpdateNeed>) {
    let Some(facts) = facts else {
        return (local_ahead, local_behind, None);
    };
    if facts.counts_known {
        let need = if facts.behind > 0 {
            Some(git::CatalogUpdateNeed::Pull)
        } else {
            Some(git::CatalogUpdateNeed::Current)
        };
        (local_ahead, facts.behind, need)
    } else {
        (local_ahead, local_behind, Some(facts.need))
    }
}

/// GitHub-tab discard is not the Files editor buffer Discard.
#[must_use]
pub(crate) fn discard_unstaged_heading(untracked: bool) -> &'static str {
    if untracked {
        "Delete untracked file?"
    } else {
        "Discard unstaged changes?"
    }
}

#[must_use]
pub(crate) fn discard_unstaged_tooltip(kind: git::StatusKind) -> &'static str {
    if kind == git::StatusKind::Untracked {
        "Delete untracked file"
    } else {
        "Discard unstaged changes"
    }
}

#[must_use]
pub(crate) fn discard_unstaged_body(path: &str, untracked: bool) -> String {
    if untracked {
        format!("This permanently deletes {path}. It has never been saved in a commit.")
    } else {
        format!(
            "This restores {path} to its last saved state. Unsaved edits in this file will be lost."
        )
    }
}

#[must_use]
pub(crate) fn discard_all_heading() -> &'static str {
    "Discard all unstaged changes?"
}

#[must_use]
pub(crate) fn discard_all_body() -> &'static str {
    "This restores every unstaged file to its last saved state and permanently deletes untracked files. Staged files stay."
}

#[cfg(test)]
#[must_use]
pub(crate) fn stash_pop_heading() -> &'static str {
    "Unstash these files?"
}

#[must_use]
pub(crate) fn stash_drop_heading() -> &'static str {
    "Delete this file?"
}

#[cfg(test)]
#[must_use]
pub(crate) fn stash_pop_body() -> &'static str {
    "This puts the stashed files back in the working tree."
}

#[must_use]
pub(crate) fn stash_file_conflict_question() -> &'static str {
    "Which file to keep?"
}

#[must_use]
pub(crate) fn stash_batch_conflict_question() -> &'static str {
    "Which files to keep?"
}

#[must_use]
pub(crate) fn format_stash_file_size(bytes: u64) -> String {
    const KIB: f64 = 1024.0;
    const MIB: f64 = 1024.0 * 1024.0;
    if bytes < 1024 {
        format!("{bytes} B")
    } else if (bytes as f64) < MIB {
        format!("{:.1} KB", bytes as f64 / KIB)
    } else {
        format!("{:.1} MB", bytes as f64 / MIB)
    }
}

#[cfg(test)]
#[must_use]
pub(crate) fn stash_drop_body() -> &'static str {
    "This removes that file from Stashed files. Other files stay. This cannot be undone from Git Manager."
}

#[must_use]
pub(crate) fn stash_drop_path_body(path: &str) -> String {
    format!(
        "This removes {path} from Stashed files. Other files stay. This cannot be undone from Git Manager."
    )
}

#[cfg(test)]
#[must_use]
pub(crate) fn unstash_all_heading() -> &'static str {
    "Unstash all saved files?"
}

#[cfg(test)]
#[must_use]
pub(crate) fn unstash_all_body() -> &'static str {
    "Every stashed file is written back. If a file already exists with different content, the newest copy is kept."
}

#[cfg(test)]
mod tests {
    use super::{
        change_section_margins, change_section_shows, composer_inputs_enabled, composer_shows,
        discard_all_body, discard_all_heading, discard_unstaged_body, discard_unstaged_heading,
        discard_unstaged_tooltip, format_stash_file_size, github_changes_show_work,
        github_sync_graph, github_uncommitted_mark, stash_batch_conflict_question, stash_drop_body,
        stash_drop_heading, stash_drop_path_body, stash_file_conflict_question, stash_pop_body,
        stash_pop_heading, unstash_all_body, unstash_all_heading, ChangeSectionShows,
        CHANGE_SECTION_GAP,
    };
    use crate::git::{self};

    #[test]
    fn sync_graph_keeps_local_counts_without_facts() {
        assert_eq!(github_sync_graph(None, 2, 0), (2, 0, None));
        assert_eq!(
            github_sync_graph(
                Some(git::CatalogSyncFacts {
                    need: git::CatalogUpdateNeed::Fetch,
                    ahead: 0,
                    behind: 4,
                    counts_known: true,
                }),
                1,
                0,
            ),
            (1, 4, Some(git::CatalogUpdateNeed::Pull))
        );
    }

    #[test]
    fn composer_and_sections_follow_conflicts() {
        assert!(composer_shows(true, false, false, true));
        assert!(!composer_shows(true, false, true, true));
        assert!(!composer_shows(true, true, false, true));
        assert!(!composer_shows(false, false, false, true));
        assert!(!composer_inputs_enabled(true));
        assert!(composer_inputs_enabled(false));
        assert_eq!(
            change_section_margins(&[true, false, true, true]),
            vec![0, 0, CHANGE_SECTION_GAP, CHANGE_SECTION_GAP]
        );
        assert_eq!(
            change_section_shows(true, 2, 2, 3, true),
            ChangeSectionShows {
                unstaged: false,
                staged: false,
                pending: true,
            }
        );
        assert_eq!(
            change_section_shows(false, 1, 0, 1, true),
            ChangeSectionShows {
                unstaged: true,
                staged: false,
                pending: false,
            }
        );
    }

    #[test]
    fn linked_clone_hides_commit_items() {
        assert_eq!(
            change_section_shows(false, 1, 1, 1, false),
            ChangeSectionShows {
                unstaged: false,
                staged: false,
                pending: false,
            }
        );
        assert_eq!(
            change_section_shows(true, 2, 0, 2, false),
            ChangeSectionShows {
                unstaged: false,
                staged: false,
                pending: false,
            }
        );
        assert!(!composer_shows(true, false, false, false));
        assert!(!github_changes_show_work(false, false, 0, false));
        assert!(github_changes_show_work(false, true, 0, false));
        assert!(github_changes_show_work(true, false, 1, false));
        assert!(!github_uncommitted_mark(false, false));
        assert!(github_uncommitted_mark(false, true));
    }

    #[test]
    fn discard_and_stash_copy_names_the_path() {
        assert_eq!(discard_unstaged_heading(false), "Discard unstaged changes?");
        assert_eq!(discard_unstaged_heading(true), "Delete untracked file?");
        assert_eq!(
            discard_unstaged_tooltip(git::StatusKind::Modified),
            "Discard unstaged changes"
        );
        assert_eq!(
            discard_unstaged_tooltip(git::StatusKind::Untracked),
            "Delete untracked file"
        );
        assert!(discard_unstaged_body("note.txt", false).contains("note.txt"));
        assert!(discard_unstaged_body("extra.txt", true).contains("permanently deletes"));
        assert_eq!(discard_all_heading(), "Discard all unstaged changes?");
        assert!(discard_all_body().contains("Staged files stay"));
        assert_eq!(stash_pop_heading(), "Unstash these files?");
        assert_eq!(stash_drop_heading(), "Delete this file?");
        assert!(stash_pop_body().contains("working tree"));
        assert_eq!(unstash_all_heading(), "Unstash all saved files?");
        assert!(unstash_all_body().contains("Every stashed file"));
        assert!(stash_drop_path_body("note.txt").contains("note.txt"));
        assert_eq!(stash_file_conflict_question(), "Which file to keep?");
        assert_eq!(stash_batch_conflict_question(), "Which files to keep?");
        assert_eq!(format_stash_file_size(512), "512 B");
        assert!(format_stash_file_size(2048).contains("KB"));
        assert!(stash_drop_body().contains("cannot be undone"));
    }
}
