//! Open Link: GitHub and Local Folder on the shared card.
//!
//! The line sits in the existing footer slot. A link that does not apply stays
//! in place and is dimmed. Local Folder opens the workdir in the file manager.

use std::path::Path;

use gtk::prelude::*;

use super::session::HistoryReload;
use crate::github::{self, OpenLinksView, RepoPanelButton};

/// The card's last line. Both links stay visible.
#[derive(Clone)]
pub(crate) struct CardOpenLinks {
    pub(crate) root: gtk::Box,
    pub(crate) label: gtk::Label,
    pub(crate) github: gtk::Button,
    pub(crate) folder: gtk::Button,
}

fn link_button(label: &str, accessible: &str) -> gtk::Button {
    let button = gtk::Button::builder()
        .label(label)
        .halign(gtk::Align::Center)
        .valign(gtk::Align::Center)
        .has_frame(false)
        .sensitive(false)
        .css_classes(["flat", "link", "change-github-open"])
        .build();
    button.update_property(&[gtk::accessible::Property::Label(accessible)]);
    super::library_picker::preview_button_may_ellipsize(&button);
    button
}

/// Build the line. Labels do not change after this.
#[must_use]
pub(crate) fn build() -> CardOpenLinks {
    let label = gtk::Label::builder()
        .label(github::OPEN_LINKS_LABEL)
        .halign(gtk::Align::Center)
        .valign(gtk::Align::Center)
        .build();
    let github = link_button(github::OPEN_LINK_GITHUB, "Open on GitHub");
    let folder = link_button(github::OPEN_LINK_FOLDER, "Open local folder");
    let root = gtk::Box::new(gtk::Orientation::Horizontal, 6);
    root.set_halign(gtk::Align::Center);
    root.set_valign(gtk::Align::Center);
    root.add_css_class("card-open-links");
    root.append(&label);
    root.append(&github);
    root.append(&folder);
    let links = CardOpenLinks {
        root,
        label,
        github,
        folder,
    };
    name_the_line(&links);
    links
}

fn name_the_line(links: &CardOpenLinks) {
    let line = format!(
        "{} {} {}",
        links.label.text(),
        links.github.label().unwrap_or_default(),
        links.folder.label().unwrap_or_default()
    );
    links
        .root
        .update_property(&[gtk::accessible::Property::Label(&line)]);
}

fn apply_link(button: &gtk::Button, face: &RepoPanelButton) {
    button.set_sensitive(face.sensitive);
    button.set_tooltip_text(Some(face.tooltip.as_str()));
}

/// Sensitivity and tooltips only. Children stay visible and keep their labels.
pub(crate) fn paint(links: &CardOpenLinks, view: &OpenLinksView) {
    apply_link(&links.github, &view.github);
    apply_link(&links.folder, &view.folder);
    name_the_line(links);
}

/// Open `path` with the system handler. `message` is the toast when launch fails.
pub(crate) fn launch_path(
    reload: &HistoryReload,
    path: &Path,
    message: impl Fn(&gtk::glib::Error) -> String + 'static,
) {
    let launcher = gtk::FileLauncher::new(Some(&gtk::gio::File::for_path(path)));
    let parent = super::actions::overlay_window(&reload.overlay);
    let reload = reload.clone();
    launcher.launch(
        parent.as_ref(),
        gtk::gio::Cancellable::NONE,
        move |result| {
            if let Err(err) = result {
                reload.post_toast(adw::Toast::new(&message(&err)));
            }
        },
    );
}

/// Open `path` itself in the system file manager.
pub(crate) fn open_folder(reload: &HistoryReload, path: &Path) {
    launch_path(reload, path, |err| {
        format!("Could not open the folder: {err}")
    });
}

#[cfg(test)]
mod tests {
    use std::cell::RefCell;
    use std::path::PathBuf;
    use std::rc::Rc;

    use gtk::prelude::{BoxExt, ButtonExt, WidgetExt};

    use super::*;
    use crate::app::window::repo_panel::{self, RepoPanelTarget};
    use crate::github::{RepoInflight, RepoPanelAction, RepoPanelFacts, RepositoryRemoteOffer};
    use crate::pack::manifest::ArchiveFreshness;

    fn facts(has_worktree: bool, linked: bool, cloud_only: bool) -> RepoPanelFacts {
        RepoPanelFacts {
            has_worktree,
            is_open: has_worktree,
            offer: if linked {
                RepositoryRemoteOffer::PullPush
            } else {
                RepositoryRemoteOffer::CreateAndPush
            },
            linked,
            cloud_only,
            head_born: has_worktree,
            sync: Some(crate::github::GithubSyncNeed::Idle),
            ahead: 0,
            behind: 0,
            signed_in: true,
            inflight: RepoInflight::Idle,
            archive: Some(ArchiveFreshness::Current),
            archive_offer: None,
            about_fetching: false,
            work: None,
        }
    }

    fn button_text(button: &gtk::Button) -> String {
        button.label().unwrap_or_default().to_string()
    }

    fn child_label(button: &gtk::Button) -> gtk::Label {
        button
            .child()
            .and_then(|child| child.downcast::<gtk::Label>().ok())
            .expect("button label")
    }

    fn present(
        child: &impl gtk::prelude::IsA<gtk::Widget>,
        width: i32,
        height: i32,
    ) -> crate::test_support::TestWindow {
        use gtk::prelude::WidgetExt;

        let window = gtk::Window::new();
        window.set_decorated(false);
        window.set_default_size(width, height);
        window.set_child(Some(child));
        window.present();
        let window = crate::test_support::TestWindow::adopt(window);
        crate::test_support::pump_until("the card is mapped", || {
            child.is_mapped() && child.width() > 0 && child.height() > 0
        });
        window
    }

    fn point(
        widget: &impl gtk::prelude::IsA<gtk::Widget>,
        root: &impl gtk::prelude::IsA<gtk::Widget>,
    ) -> (f32, f32) {
        let point = widget
            .compute_point(root, &gtk::graphene::Point::new(0.0, 0.0))
            .expect("point in the card");
        (point.x(), point.y())
    }

    #[test]
    fn open_folder_launches_the_folder_itself() {
        const HERE: &str = include_str!("card_open_links.rs");
        const PANEL: &str = include_str!("repo_panel.rs");
        let start = HERE.find("pub(crate) fn launch_path").expect("launch_path");
        let body = &HERE[start..HERE.find("\n#[cfg(test)]").expect("tests")];
        let web = ["htt", "ps://"].concat();
        assert!(body.contains("pub(crate) fn open_folder"));
        assert!(body.contains("launch_path("));
        assert!(body.contains("FileLauncher"));
        assert!(body.contains(".launch("));
        assert!(body.contains("Could not open the folder:"));
        assert!(!body.contains("open_containing_folder"));
        assert!(!body.contains(&web));
        assert!(!HERE.contains(&web));
        let arm = PANEL
            .find("RepoPanelAction::OpenFolder =>")
            .expect("open folder arm");
        let body = &PANEL[arm..arm + 280];
        assert!(
            body.contains("card_open_links::open_folder"),
            "OpenFolder calls open_folder: {body}"
        );
    }

    #[gtk::test]
    fn open_links_line_reads_github_and_local_folder() {
        let _windows = crate::test_support::window_permit();
        let _ = adw::init();
        let about = gtk::Box::new(gtk::Orientation::Vertical, 0);
        let card = super::super::repo_card::build_repo_card(&about);
        let panel = repo_panel::build_repo_panel_chrome();
        repo_panel::mount_repo_panel(&card.actions, &panel);
        let view = github::repo_panel_view(&facts(true, true, false));
        let pencil = gtk::Button::new();
        let spin = gtk::Spinner::new();
        let target = RepoPanelTarget::Path(PathBuf::from("/projects/notes"));
        repo_panel::paint_repo_panel(&panel, &view, Some(&target), &pencil, &spin, false);

        let child = panel.footer_slot.first_child().expect("footer child");
        assert_eq!(child, panel.links.root.clone().upcast::<gtk::Widget>());
        assert_eq!(panel.links.root.orientation(), gtk::Orientation::Horizontal);
        assert_eq!(panel.links.root.spacing(), 6);
        assert!(panel.links.root.has_css_class("card-open-links"));

        let prefix = panel.links.root.first_child().expect("prefix");
        let prefix_label = prefix
            .downcast_ref::<gtk::Label>()
            .expect("Open Link label");
        assert_eq!(prefix_label.text().as_str(), "Open Link:");
        let github = prefix.next_sibling().expect("github");
        let github_button = github.downcast_ref::<gtk::Button>().expect("github button");
        assert_eq!(button_text(github_button), "GitHub");
        let folder = github.next_sibling().expect("folder");
        let folder_button = folder.downcast_ref::<gtk::Button>().expect("folder button");
        assert_eq!(button_text(folder_button), "Local Folder");
        assert!(folder.next_sibling().is_none());

        let window = present(&card.root, 275, 700);
        assert!(!prefix_label.layout().is_ellipsized(), "Open Link:");
        assert!(
            !child_label(github_button).layout().is_ellipsized(),
            "GitHub"
        );
        assert!(
            !child_label(folder_button).layout().is_ellipsized(),
            "Local Folder"
        );
        drop(window);

        let seen: Rc<RefCell<Vec<(RepoPanelAction, Option<RepoPanelTarget>)>>> =
            Rc::new(RefCell::new(Vec::new()));
        let record = Rc::clone(&seen);
        repo_panel::connect_repo_panel(&panel, move |action, target| {
            record.borrow_mut().push((action, target));
        });
        panel.links.github.emit_clicked();
        panel.links.folder.emit_clicked();
        assert_eq!(
            seen.borrow().clone(),
            vec![
                (
                    RepoPanelAction::OpenOnGitHub,
                    Some(RepoPanelTarget::Path(PathBuf::from("/projects/notes")))
                ),
                (
                    RepoPanelAction::OpenFolder,
                    Some(RepoPanelTarget::Path(PathBuf::from("/projects/notes")))
                ),
            ]
        );
    }

    #[gtk::test]
    fn open_links_keep_slot_when_missing() {
        let _windows = crate::test_support::window_permit();
        let _ = adw::init();
        let about = gtk::Box::new(gtk::Orientation::Vertical, 0);
        let card = super::super::repo_card::build_repo_card(&about);
        let panel = repo_panel::build_repo_panel_chrome();
        repo_panel::mount_repo_panel(&card.actions, &panel);
        super::super::repo_card::place_repo_card_page(
            &card.root,
            super::super::repo_card::RepoCardSlot::Center,
        );
        let pencil = gtk::Button::new();
        let spin = gtk::Spinner::new();
        let window = present(&card.root, 299, 700);

        let states = [
            ("linked", facts(true, true, false)),
            ("local", facts(true, false, false)),
            ("cloud", facts(false, true, true)),
            ("empty", facts(false, false, false)),
        ];
        let mut places: Option<(f32, i32, f32, f32, f32, f32)> = None;
        for (name, facts) in states {
            let view = github::repo_panel_view(&facts);
            assert!(view.links.github.visible && view.links.folder.visible);
            match name {
                "linked" => {
                    assert!(view.links.github.sensitive && view.links.folder.sensitive);
                }
                "local" => {
                    assert!(!view.links.github.sensitive && view.links.folder.sensitive);
                    assert_eq!(
                        view.links.github.tooltip,
                        "This repository has no GitHub remote"
                    );
                }
                "cloud" => {
                    assert!(view.links.github.sensitive && !view.links.folder.sensitive);
                    assert_eq!(
                        view.links.folder.tooltip,
                        "This repository is not on this computer"
                    );
                }
                "empty" => {
                    assert!(!view.links.github.sensitive && !view.links.folder.sensitive);
                    assert_eq!(
                        view.links.github.tooltip,
                        "This repository has no GitHub remote"
                    );
                    assert_eq!(
                        view.links.folder.tooltip,
                        "This repository is not on this computer"
                    );
                }
                _ => unreachable!(),
            }
            repo_panel::paint_repo_panel(&panel, &view, None, &pencil, &spin, false);
            crate::test_support::drain_pending();
            assert!(panel.links.root.is_visible());
            assert!(panel.links.label.is_visible());
            assert!(panel.links.github.is_visible());
            assert!(panel.links.folder.is_visible());
            assert_eq!(button_text(&panel.links.github), "GitHub");
            assert_eq!(button_text(&panel.links.folder), "Local Folder");
            assert_eq!(panel.links.label.text().as_str(), "Open Link:");
            let footer_y = point(&panel.footer_slot, &card.root).1;
            let footer_h = panel.footer_slot.height();
            let (github_x, github_y) = point(&panel.links.github, &card.root);
            let (folder_x, folder_y) = point(&panel.links.folder, &card.root);
            let here = (footer_y, footer_h, github_x, github_y, folder_x, folder_y);
            match places {
                None => places = Some(here),
                Some(first) => assert_eq!(here, first, "{name} moved the open-link line"),
            }
        }
        drop(window);
    }
}
