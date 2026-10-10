//! Repository Center keys.
//!
//! Enter opens the highlighted row, clones a GitHub-only row, or opens
//! Archived Repositories from the footer. Ctrl+Enter runs the card button.
//! Down and Up stop at the ends of the list.

use std::path::PathBuf;

use adw::prelude::PreferencesRowExt;
use gtk::glib;
use gtk::prelude::*;

use super::session::HistoryReload;

/// What the keyboard has highlighted in Repository Center.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum CenterPick {
    /// No row and not the footer.
    Nothing,
    /// A repository on this computer.
    Path(PathBuf),
    /// A GitHub row that is not cloned here.
    Cloud(String),
    /// The Archived Repositories footer.
    Footer,
}

/// What Enter should do for a [`CenterPick`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum CenterEnter {
    /// Open the path, including the leave prompt when it is not current.
    OpenPath,
    /// The same Clone action as the card button. The follow-up is separate.
    CloneRow,
    /// Open the Archived Repositories page.
    Archives,
    /// Run the button painted on the card.
    CardButton,
    /// Eat the key and do nothing.
    Nothing,
}

/// How a key behaves while the footer row is selected.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum FooterKey {
    /// Stay on the footer.
    Stay,
    /// Move to the last row of the previous section.
    Previous,
    /// This key is not a list move.
    Pass,
}

/// The highlighted target. The footer wins over a stale card row.
///
/// Every value is copied out of its `RefCell` before the next lookup.
#[must_use]
pub(crate) fn pick(reload: &HistoryReload) -> CenterPick {
    let footer = reload.github_catalog_footer.borrow().clone();
    if footer.as_ref().is_some_and(|row| row.is_selected()) {
        return CenterPick::Footer;
    }
    let Some(row) = super::center_open::selected_row(reload) else {
        return CenterPick::Nothing;
    };
    if let Some(path) = super::center_open::path_for_row(reload, &row) {
        return CenterPick::Path(path);
    }
    let title = row
        .downcast_ref::<adw::ActionRow>()
        .map(|action| action.title().to_string());
    match title {
        Some(slug) if !slug.is_empty() => CenterPick::Cloud(slug),
        _ => CenterPick::Nothing,
    }
}

/// Enter opens or clones. Ctrl+Enter runs the card. The footer never does.
#[must_use]
pub(crate) fn enter_route(pick: &CenterPick, ctrl: bool) -> CenterEnter {
    match (pick, ctrl) {
        (CenterPick::Footer, _) => CenterEnter::Archives,
        (CenterPick::Nothing, _) => CenterEnter::Nothing,
        (CenterPick::Path(_) | CenterPick::Cloud(_), true) => CenterEnter::CardButton,
        (CenterPick::Path(_), false) => CenterEnter::OpenPath,
        (CenterPick::Cloud(_), false) => CenterEnter::CloneRow,
    }
}

/// Run Enter for the highlighted row. The work is deferred so this returns
/// before the Center closes. `Nothing` is still handled.
pub(crate) fn run_enter(reload: &HistoryReload, ctrl: bool) -> bool {
    let picked = pick(reload);
    match enter_route(&picked, ctrl) {
        CenterEnter::Nothing => {}
        CenterEnter::OpenPath => {
            let CenterPick::Path(path) = picked else {
                return true;
            };
            let reload = reload.clone();
            glib::idle_add_local_once(move || {
                super::center_open::open_row_path(&reload, &path);
            });
        }
        CenterEnter::CloneRow => {
            let CenterPick::Cloud(slug) = picked else {
                return true;
            };
            let reload = reload.clone();
            glib::idle_add_local_once(move || {
                super::repo_panel::dispatch_repo_panel(
                    &reload,
                    crate::github::RepoPanelAction::Clone,
                    Some(super::repo_panel::RepoPanelTarget::Slug(slug)),
                );
            });
        }
        CenterEnter::CardButton => {
            super::center_panel::dispatch_center_enter(reload);
        }
        CenterEnter::Archives => {
            let signed_in = super::library_picker::catalog_signed_in(reload);
            let reload = reload.clone();
            glib::idle_add_local_once(move || {
                super::library_picker::show_archived_repositories(&reload, signed_in);
            });
        }
    }
    true
}

/// Footer navigation. Down and the end keys stay. Up moves to the previous section.
#[must_use]
pub(crate) fn footer_key(key: gtk::gdk::Key) -> FooterKey {
    match key {
        gtk::gdk::Key::Down
        | gtk::gdk::Key::KP_Down
        | gtk::gdk::Key::End
        | gtk::gdk::Key::Page_Down
        | gtk::gdk::Key::Home
        | gtk::gdk::Key::Page_Up => FooterKey::Stay,
        gtk::gdk::Key::Up | gtk::gdk::Key::KP_Up => FooterKey::Previous,
        _ => FooterKey::Pass,
    }
}

/// Plain Enter or Space on Open or ▾ belongs to that button, not [`run_enter`].
///
/// Ctrl+Enter still runs the card. A key inside a popover is handled by the caller.
#[must_use]
pub(crate) fn focus_keeps_card_activation(
    classes: &[String],
    key: gtk::gdk::Key,
    mods: gtk::gdk::ModifierType,
) -> bool {
    let modified = mods.contains(gtk::gdk::ModifierType::CONTROL_MASK)
        || mods.contains(gtk::gdk::ModifierType::ALT_MASK)
        || mods.contains(gtk::gdk::ModifierType::SUPER_MASK);
    if modified {
        return false;
    }
    let card = classes
        .iter()
        .any(|class| class == "card-open" || class == "card-more");
    card && matches!(
        key,
        gtk::gdk::Key::Return
            | gtk::gdk::Key::KP_Enter
            | gtk::gdk::Key::space
            | gtk::gdk::Key::KP_Space
    )
}

/// True when `widget` is a popover or sits inside one.
#[must_use]
pub(crate) fn widget_in_popover(widget: &gtk::Widget) -> bool {
    let mut current = Some(widget.clone());
    while let Some(widget) = current {
        if widget.downcast_ref::<gtk::Popover>().is_some() {
            return true;
        }
        current = widget.parent();
    }
    false
}

/// Take Ctrl+Enter while Repository Center is open, before the commit accelerator.
///
/// The window's shortcut controller is created when the window is first shown.
/// A capture controller added before that runs first and can stop the key.
#[must_use]
pub(crate) fn claim_ctrl_enter(
    reload: &HistoryReload,
    key: gtk::gdk::Key,
    mods: gtk::gdk::ModifierType,
) -> bool {
    if reload.github_catalog_dialog.borrow().is_none() {
        return false;
    }
    if !super::composer::composer_ctrl_enter(key, mods) {
        return false;
    }
    let pane = reload.github_catalog_pane.borrow().clone();
    if pane
        .as_ref()
        .is_some_and(|pane| super::github_home::github_about_is_editing(&pane.about))
    {
        return false;
    }
    run_enter(reload, true);
    true
}

/// Title of the selected Open now or GitHub row.
///
/// `None` when the footer is selected or nothing is. The catalog selection
/// cell can be stale, so this reads the live row.
#[must_use]
pub(crate) fn selected_slug(reload: &HistoryReload) -> Option<String> {
    let footer = reload.github_catalog_footer.borrow().clone();
    if footer.as_ref().is_some_and(|row| row.is_selected()) {
        return None;
    }
    let row = super::center_open::selected_row(reload)?;
    let title = row
        .downcast_ref::<adw::ActionRow>()
        .map(|action| action.title().to_string())?;
    if title.is_empty() {
        None
    } else {
        Some(title)
    }
}

#[cfg(test)]
mod tests {
    use std::cell::Cell;
    use std::path::PathBuf;
    use std::rc::Rc;

    use super::*;

    #[test]
    fn enter_route_per_row_kind() {
        let open_now = CenterPick::Path(PathBuf::from("/projects/open-now"));
        let cloned = CenterPick::Path(PathBuf::from("/projects/cloned"));
        let local = CenterPick::Path(PathBuf::from("/projects/local"));
        assert_eq!(enter_route(&open_now, false), CenterEnter::OpenPath);
        assert_eq!(enter_route(&cloned, false), CenterEnter::OpenPath);
        assert_eq!(enter_route(&local, false), CenterEnter::OpenPath);
        assert_eq!(
            enter_route(&CenterPick::Cloud("o/n".to_string()), false),
            CenterEnter::CloneRow
        );
        assert_eq!(
            enter_route(&CenterPick::Footer, false),
            CenterEnter::Archives
        );
        assert_eq!(
            enter_route(&CenterPick::Nothing, false),
            CenterEnter::Nothing
        );
    }

    #[test]
    fn ctrl_enter_runs_the_card_button() {
        let path = CenterPick::Path(PathBuf::from("/projects/notes"));
        let cloud = CenterPick::Cloud("o/n".to_string());
        assert_eq!(enter_route(&path, true), CenterEnter::CardButton);
        assert_eq!(enter_route(&cloud, true), CenterEnter::CardButton);
        assert_eq!(
            enter_route(&CenterPick::Nothing, true),
            CenterEnter::Nothing
        );
    }

    #[test]
    fn enter_on_focused_open_or_menu_does_not_claim_run_enter() {
        let plain = gtk::gdk::ModifierType::empty();
        let ctrl = gtk::gdk::ModifierType::CONTROL_MASK;
        let more = vec!["card-more".to_string()];
        let open = vec!["card-open".to_string()];
        assert!(super::focus_keeps_card_activation(
            &more,
            gtk::gdk::Key::Return,
            plain
        ));
        assert!(super::focus_keeps_card_activation(
            &more,
            gtk::gdk::Key::space,
            plain
        ));
        assert!(super::focus_keeps_card_activation(
            &open,
            gtk::gdk::Key::KP_Enter,
            plain
        ));
        assert!(!super::focus_keeps_card_activation(
            &more,
            gtk::gdk::Key::Return,
            ctrl
        ));
        assert!(!super::focus_keeps_card_activation(
            &["suggested-action".to_string()],
            gtk::gdk::Key::Return,
            plain
        ));
        let src = include_str!("library_picker.rs");
        let keys = src.find("keys.connect_key_pressed").expect("keys");
        let keys_end = src[keys..]
            .find("dialog.add_controller(keys)")
            .expect("attached");
        let body = &src[keys..keys + keys_end];
        let popover = body.find("widget_in_popover").expect("popover");
        let dismiss = body.find("catalog_dismiss_key").expect("dismiss");
        let keeps = body.find("focus_keeps_card_activation").expect("keeps");
        let run = body.find("run_enter(").expect("run");
        assert!(popover < dismiss && dismiss < keeps && keeps < run);
        assert!(
            body.contains("PropagationPhase::Capture") || src.contains("PropagationPhase::Capture")
        );
        let banned = ["Shift+", "F10"].concat();
        let panel = include_str!("repo_panel.rs");
        let panel = &panel[..panel.find("\n#[cfg(test)]").expect("tests")];
        assert!(!panel.contains(&banned));
        assert!(!include_str!("card_menu_gate.rs").contains(&banned));
    }

    #[test]
    fn footer_never_dispatches_the_card() {
        assert_eq!(
            enter_route(&CenterPick::Footer, false),
            CenterEnter::Archives
        );
        assert_eq!(
            enter_route(&CenterPick::Footer, true),
            CenterEnter::Archives
        );
        let src = include_str!("center_keys.rs");
        let pick_at = src.find("fn pick(").expect("pick");
        let pick_end = src[pick_at..]
            .find("\npub(crate) fn enter_route")
            .expect("after pick");
        let pick_body = &src[pick_at..pick_at + pick_end];
        let footer = pick_body.find("github_catalog_footer").expect("footer");
        let row = pick_body.find("selected_row").expect("lists");
        assert!(footer < row, "pick checks the footer before any list");
        let run_at = src.find("fn run_enter").expect("run_enter");
        let archives = src[run_at..]
            .find("CenterEnter::Archives")
            .expect("archives arm");
        let arm = &src[run_at + archives..];
        let arm_end = arm.find("\n    true").expect("after run_enter match");
        let arm_body = &arm[..arm_end];
        assert!(!arm_body.contains("dispatch_center_enter"));
        assert!(!arm_body.contains("dispatch_repo_panel"));
        assert!(arm_body.contains("show_archived_repositories"));
    }

    #[test]
    fn footer_keys_stay() {
        for key in [
            gtk::gdk::Key::Down,
            gtk::gdk::Key::End,
            gtk::gdk::Key::Page_Down,
            gtk::gdk::Key::Home,
            gtk::gdk::Key::Page_Up,
        ] {
            assert_eq!(footer_key(key), FooterKey::Stay);
        }
        assert_eq!(footer_key(gtk::gdk::Key::Up), FooterKey::Previous);
        assert_eq!(footer_key(gtk::gdk::Key::a), FooterKey::Pass);
    }

    #[gtk::test]
    fn ctrl_enter_controller_runs_before_commit_accel() {
        let _windows = crate::test_support::window_permit();
        let _reload = super::super::center_open::test_reload();
        let mut found = false;
        for widget in gtk::Window::list_toplevels() {
            let names = controller_names(&widget);
            let center = names.iter().position(|name| name == "center-ctrl-enter");
            let accel = names
                .iter()
                .position(|name| name == "gtk-shortcut-manager-capture");
            if let (Some(center), Some(accel)) = (center, accel) {
                assert!(
                    center < accel,
                    "Ctrl+Enter must be claimed before the commit accelerator: {names:?}"
                );
                found = true;
            }
        }
        assert!(
            found,
            "the window is missing the center ctrl-enter controller"
        );
    }

    #[gtk::test]
    fn ctrl_enter_in_center_does_not_commit() {
        let _windows = crate::test_support::window_permit();
        let reload = super::super::center_open::test_reload();
        let hits = Rc::new(Cell::new(0u32));
        let seen = hits.clone();
        reload.commit_action.connect_activate(move |_, _| {
            seen.set(seen.get() + 1);
        });
        let ctrl = gtk::gdk::ModifierType::CONTROL_MASK;
        assert!(!claim_ctrl_enter(&reload, gtk::gdk::Key::Return, ctrl));
        *reload.github_catalog_dialog.borrow_mut() = Some(adw::Dialog::new());
        assert!(claim_ctrl_enter(&reload, gtk::gdk::Key::Return, ctrl));
        assert_eq!(hits.get(), 0);
    }

    fn controller_names(widget: &gtk::Widget) -> Vec<String> {
        let model = widget.observe_controllers();
        let mut names = Vec::new();
        for index in 0..model.n_items() {
            let Some(item) = model.item(index) else {
                continue;
            };
            let Ok(controller) = item.downcast::<gtk::EventController>() else {
                continue;
            };
            names.push(
                controller
                    .name()
                    .map(|name| name.to_string())
                    .unwrap_or_default(),
            );
        }
        names
    }
}
