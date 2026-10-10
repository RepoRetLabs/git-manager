//! Show a repository or an archive in the file manager.
//!
//! Both use the parent folder. The card's Local Folder link opens the folder itself.

use std::path::Path;

use gtk::gio;
use gtk::glib::clone;
use gtk::prelude::*;

use super::session::HistoryReload;

/// Label once the repository name is known.
#[must_use]
pub(crate) fn show_in_files_label(name: &str) -> String {
    format!("Show {name} in Files")
}

/// Reveal `path` in its parent folder. A failure names the file manager error.
pub(crate) fn show_path_in_files(reload: &HistoryReload, path: &Path) {
    let launcher = gtk::FileLauncher::new(Some(&gio::File::for_path(path)));
    let parent = super::actions::overlay_window(&reload.overlay);
    launcher.open_containing_folder(
        parent.as_ref(),
        gio::Cancellable::NONE,
        clone!(
            #[strong]
            reload,
            move |result| {
                if let Err(err) = result {
                    reload
                        .overlay
                        .add_toast(adw::Toast::new(&format!("Could not show the file: {err}")));
                }
            }
        ),
    );
}

/// Same reveal the archive row uses.
pub(crate) fn show_archive_in_files(reload: &HistoryReload, path: &Path) {
    show_path_in_files(reload, path);
}

/// Point the ⋯ row at `name`. The action stays `win.show-repo-in-files`.
pub(crate) fn name_show_in_files(menu: &gtk::MenuButton, name: &str) {
    let Some(popover) = menu.popover() else {
        return;
    };
    let Some(root) = popover.child() else {
        return;
    };
    let label = show_in_files_label(name);
    rename_show_row(&root.upcast(), &label);
}

fn rename_show_row(widget: &gtk::Widget, label: &str) {
    if let Some(button) = widget.downcast_ref::<gtk::Button>() {
        if button.action_name().as_deref() == Some("win.show-repo-in-files") {
            set_row_text(button, label);
            button.set_tooltip_text(Some(label));
            button.update_property(&[gtk::accessible::Property::Label(label)]);
            return;
        }
    }
    let mut child = widget.first_child();
    while let Some(next) = child {
        rename_show_row(&next, label);
        child = next.next_sibling();
    }
}

fn set_row_text(button: &gtk::Button, label: &str) {
    let Some(row) = button.child() else {
        return;
    };
    let mut child = row.first_child();
    while let Some(widget) = child {
        if let Some(text) = widget.downcast_ref::<gtk::Label>() {
            text.set_label(label);
            return;
        }
        child = widget.next_sibling();
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn show_in_files_uses_the_parent_folder_launcher() {
        let src = include_str!("files_reveal.rs");
        let body = &src[..src.find("\n#[cfg(test)]").expect("tests")];
        assert!(body.contains("open_containing_folder"));
        assert!(body.contains("Could not show the file:"));
        let explorer = ["expl", "orer"].concat();
        let reveal_flag = ["open -", "R"].concat();
        assert!(!body.contains(&explorer));
        assert!(!body.contains(&reveal_flag));
        let web = ["htt", "ps://"].concat();
        assert!(!body.contains(&web));
        assert_eq!(super::show_in_files_label("notes"), "Show notes in Files");
    }
}
