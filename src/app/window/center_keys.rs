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
    /// A matching archive while search is active.
    Archive(PathBuf),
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
    /// Open Archived Repositories with one zip selected.
    OpenArchive,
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
    if footer
        .as_ref()
        .is_some_and(|row| row.is_selected() && super::center_search::row_is_shown(row))
    {
        return CenterPick::Footer;
    }
    if let Some(path) = shown_archive(reload) {
        return CenterPick::Archive(path);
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
        (CenterPick::Archive(_), _) => CenterEnter::OpenArchive,
        (CenterPick::Nothing, _) => CenterEnter::Nothing,
        (CenterPick::Path(_) | CenterPick::Cloud(_), true) => CenterEnter::CardButton,
        (CenterPick::Path(_), false) => CenterEnter::OpenPath,
        (CenterPick::Cloud(_), false) => CenterEnter::CloneRow,
    }
}

/// Run Enter for the highlighted row. The work is deferred so this returns
/// before the Center closes. `Nothing` is still handled.
pub(crate) fn run_enter(reload: &HistoryReload, ctrl: bool) -> bool {
    #[cfg(test)]
    note_run_enter();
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
        CenterEnter::OpenArchive => {
            let CenterPick::Archive(path) = picked else {
                return true;
            };
            let reload = reload.clone();
            glib::idle_add_local_once(move || {
                super::library_picker::show_archived_zip(&reload, &path);
            });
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
/// Focus on ▾ lands on the menu's inner toggle, which does not carry
/// `card-more`. Walk parents the way [`widget_in_popover`] does. Ctrl+Enter
/// still runs the card. A key inside a popover is handled by the caller.
#[must_use]
pub(crate) fn focus_keeps_card_activation(
    focus: &gtk::Widget,
    key: gtk::gdk::Key,
    mods: gtk::gdk::ModifierType,
) -> bool {
    if card_key_is_modified(mods) || !card_activation_key(key) {
        return false;
    }
    widget_in_card_control(focus).is_some()
}

/// Open the menu, or activate Open. Call only after [`focus_keeps_card_activation`].
///
/// The Center key controller is capture phase, so it runs before the button.
/// Activating here and stopping the key keeps Enter from opening the row and
/// from firing the button twice.
pub(crate) fn activate_focused_card_control(focus: &gtk::Widget) {
    let Some(control) = widget_in_card_control(focus) else {
        return;
    };
    if !control.is_visible() || !control.is_sensitive() {
        return;
    }
    if control.has_css_class("card-more") {
        if let Ok(menu) = control.downcast::<gtk::MenuButton>() {
            menu.popup();
        }
        return;
    }
    if let Ok(button) = control.downcast::<gtk::Button>() {
        // `clicked` is the action. `activate` only starts the press animation,
        // and that click can wait until a later frame.
        button.emit_clicked();
    }
}

fn card_key_is_modified(mods: gtk::gdk::ModifierType) -> bool {
    mods.contains(gtk::gdk::ModifierType::CONTROL_MASK)
        || mods.contains(gtk::gdk::ModifierType::ALT_MASK)
        || mods.contains(gtk::gdk::ModifierType::SUPER_MASK)
}

fn card_activation_key(key: gtk::gdk::Key) -> bool {
    matches!(
        key,
        gtk::gdk::Key::Return
            | gtk::gdk::Key::KP_Enter
            | gtk::gdk::Key::space
            | gtk::gdk::Key::KP_Space
    )
}

/// True when `focus` is the card's main button, or a child of that button.
///
/// Plain Enter still opens the highlighted row. The button keeps Space.
/// Open and ▾ are [`widget_in_card_control`], not this.
#[must_use]
pub(crate) fn focus_is_card_primary(focus: Option<&gtk::Widget>) -> bool {
    let Some(focus) = focus else {
        return false;
    };
    let mut current = Some(focus.clone());
    while let Some(widget) = current {
        if widget.has_css_class("card-primary") {
            return true;
        }
        current = widget.parent();
    }
    false
}

/// `card-open` or `card-more`, including when `focus` is a child of that control.
fn widget_in_card_control(focus: &gtk::Widget) -> Option<gtk::Widget> {
    let mut current = Some(focus.clone());
    while let Some(widget) = current {
        if widget.has_css_class("card-open") || widget.has_css_class("card-more") {
            return Some(widget);
        }
        current = widget.parent();
    }
    None
}

#[cfg(test)]
thread_local! {
    static RUN_ENTER_HITS: std::cell::Cell<u32> = const { std::cell::Cell::new(0) };
}

#[cfg(test)]
fn note_run_enter() {
    RUN_ENTER_HITS.with(|hits| hits.set(hits.get() + 1));
}

#[cfg(test)]
fn run_enter_hits() -> u32 {
    RUN_ENTER_HITS.with(|hits| hits.get())
}

#[cfg(test)]
fn reset_run_enter_hits() {
    RUN_ENTER_HITS.with(|hits| hits.set(0));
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

/// Selected archive row that the filter still shows.
fn shown_archive(reload: &HistoryReload) -> Option<PathBuf> {
    let pane = reload.github_catalog_pane.borrow().clone()?;
    let row = pane.archive_list.selected_row()?;
    if !super::center_search::row_is_shown(&row) {
        return None;
    }
    super::center_search::archive_path(&row)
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

    #[gtk::test]
    fn enter_on_focused_open_or_menu_does_not_claim_run_enter() {
        use adw::prelude::AdwDialogExt;

        let _windows = crate::test_support::window_permit();
        let reload = super::super::center_open::test_reload();
        let dir = tempfile::tempdir().expect("temp");
        let repo = dir.path().join("notes");
        std::fs::create_dir(&repo).expect("repo");
        let mut opts = git2::RepositoryInitOptions::new();
        opts.external_template(false);
        opts.initial_head("main");
        git2::Repository::init_opts(&repo, &opts).expect("init");
        *reload.opened_repo.borrow_mut() = Some(repo);
        let window = reload
            .overlay
            .root()
            .and_then(|root| root.downcast::<gtk::Window>().ok())
            .expect("window");
        let sign_in = gtk::gio::SimpleAction::new("github-sign-in", None);
        window
            .downcast_ref::<gtk::ApplicationWindow>()
            .expect("application window")
            .add_action(&sign_in);
        let _finish = FinishCenter {
            reload: &reload,
            window: &window,
        };
        window.present();
        super::super::library_picker::present_github_catalog(&reload);
        let dialog = reload
            .github_catalog_dialog
            .borrow()
            .clone()
            .expect("center");
        let row = super::super::center_open::selected_row(&reload).expect("selected row");
        reveal_catalog_sheet(&row);
        pump_until("center row is mapped", || row.is_mapped());
        let pane = reload
            .github_catalog_pane
            .borrow()
            .clone()
            .expect("center pane");
        let panel = pane.panel.clone();
        panel.row.set_visible(true);
        panel.card_open.set_visible(true);
        panel.card_open.set_sensitive(true);
        panel.card_more.set_visible(true);
        panel.card_more.set_sensitive(true);
        pump_until("card menu and open are mapped", || {
            panel.card_more.is_mapped() && panel.card_open.is_mapped()
        });
        let inner = inner_toggle(panel.card_more.upcast_ref()).expect("menu toggle");
        assert!(
            !inner.has_css_class("card-more"),
            "the inner toggle must not carry card-more"
        );
        dialog.set_focus(Some(&inner));
        pump_until("the menu toggle has focus", || {
            dialog.focus().as_ref() == Some(&inner)
        });
        let focus = dialog.focus().expect("menu focus");
        assert!(
            !focus.has_css_class("card-more") && !focus.has_css_class("card-open"),
            "focus {:?} classes {:?}",
            focus.type_().name(),
            focus.css_classes()
        );

        super::reset_run_enter_hits();
        let stopped = press_center_key(
            &dialog,
            gtk::gdk::Key::Return,
            gtk::gdk::ModifierType::empty(),
        );
        assert!(stopped, "Enter on ▾ is handled");
        assert_eq!(super::run_enter_hits(), 0);
        pump_until("the card menu is open", || panel.card_more.is_active());
        assert!(panel.card_more.is_active(), "Enter opens the menu");
        assert!(
            reload.github_catalog_dialog.borrow().is_some(),
            "Enter on ▾ does not open the row"
        );

        panel.card_more.popdown();
        dialog.set_focus(Some(&inner));
        super::reset_run_enter_hits();
        let ctrl = press_center_key(
            &dialog,
            gtk::gdk::Key::Return,
            gtk::gdk::ModifierType::CONTROL_MASK,
        );
        assert!(ctrl, "Ctrl+Enter is handled");
        assert_eq!(super::run_enter_hits(), 1, "Ctrl+Enter still runs the card");
        assert!(
            !panel.card_more.is_active(),
            "Ctrl+Enter does not open the menu"
        );

        let opens = Rc::new(Cell::new(0u32));
        let seen = Rc::clone(&opens);
        panel.card_open.connect_clicked(move |_| {
            seen.set(seen.get() + 1);
        });
        // A catalog paint idle can hide Open again. Put it back after the pumps.
        panel.row.set_visible(true);
        panel.card_open.set_visible(true);
        panel.card_open.set_sensitive(true);
        dialog.set_focus(Some(&panel.card_open));
        assert_eq!(
            dialog.focus().as_ref(),
            Some(panel.card_open.upcast_ref()),
            "Open has focus"
        );
        super::reset_run_enter_hits();
        let open_stopped = press_center_key(
            &dialog,
            gtk::gdk::Key::Return,
            gtk::gdk::ModifierType::empty(),
        );
        assert!(open_stopped, "Enter on Open is handled");
        assert_eq!(opens.get(), 1, "Enter activates Open");
        assert_eq!(super::run_enter_hits(), 0);
        assert!(
            pane.search.text().is_empty(),
            "Enter on the card button does not type into search"
        );
    }

    #[gtk::test]
    fn enter_on_focused_primary_opens_the_row() {
        let _windows = crate::test_support::window_permit();
        let reload = super::super::center_open::test_reload();
        let dir = tempfile::tempdir().expect("temp");
        let repo = dir.path().join("notes");
        std::fs::create_dir(&repo).expect("repo");
        let mut opts = git2::RepositoryInitOptions::new();
        opts.external_template(false);
        opts.initial_head("main");
        git2::Repository::init_opts(&repo, &opts).expect("init");
        *reload.opened_repo.borrow_mut() = Some(repo);
        if let Some(settings) = reload.settings.as_ref() {
            crate::settings::store_github_login(Some(settings), "octocat").expect("login");
        }
        reload.github_token_saved.set(true);
        let window = reload
            .overlay
            .root()
            .and_then(|root| root.downcast::<gtk::Window>().ok())
            .expect("window");
        let _finish = FinishCenter {
            reload: &reload,
            window: &window,
        };
        window.present();
        let clicks = Rc::new(Cell::new(0u32));

        let press_plain = |key: gtk::gdk::Key| {
            focus_create_primary(&reload, &clicks);
            super::reset_run_enter_hits();
            clicks.set(0);
            let stopped = press_center_key(
                &center_dialog(&reload),
                key,
                gtk::gdk::ModifierType::empty(),
            );
            assert!(stopped, "plain Enter on the card button is handled");
            assert_eq!(clicks.get(), 0, "plain Enter does not activate the button");
            assert_eq!(
                super::run_enter_hits(),
                1,
                "plain Enter takes the open path"
            );
            assert!(!reload.publish_dialog_open.get());
            pump_until("Enter closes the Center for the open repository", || {
                reload.github_catalog_dialog.borrow().is_none()
            });
            assert_eq!(clicks.get(), 0);
            assert!(!reload.publish_dialog_open.get());
        };
        press_plain(gtk::gdk::Key::Return);
        press_plain(gtk::gdk::Key::KP_Enter);

        let press_ctrl = |key: gtk::gdk::Key| {
            focus_create_primary(&reload, &clicks);
            // The catalog can toast a token-store failure while it opens.
            // Notices show one at a time, so clear that one before the key.
            reload.overlay.dismiss_all();
            super::reset_run_enter_hits();
            clicks.set(0);
            let stopped = press_center_key(
                &center_dialog(&reload),
                key,
                gtk::gdk::ModifierType::CONTROL_MASK,
            );
            assert!(stopped, "Ctrl+Enter on the card button is handled");
            assert_eq!(super::run_enter_hits(), 1, "Ctrl+Enter runs the card once");
            assert_eq!(clicks.get(), 0, "Ctrl+Enter does not also click the button");
            pump_until("Ctrl+Enter runs Create & Push once", || {
                window_has_label(&window, "Commit locally before creating")
            });
            assert_eq!(clicks.get(), 0);
            assert_eq!(super::run_enter_hits(), 1);
            assert!(reload.github_catalog_dialog.borrow().is_some());
            stop_catalog_sources(&reload);
            super::super::library_picker::close_github_catalog(&reload);
            pump_until("the Center closes after Ctrl+Enter", || {
                reload.github_catalog_dialog.borrow().is_none()
            });
        };
        press_ctrl(gtk::gdk::Key::Return);
        press_ctrl(gtk::gdk::Key::KP_Enter);

        reload.overlay.dismiss_all();
        focus_create_primary(&reload, &clicks);
        super::reset_run_enter_hits();
        clicks.set(0);
        let spaced = press_center_key(
            &center_dialog(&reload),
            gtk::gdk::Key::space,
            gtk::gdk::ModifierType::empty(),
        );
        assert!(spaced, "Space on the card button is handled");
        assert_eq!(clicks.get(), 1, "Space still activates the button");
        assert_eq!(
            super::run_enter_hits(),
            0,
            "Space does not take the open path"
        );
        // GTK tests share one memory settings backend. Leave the next test signed out.
        if let Some(settings) = reload.settings.as_ref() {
            crate::settings::store_github_login(Some(settings), "").expect("clear login");
        }
    }

    fn center_dialog(reload: &super::super::session::HistoryReload) -> adw::Dialog {
        reload
            .github_catalog_dialog
            .borrow()
            .clone()
            .expect("center")
    }

    /// Show the Center and focus Create & Push. Each present builds a new button.
    fn focus_create_primary(
        reload: &super::super::session::HistoryReload,
        clicks: &Rc<Cell<u32>>,
    ) -> gtk::Button {
        use adw::prelude::AdwDialogExt;

        pump_until("the previous Center is gone", || {
            reload.github_catalog_dialog.borrow().is_none()
        });
        super::super::library_picker::present_github_catalog(reload);
        let dialog = center_dialog(reload);
        let row = super::super::center_open::selected_row(reload).expect("selected row");
        reveal_catalog_sheet(&row);
        pump_until("center row is mapped", || row.is_mapped());
        let pane = reload
            .github_catalog_pane
            .borrow()
            .clone()
            .expect("center pane");
        let primary = pane.panel.primary.clone();
        pump_until("Create & Push is mapped", || {
            primary.is_mapped()
                && primary.is_visible()
                && primary.is_sensitive()
                && primary.has_css_class("card-primary")
                && primary.label().as_deref() == Some("Create & Push")
        });
        let seen = Rc::clone(clicks);
        primary.connect_clicked(move |_| {
            seen.set(seen.get() + 1);
        });
        dialog.set_focus(Some(&primary));
        let focused = primary.clone().upcast::<gtk::Widget>();
        pump_until("the card button has focus", || {
            dialog.focus().as_ref() == Some(&focused)
        });
        primary
    }

    fn window_has_label(widget: &impl IsA<gtk::Widget>, needle: &str) -> bool {
        let widget = widget.as_ref();
        if widget
            .downcast_ref::<gtk::Label>()
            .is_some_and(|label| label.text().contains(needle))
        {
            return true;
        }
        let mut child = widget.first_child();
        while let Some(next) = child {
            if window_has_label(&next, needle) {
                return true;
            }
            child = next.next_sibling();
        }
        false
    }

    /// Close the Center even when an assertion fails, then empty the main
    /// context. A later card test only waits a short layout pump.
    struct FinishCenter<'a> {
        reload: &'a super::super::session::HistoryReload,
        window: &'a gtk::Window,
    }

    impl Drop for FinishCenter<'_> {
        fn drop(&mut self) {
            if let Some(pane) = self.reload.github_catalog_pane.borrow().clone() {
                pane.panel.card_more.popdown();
            }
            // Drop the status poll before close. Its worker can finish after
            // this test, and the apply then fills the next layout pump.
            stop_catalog_sources(self.reload);
            super::super::library_picker::close_github_catalog(self.reload);
            // Close starts one more freshness pass from the window chrome.
            stop_catalog_sources(self.reload);
            self.window.set_visible(false);
            drain_main_context();
            stop_catalog_sources(self.reload);
        }
    }

    fn stop_catalog_sources(reload: &super::super::session::HistoryReload) {
        reload
            .center_row_status_gen
            .set(reload.center_row_status_gen.get().saturating_add(1));
        take_source(&reload.center_row_status_poll);
        take_source(&reload.github_catalog_focus_idle);
        take_source(&reload.github_catalog_refresh_pulse);
        take_source(&reload.library_hint_debounce);
        take_source(&reload.library_cache_poll);
        reload
            .archive_freshness_gen
            .set(reload.archive_freshness_gen.get().wrapping_add(1));
        reload.archive_freshness_pending.set(false);
        super::super::library_picker::cancel_catalog_sync(reload);
        super::super::github_home::cancel_home_sync(reload);
        reload
            .github_catalog_sync_gen
            .set(reload.github_catalog_sync_gen.get().saturating_add(1));
        reload
            .github_catalog_about_gen
            .set(reload.github_catalog_about_gen.get().saturating_add(1));
    }

    fn take_source(slot: &std::cell::RefCell<Option<gtk::glib::SourceId>>) {
        let pending = slot.borrow_mut().take();
        if let Some(id) = pending {
            id.remove();
        }
    }

    fn press_center_key(
        dialog: &impl IsA<gtk::Widget>,
        key: gtk::gdk::Key,
        mods: gtk::gdk::ModifierType,
    ) -> bool {
        use gtk::glib::translate::IntoGlib;

        let model = dialog.observe_controllers();
        let keyval = key.into_glib();
        for index in 0..model.n_items() {
            let Some(item) = model.item(index) else {
                continue;
            };
            let Ok(controller) = item.downcast::<gtk::EventControllerKey>() else {
                continue;
            };
            if controller.propagation_phase() != gtk::PropagationPhase::Capture {
                continue;
            }
            return controller.emit_by_name::<bool>("key-pressed", &[&keyval, &0u32, &mods]);
        }
        panic!("center key controller is missing");
    }

    fn drain_main_context() {
        crate::test_support::pump_for(150);
        crate::test_support::drain_pending();
    }

    fn pump_until(why: &str, ready: impl FnMut() -> bool) {
        crate::test_support::pump_until(why, ready);
    }

    /// The floating sheet maps its child after two frame ticks. Open it here so
    /// a row can take focus without waiting on the frame clock.
    fn reveal_catalog_sheet(row: &gtk::ListBoxRow) {
        use gtk::glib::prelude::ObjectExt;

        let mut node = Some(row.clone().upcast::<gtk::Widget>());
        while let Some(widget) = node {
            if widget.type_().name() == "AdwFloatingSheet" {
                widget.set_property("open", true);
                return;
            }
            node = widget.parent();
        }
    }

    fn inner_toggle(widget: &gtk::Widget) -> Option<gtk::Widget> {
        if widget.type_().name() == "GtkToggleButton" {
            return Some(widget.clone());
        }
        let mut child = widget.first_child();
        while let Some(next) = child {
            if let Some(found) = inner_toggle(&next) {
                return Some(found);
            }
            child = next.next_sibling();
        }
        None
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
