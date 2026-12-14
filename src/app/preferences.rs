//! `AdwPreferencesDialog`. General holds appearance, display, repository, app ignore rules, and GitHub.
//! Repository holds the projects folder, the root README pin, and **Update archives automatically**.
//! GitHub Account can block sign-in. The client ID is not shown.

use std::cell::{Cell, RefCell};
use std::fmt;
use std::path::Path;
use std::rc::Rc;

use adw::prelude::*;
use gtk::gio;
use gtk::glib;
use gtk::glib::clone;
use gtk::glib::object::IsA;
use gtk::prelude::{ButtonExt, Cast, EditableExt, WidgetExt};

use super::window::{apply_confirm_keys, ConfirmDefault};
use crate::worktree::app_ignore;

/// Page title. The dialog holds more than appearance.
pub(crate) const PREFERENCES_PAGE_TITLE: &str = "General";

/// Preferences group for rules that apply in every repository.
pub(crate) const IGNORE_GROUP_TITLE: &str = "Ignored in every repository";

/// Tells the user git files stay untouched.
pub(crate) const IGNORE_GROUP_DESCRIPTION: &str =
    "Git Manager ignores these paths in every repository. Your Git settings and .gitignore files aren't changed.";

/// Monospace on the rule title only. The Default subtitle stays in the UI font.
pub(crate) const RULE_ROW_CSS: &str = "row.rule-row .title { font-family: monospace; }\n";

const IGNORE_DEFAULT_SUBTITLE: &str = "Default";
const TOAST_RULE_REMOVED: &str = "Rule removed";
const TOAST_RULES_RESET: &str = "Rules reset";

#[cfg(test)]
thread_local! {
    static LAST_IGNORE_TOAST: RefCell<Option<adw::Toast>> = const { RefCell::new(None) };
}

#[cfg(test)]
pub(crate) fn last_ignore_toast() -> Option<adw::Toast> {
    LAST_IGNORE_TOAST.with(|slot| slot.borrow().clone())
}
use crate::recents;
use crate::settings::{
    self, KEY_APP_SUCCESS_SOUND, KEY_AUTO_HIDE_YAML_FRONT_MATTER, KEY_GITHUB_ACCOUNT,
    KEY_OPEN_TOOLS_WHEN_WIDE, KEY_PIN_ROOT_README, KEY_REPO_SEARCH_AUTO_SORT, KEY_SHOW_INDEX,
    KEY_SHOW_LINE_NUMBERS, KEY_STOP_AUTOMATIC_ARCHIVE_UPDATES, KEY_WRAP_TEXT,
};

/// Present preferences. Theme light/dark/follow lives on the primary menu.
/// `on_sign_out` clears a GitHub session when GitHub Account is turned off.
pub fn present(
    parent: &impl IsA<gtk::Widget>,
    settings: Option<&gio::Settings>,
    on_sign_out: Rc<dyn Fn()>,
) {
    assemble(parent, settings, on_sign_out).present(Some(parent));
}

pub(crate) fn assemble(
    parent: &impl IsA<gtk::Widget>,
    settings: Option<&gio::Settings>,
    on_sign_out: Rc<dyn Fn()>,
) -> adw::PreferencesDialog {
    let dialog = adw::PreferencesDialog::new();
    dialog.add_css_class("preferences");
    install_rule_row_css();

    let page = adw::PreferencesPage::builder()
        .title(PREFERENCES_PAGE_TITLE)
        .icon_name("emblem-system-symbolic")
        .build();

    let theme = adw::PreferencesGroup::builder()
        .title("Appearance")
        .description("Light, Dark, and Follow System are in the primary menu.")
        .build();
    page.add(&theme);

    let display = adw::PreferencesGroup::builder().title("Display").build();
    let line_numbers = adw::SwitchRow::builder()
        .title("Display Line Numbers")
        .subtitle("Show line numbers next to each line")
        .build();
    bind_switch_row(settings, KEY_SHOW_LINE_NUMBERS, &line_numbers, false);
    display.add(&line_numbers);
    let show_index = adw::SwitchRow::builder()
        .title("Show Index")
        .subtitle("Heading list beside markdown Viewer and Split (header button or Ctrl+M)")
        .build();
    bind_switch_row(settings, KEY_SHOW_INDEX, &show_index, false);
    display.add(&show_index);
    let hide_yaml = adw::SwitchRow::builder()
        .title("Auto-hide YAML frontmatter")
        .subtitle(
            "Open a markdown preview with a leading --- block hidden. The file is not changed.",
        )
        .tooltip_text("Auto-hide YAML frontmatter")
        .build();
    bind_switch_row(settings, KEY_AUTO_HIDE_YAML_FRONT_MATTER, &hide_yaml, false);
    display.add(&hide_yaml);
    let wrap_lines = adw::SwitchRow::builder()
        .title("Wrap Lines Automatically")
        .build();
    bind_switch_row(settings, KEY_WRAP_TEXT, &wrap_lines, false);
    display.add(&wrap_lines);
    let open_tools_wide = adw::SwitchRow::builder()
        .title("Open Tools on a wide window")
        .subtitle(
            "When the file area fits the document column three times, open Tools beside the document.",
        )
        .build();
    bind_switch_row(settings, KEY_OPEN_TOOLS_WHEN_WIDE, &open_tools_wide, false);
    display.add(&open_tools_wide);
    let success_sound = adw::SwitchRow::builder()
        .title("Sound for successful app tasks")
        .subtitle("Play a sound after a successful clone or archive.")
        .build();
    bind_switch_row(settings, KEY_APP_SUCCESS_SOUND, &success_sound, false);
    display.add(&success_sound);
    page.add(&display);

    let repository = adw::PreferencesGroup::builder().title("Repository").build();
    let pin_readme = adw::SwitchRow::builder()
        .title("Pin root README.md")
        .subtitle("Pin README.md at the repository root in Worklist when a repository opens")
        .build();
    bind_switch_row(settings, KEY_PIN_ROOT_README, &pin_readme, false);
    let stop_auto = adw::SwitchRow::builder()
        .title("Update archives automatically")
        .subtitle("The default for every repository. A repository's menu can override it. An existing archive updates 10 seconds after a commit or push, and after two quiet minutes when it is out of date.")
        .build();
    bind_switch_row(
        settings,
        KEY_STOP_AUTOMATIC_ARCHIVE_UPDATES,
        &stop_auto,
        true,
    );
    if let Some(settings) = settings {
        if settings::key_ready(settings, settings::KEY_PROJECTS_FOLDER) {
            add_projects_folder(&repository, parent.as_ref(), settings, &dialog);
        }
    }
    repository.add(&pin_readme);
    repository.add(&stop_auto);
    page.add(&repository);

    let search = adw::PreferencesGroup::builder()
        .title("Repository search")
        .build();
    let auto_sort = adw::SwitchRow::builder()
        .title("Sort automatically")
        .subtitle(
            "Choosing a search field sets the list order. A column title sets the order and turns this off.",
        )
        .build();
    bind_switch_row(settings, KEY_REPO_SEARCH_AUTO_SORT, &auto_sort, false);
    search.add(&auto_sort);
    page.add(&search);

    if let Some(settings) =
        settings.filter(|settings| settings::key_ready(settings, settings::KEY_GLOBAL_IGNORE_RULES))
    {
        let ignore = adw::PreferencesGroup::builder()
            .title(IGNORE_GROUP_TITLE)
            .description(IGNORE_GROUP_DESCRIPTION)
            .build();
        add_global_ignore_rules(&ignore, settings, &dialog);
        page.add(&ignore);
    }

    let github = adw::PreferencesGroup::builder().title("GitHub").build();
    let account = adw::SwitchRow::builder()
        .title("GitHub Account")
        .subtitle("Turn off to sign out and block sign-in.")
        .active(settings::github_account_enabled(settings))
        .build();
    if let Some(settings) =
        settings.filter(|settings| settings::key_ready(settings, KEY_GITHUB_ACCOUNT))
    {
        wire_github_account(&account, parent.as_ref(), settings, &dialog, &on_sign_out);
    } else {
        account.set_visible(false);
    }
    github.add(&account);
    page.add(&github);

    dialog.add(&page);
    dialog
}

fn bind_switch_row(
    settings: Option<&gio::Settings>,
    key: &str,
    row: &adw::SwitchRow,
    invert: bool,
) {
    let bound = settings
        .is_some_and(|settings| settings::bind_active(settings, key, row, "active", invert));
    if !bound {
        row.set_visible(false);
    }
}

fn report_save(dialog: &adw::PreferencesDialog, err: &impl fmt::Display) {
    dialog.add_toast(adw::Toast::new(&err.to_string()));
}

fn wire_github_account(
    row: &adw::SwitchRow,
    parent: &gtk::Widget,
    settings: &gio::Settings,
    dialog: &adw::PreferencesDialog,
    on_sign_out: &Rc<dyn Fn()>,
) {
    let guard = Rc::new(Cell::new(false));
    row.connect_active_notify(clone!(
        #[strong]
        parent,
        #[strong]
        settings,
        #[strong]
        dialog,
        #[strong]
        on_sign_out,
        #[strong]
        guard,
        move |row| {
            if guard.get() {
                return;
            }
            if row.is_active() {
                if let Err(err) = settings::set_github_account(&settings, true) {
                    report_save(&dialog, &err);
                    guard.set(true);
                    row.set_active(false);
                    guard.set(false);
                }
                return;
            }
            if settings::load_github_login(Some(&settings)).is_empty() {
                if let Err(err) = settings::set_github_account(&settings, false) {
                    report_save(&dialog, &err);
                    guard.set(true);
                    row.set_active(true);
                    guard.set(false);
                }
                return;
            }
            confirm_github_account_off(&parent, &settings, &dialog, row, &guard, &on_sign_out);
        }
    ));
}

pub(crate) fn build_sign_out_dialog() -> adw::AlertDialog {
    let ask = adw::AlertDialog::builder()
        .heading("Sign out of GitHub?")
        .body("Turning off GitHub Account signs you out.")
        .build();
    ask.add_response("cancel", "Cancel");
    ask.add_response("sign-out", "Sign out");
    ask.set_response_appearance("sign-out", adw::ResponseAppearance::Destructive);
    apply_confirm_keys(&ask, ConfirmDefault::Cancel);
    ask
}

fn confirm_github_account_off(
    parent: &gtk::Widget,
    settings: &gio::Settings,
    dialog: &adw::PreferencesDialog,
    row: &adw::SwitchRow,
    guard: &Rc<Cell<bool>>,
    on_sign_out: &Rc<dyn Fn()>,
) {
    let ask = build_sign_out_dialog();
    let window = parent
        .root()
        .and_then(|root| root.downcast::<gtk::Window>().ok());
    ask.connect_response(
        None,
        clone!(
            #[strong]
            settings,
            #[strong]
            dialog,
            #[strong]
            row,
            #[strong]
            guard,
            #[strong]
            on_sign_out,
            move |_, response| {
                if response == "sign-out" {
                    on_sign_out();
                    if let Err(err) = settings::set_github_account(&settings, false) {
                        report_save(&dialog, &err);
                        guard.set(true);
                        row.set_active(true);
                        guard.set(false);
                    }
                    return;
                }
                guard.set(true);
                row.set_active(true);
                guard.set(false);
            }
        ),
    );
    ask.present(window.as_ref());
}

fn show_ignore_toast(dialog: &adw::PreferencesDialog, title: &str, undo: Rc<dyn Fn()>) {
    let toast = adw::Toast::new(title);
    toast.set_button_label(Some("Undo"));
    toast.set_timeout(30);
    toast.connect_button_clicked(move |_| undo());
    #[cfg(test)]
    LAST_IGNORE_TOAST.with(|slot| *slot.borrow_mut() = Some(toast.clone()));
    dialog.add_toast(toast);
}

fn detach_rule_rows(group: &adw::PreferencesGroup) {
    let mut child = group.first_child();
    let mut found = Vec::new();
    while let Some(node) = child {
        let next = node.next_sibling();
        if node.has_css_class("app-ignore-rule") {
            found.push(node);
        }
        child = next;
    }
    for node in found {
        group.remove(&node);
    }
}

fn install_rule_row_css() {
    use std::sync::Once;
    static ONCE: Once = Once::new();
    ONCE.call_once(|| {
        let provider = gtk::CssProvider::new();
        provider.load_from_string(RULE_ROW_CSS);
        let Some(display) = gtk::gdk::Display::default() else {
            return;
        };
        gtk::style_context_add_provider_for_display(
            &display,
            &provider,
            gtk::STYLE_PROVIDER_PRIORITY_APPLICATION,
        );
    });
}

fn clear_rule_refusal(row: &adw::EntryRow, caption: &gtk::Label) {
    row.remove_css_class("error");
    caption.set_label("");
    caption.set_visible(false);
}

/// The caption sits on the group, after the card, so it is not a list row.
fn place_caption_under_card(group: &adw::PreferencesGroup, caption: &gtk::Label) {
    let Some(list) = list_box_in(group.upcast_ref()) else {
        return;
    };
    let Some(parent) = list.parent() else {
        return;
    };
    caption.insert_after(&parent, Some(&list));
}

fn list_box_in(widget: &gtk::Widget) -> Option<gtk::ListBox> {
    if let Some(list) = widget.downcast_ref::<gtk::ListBox>() {
        return Some(list.clone());
    }
    let mut child = widget.first_child();
    while let Some(node) = child {
        if let Some(list) = list_box_in(&node) {
            return Some(list);
        }
        child = node.next_sibling();
    }
    None
}

fn add_global_ignore_rules(
    group: &adw::PreferencesGroup,
    settings: &gio::Settings,
    dialog: &adw::PreferencesDialog,
) {
    let entry = adw::EntryRow::builder().title("Add rule").build();
    entry.set_show_apply_button(true);
    entry.add_css_class("app-ignore-add");
    let caption = gtk::Label::builder()
        .halign(gtk::Align::Start)
        .xalign(0.0)
        .wrap(true)
        .visible(false)
        .margin_top(6)
        .margin_bottom(12)
        .margin_start(12)
        .margin_end(12)
        .css_classes(["caption", "dim-label"])
        .build();
    caption.set_widget_name("app-ignore-caption");
    place_caption_under_card(group, &caption);
    let reset = gtk::Button::builder()
        .label("Reset")
        .css_classes(["flat"])
        .valign(gtk::Align::Center)
        .build();
    reset.set_widget_name("app-ignore-reset");
    group.set_header_suffix(Some(&reset));

    let paint: Rc<RefCell<Option<Rc<dyn Fn()>>>> = Rc::new(RefCell::new(None));
    let paint_slot = Rc::downgrade(&paint);
    let group_slot = group.downgrade();
    let settings = settings.clone();
    let dialog = dialog.clone();
    let paint_settings = settings.clone();
    let paint_dialog = dialog.downgrade();
    let paint_reset = reset.clone();
    let paint_entry = entry.clone();
    *paint.borrow_mut() = Some(Rc::new(move || {
        let Some(group) = group_slot.upgrade() else {
            return;
        };
        let Some(paint_dialog) = paint_dialog.upgrade() else {
            return;
        };
        let redraw = match paint_slot.upgrade() {
            Some(slot) => {
                let borrowed = slot.borrow();
                borrowed.clone()
            }
            None => None,
        };
        detach_rule_rows(&group);
        if paint_entry.parent().is_some() {
            group.remove(&paint_entry);
        }
        let rules = settings::global_ignore_rules(Some(&paint_settings));
        paint_reset.set_sensitive(app_ignore::differs_from_default(&rules));
        for rule in rules {
            let row = adw::ActionRow::builder()
                .title(&rule)
                .activatable(false)
                .build();
            row.add_css_class("rule-row");
            row.add_css_class("app-ignore-rule");
            if app_ignore::DEFAULT_RULES.contains(&rule.as_str()) {
                row.set_subtitle(IGNORE_DEFAULT_SUBTITLE);
            }
            let remove = gtk::Button::builder()
                .icon_name("user-trash-symbolic")
                .tooltip_text("Remove rule")
                .css_classes(["flat"])
                .valign(gtk::Align::Center)
                .build();
            row.add_suffix(&remove);
            let removed = rule.clone();
            let settings = paint_settings.clone();
            let dialog = paint_dialog.downgrade();
            let redraw = redraw.clone();
            remove.connect_clicked(move |_| {
                let Some(dialog) = dialog.upgrade() else {
                    return;
                };
                let before = settings::global_ignore_rules(Some(&settings));
                let next: Vec<String> = before
                    .iter()
                    .filter(|kept| *kept != &removed)
                    .cloned()
                    .collect();
                if let Err(err) = settings::store_global_ignore_rules(&settings, &next) {
                    report_save(&dialog, &err);
                    return;
                }
                if let Some(redraw) = redraw.clone() {
                    redraw();
                }
                let undo_settings = settings.clone();
                let undo_dialog = dialog.downgrade();
                let undo_redraw = redraw.clone();
                let undo_list = before;
                show_ignore_toast(
                    &dialog,
                    TOAST_RULE_REMOVED,
                    Rc::new(move || {
                        let Some(undo_dialog) = undo_dialog.upgrade() else {
                            return;
                        };
                        if let Err(err) =
                            settings::store_global_ignore_rules(&undo_settings, &undo_list)
                        {
                            report_save(&undo_dialog, &err);
                            return;
                        }
                        if let Some(undo_redraw) = undo_redraw.clone() {
                            undo_redraw();
                        }
                    }),
                );
            });
            group.add(&row);
        }
        group.add(&paint_entry);
    }));
    if let Some(paint) = paint.borrow().clone() {
        paint();
    }

    entry.connect_apply(clone!(
        #[strong]
        settings,
        #[strong]
        dialog,
        #[strong]
        caption,
        #[strong]
        paint,
        move |row| {
            let current = settings::global_ignore_rules(Some(&settings));
            match app_ignore::validate_addition(&current, row.text().as_str()) {
                Ok(rule) => {
                    clear_rule_refusal(row, &caption);
                    let mut next = current;
                    next.push(rule);
                    if let Err(err) = settings::store_global_ignore_rules(&settings, &next) {
                        report_save(&dialog, &err);
                        return;
                    }
                    row.set_text("");
                    if let Some(paint) = paint.borrow().clone() {
                        paint();
                    }
                }
                Err(err) => {
                    row.add_css_class("error");
                    caption.set_label(&err.to_string());
                    caption.set_visible(true);
                }
            }
        }
    ));
    entry.connect_changed(clone!(
        #[strong]
        caption,
        move |row| clear_rule_refusal(row, &caption)
    ));

    reset.connect_clicked(clone!(
        #[strong]
        settings,
        #[strong]
        dialog,
        #[strong]
        paint,
        move |_| {
            let before = settings::global_ignore_rules(Some(&settings));
            if !app_ignore::differs_from_default(&before) {
                return;
            }
            if let Err(err) = settings::reset_global_ignore_rules(&settings) {
                report_save(&dialog, &err);
                return;
            }
            if let Some(paint) = paint.borrow().clone() {
                paint();
            }
            let undo_settings = settings.clone();
            let undo_dialog = dialog.clone();
            let undo_paint = paint.clone();
            show_ignore_toast(
                &dialog,
                TOAST_RULES_RESET,
                Rc::new(move || {
                    if let Err(err) = settings::store_global_ignore_rules(&undo_settings, &before) {
                        report_save(&undo_dialog, &err);
                        return;
                    }
                    if let Some(paint) = undo_paint.borrow().clone() {
                        paint();
                    }
                }),
            );
        }
    ));
}

fn add_projects_folder(
    group: &adw::PreferencesGroup,
    parent: &gtk::Widget,
    settings: &gio::Settings,
    dialog: &adw::PreferencesDialog,
) {
    let row = adw::ActionRow::builder()
        .title("Projects folder")
        .activatable(false)
        .build();
    let choose = gtk::Button::builder()
        .label("Choose")
        .valign(gtk::Align::Center)
        .build();
    let clear = gtk::Button::builder()
        .label("Clear")
        .valign(gtk::Align::Center)
        .build();
    row.add_suffix(&choose);
    row.add_suffix(&clear);

    let refresh: Rc<dyn Fn()> = Rc::new({
        let row = row.clone();
        let clear = clear.clone();
        let settings = settings.clone();
        move || match settings::load_projects_folder(Some(&settings)) {
            Some(path) => {
                row.set_subtitle(&recents::display_path(&path));
                clear.set_sensitive(true);
            }
            None => {
                row.set_subtitle("Not set");
                clear.set_sensitive(false);
            }
        }
    });
    refresh();

    let parent = parent.clone();
    choose.connect_clicked(clone!(
        #[strong]
        parent,
        #[strong]
        settings,
        #[strong]
        dialog,
        #[strong]
        refresh,
        move |_| pick_projects_folder(&parent, &settings, &dialog, &refresh)
    ));
    clear.connect_clicked(clone!(
        #[strong]
        settings,
        #[strong]
        refresh,
        #[strong]
        dialog,
        move |_| {
            if let Err(err) = settings::store_projects_folder(Some(&settings), None) {
                report_save(&dialog, &err);
                return;
            }
            refresh();
        }
    ));

    group.add(&row);
}

fn pick_projects_folder(
    parent: &gtk::Widget,
    settings: &gio::Settings,
    dialog: &adw::PreferencesDialog,
    refresh: &Rc<dyn Fn()>,
) {
    let chooser = gtk::FileDialog::builder()
        .title("Projects Folder")
        .modal(true)
        .accept_label("Choose")
        .build();
    let window = parent
        .root()
        .and_then(|root| root.downcast::<gtk::Window>().ok());
    chooser.select_folder(
        window.as_ref(),
        gio::Cancellable::NONE,
        clone!(
            #[strong]
            settings,
            #[strong]
            dialog,
            #[strong]
            refresh,
            move |result| {
                match result {
                    Ok(file) => match file.path() {
                        Some(path) => apply_projects_folder(&path, &settings, &dialog, &refresh),
                        None => {
                            dialog.add_toast(adw::Toast::new("Choose an existing local folder."))
                        }
                    },
                    Err(err) if is_dialog_dismissed(&err) => {}
                    Err(err) => dialog.add_toast(adw::Toast::new(&err.to_string())),
                }
            }
        ),
    );
}

#[cfg(test)]
#[path = "preferences_ignore_tests.rs"]
mod ignore_tests;

fn apply_projects_folder(
    path: &Path,
    settings: &gio::Settings,
    dialog: &adw::PreferencesDialog,
    refresh: &Rc<dyn Fn()>,
) {
    if settings::normalize_projects_folder(&path.to_string_lossy()).is_none() {
        dialog.add_toast(adw::Toast::new("Choose an existing local folder."));
        return;
    }
    if let Err(err) = settings::store_projects_folder(Some(settings), Some(path)) {
        report_save(dialog, &err);
        return;
    }
    refresh();
}

fn is_dialog_dismissed(err: &glib::Error) -> bool {
    err.matches(gtk::DialogError::Dismissed) || err.matches(gtk::DialogError::Cancelled)
}
