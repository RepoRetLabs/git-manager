//! Preferences rows for app-wide ignore rules.

use std::cell::RefCell;
use std::rc::Rc;

use adw::prelude::*;
use gtk::gio;
use gtk::prelude::{ButtonExt, EditableExt, WidgetExt};

use super::{
    assemble, last_ignore_toast, IGNORE_GROUP_DESCRIPTION, IGNORE_GROUP_TITLE,
    PREFERENCES_PAGE_TITLE,
};

fn lock_rules() -> std::sync::MutexGuard<'static, ()> {
    crate::worktree::app_ignore::snapshot_test_lock()
}

fn settings() -> gio::Settings {
    crate::settings::prepare_schema();
    let settings = crate::settings::load().expect("schema");
    crate::settings::reset_global_ignore_rules(&settings).expect("reset");
    crate::worktree::app_ignore::set_snapshot(crate::worktree::app_ignore::default_rules());
    settings
}

fn dialog_for(settings: &gio::Settings) -> adw::PreferencesDialog {
    let window = gtk::Window::new();
    assemble(&window, Some(settings), Rc::new(|| {}))
}

fn walk(widget: &gtk::Widget, visit: &mut dyn FnMut(&gtk::Widget)) {
    visit(widget);
    let mut child = widget.first_child();
    while let Some(node) = child {
        walk(&node, visit);
        child = node.next_sibling();
    }
}

fn surface(dialog: &adw::PreferencesDialog) -> gtk::Widget {
    dialog
        .visible_page()
        .map(|page| page.upcast())
        .unwrap_or_else(|| dialog.clone().upcast())
}

fn find_group(dialog: &adw::PreferencesDialog) -> Option<adw::PreferencesGroup> {
    let found = Rc::new(RefCell::new(None));
    walk(&surface(dialog), &mut |widget| {
        if let Some(group) = widget.downcast_ref::<adw::PreferencesGroup>() {
            if group.title().as_str() == IGNORE_GROUP_TITLE {
                *found.borrow_mut() = Some(group.clone());
            }
        }
    });
    let group = found.borrow().clone();
    group
}

fn find_named(dialog: &adw::PreferencesDialog, name: &str) -> Option<gtk::Widget> {
    let found = Rc::new(RefCell::new(None));
    walk(&surface(dialog), &mut |widget| {
        if widget.widget_name() == name {
            *found.borrow_mut() = Some(widget.clone());
        }
    });
    found.replace(None)
}

fn rule_titles(dialog: &adw::PreferencesDialog) -> Vec<String> {
    let titles = Rc::new(RefCell::new(Vec::new()));
    walk(&surface(dialog), &mut |widget| {
        if widget.has_css_class("app-ignore-rule") {
            if let Some(row) = widget.downcast_ref::<adw::ActionRow>() {
                titles.borrow_mut().push(row.title().to_string());
            }
        }
    });
    titles.replace(Vec::new())
}

fn page_title(dialog: &adw::PreferencesDialog) -> String {
    dialog
        .visible_page()
        .map(|page| page.title().to_string())
        .unwrap_or_default()
}

fn entry(dialog: &adw::PreferencesDialog) -> adw::EntryRow {
    let found = Rc::new(RefCell::new(None));
    walk(&surface(dialog), &mut |widget| {
        if widget.has_css_class("app-ignore-add") {
            if let Some(row) = widget.downcast_ref::<adw::EntryRow>() {
                *found.borrow_mut() = Some(row.clone());
            }
        }
    });
    let row = found.borrow().clone();
    row.expect("add rule")
}

fn group_list(group: &adw::PreferencesGroup) -> gtk::ListBox {
    let found = Rc::new(RefCell::new(None));
    walk(group.upcast_ref(), &mut |widget| {
        if found.borrow().is_some() {
            return;
        }
        if let Some(list) = widget.downcast_ref::<gtk::ListBox>() {
            *found.borrow_mut() = Some(list.clone());
        }
    });
    let list = {
        let borrowed = found.borrow();
        borrowed.clone()
    };
    list.expect("group list")
}

fn assert_entry_is_last_row(dialog: &adw::PreferencesDialog) {
    let group = find_group(dialog).expect("ignore group");
    let list = group_list(&group);
    let mut child = list.first_child();
    let mut last = None;
    while let Some(node) = child {
        last = Some(node.clone());
        child = node.next_sibling();
    }
    let last = last.expect("rows");
    assert!(
        last.downcast_ref::<adw::EntryRow>()
            .is_some_and(|row| row.has_css_class("app-ignore-add")),
        "the add row is the last row"
    );
    let add = entry(dialog);
    assert_eq!(add.parent().as_ref(), Some(list.upcast_ref()));
    let note = caption(dialog);
    assert!(note.ancestor(gtk::ListBox::static_type()).is_none());
    assert!(note
        .ancestor(adw::PreferencesGroup::static_type())
        .is_some());
    assert_eq!(list.next_sibling().as_ref(), Some(note.upcast_ref()));
}

fn apply_text(row: &adw::EntryRow, text: &str) {
    row.set_text(text);
    row.emit_by_name::<()>("apply", &[]);
}

fn click_remove(dialog: &adw::PreferencesDialog, title: &str) {
    let button = Rc::new(RefCell::new(None));
    walk(&surface(dialog), &mut |widget| {
        if !widget.has_css_class("app-ignore-rule") {
            return;
        }
        let Some(row) = widget.downcast_ref::<adw::ActionRow>() else {
            return;
        };
        if row.title().as_str() != title {
            return;
        }
        let row_widget = widget.clone();
        walk(&row_widget, &mut |child| {
            if let Some(found) = child.downcast_ref::<gtk::Button>() {
                if found.tooltip_text().as_deref() == Some("Remove rule") {
                    *button.borrow_mut() = Some(found.clone());
                }
            }
        });
    });
    let button = button.borrow().clone().expect("remove");
    button.emit_clicked();
}

fn caption(dialog: &adw::PreferencesDialog) -> gtk::Label {
    find_named(dialog, "app-ignore-caption")
        .expect("caption")
        .downcast()
        .expect("label")
}

fn reset(dialog: &adw::PreferencesDialog) -> gtk::Button {
    find_named(dialog, "app-ignore-reset")
        .expect("reset")
        .downcast()
        .expect("button")
}

#[gtk::test]
fn preferences_rules_group() {
    let _windows = crate::test_support::window_permit();
    let _lock = lock_rules();
    let settings = settings();
    let dialog = dialog_for(&settings);
    assert_eq!(page_title(&dialog), PREFERENCES_PAGE_TITLE);
    let search_group = Rc::new(RefCell::new(None));
    let search_switch = Rc::new(RefCell::new(None));
    walk(&surface(&dialog), &mut |widget| {
        if let Some(group) = widget.downcast_ref::<adw::PreferencesGroup>() {
            if group.title().as_str() == "Repository search" {
                *search_group.borrow_mut() = Some(group.clone());
            }
        }
        if let Some(row) = widget.downcast_ref::<adw::SwitchRow>() {
            if row.title().as_str() == "Sort automatically" {
                *search_switch.borrow_mut() = Some(row.clone());
            }
        }
    });
    let search_group = search_group.borrow().clone();
    let search_switch = search_switch.borrow().clone();
    let schema = include_str!("../../data/io.github.gitmanager.GitManager.gschema.xml");
    let schema_key = schema
        .split("name=\"repo-search-auto-sort\"")
        .nth(1)
        .unwrap_or("");
    assert!(
        search_group.is_some()
            && search_switch.as_ref().is_some_and(|row| {
                row.is_active()
                    && row.subtitle().as_deref()
                        == Some(
                            "Choosing a search field sets the list order. A column title sets the order and turns this off.",
                        )
            })
            && schema_key.contains("<default>true</default>"),
        "Repository search offers Sort automatically"
    );
    assert_eq!(
        dialog.visible_page().expect("page").icon_name().as_deref(),
        Some("emblem-system-symbolic")
    );
    assert_eq!(
        IGNORE_GROUP_DESCRIPTION,
        "Git Manager ignores these paths in every repository. Your Git settings and .gitignore files aren't changed."
    );
    let group = find_group(&dialog);
    assert!(group.is_some(), "ignore group is missing");
    let group = group.unwrap();
    assert_eq!(
        group.description().as_deref(),
        Some(IGNORE_GROUP_DESCRIPTION)
    );
    assert_eq!(
        rule_titles(&dialog),
        crate::worktree::app_ignore::default_rules()
    );
    let default_row = Rc::new(RefCell::new(None));
    walk(&surface(&dialog), &mut |widget| {
        if widget.has_css_class("app-ignore-rule") {
            if let Some(row) = widget.downcast_ref::<adw::ActionRow>() {
                if row.title().as_str() == ".git-mgr/log/" {
                    assert!(row.has_css_class("rule-row"));
                    assert!(!row.has_css_class("monospace"));
                    assert!(super::RULE_ROW_CSS.contains("row.rule-row .title"));
                    assert!(!super::RULE_ROW_CSS.contains("subtitle"));
                    assert_eq!(row.subtitle().as_deref(), Some("Default"));
                    *default_row.borrow_mut() = Some(row.clone());
                }
            }
        }
    });
    assert!(default_row.borrow().is_some(), "default row");
    let row = entry(&dialog);
    assert_eq!(row.title().as_str(), "Add rule");
    assert_entry_is_last_row(&dialog);
    apply_text(&row, "*.tmp");
    let mut with_tmp = crate::worktree::app_ignore::default_rules();
    with_tmp.push("*.tmp".to_string());
    assert_eq!(
        crate::settings::global_ignore_rules(Some(&settings)),
        with_tmp
    );
    assert!(rule_titles(&dialog).contains(&"*.tmp".to_string()));
    click_remove(&dialog, "*.tmp");
    assert_eq!(
        crate::settings::global_ignore_rules(Some(&settings)),
        crate::worktree::app_ignore::default_rules()
    );
}

#[gtk::test]
fn undo_toast_remove_restores_the_rule() {
    let _windows = crate::test_support::window_permit();
    let _lock = lock_rules();
    let settings = settings();
    let dialog = dialog_for(&settings);
    click_remove(&dialog, ".git-mgr/log/");
    assert_eq!(
        crate::settings::global_ignore_rules(Some(&settings)),
        vec!["*.git-mgr-tmp-*".to_string()]
    );
    let toast = last_ignore_toast().expect("toast");
    assert_eq!(toast.title().as_deref(), Some("Rule removed"));
    assert_eq!(toast.button_label().as_deref(), Some("Undo"));
    assert_eq!(toast.timeout(), 30);
    toast.emit_by_name::<()>("button-clicked", &[]);
    assert_eq!(
        crate::settings::global_ignore_rules(Some(&settings)),
        crate::worktree::app_ignore::default_rules()
    );
}

#[gtk::test]
fn undo_toast_reset_restores_the_list() {
    let _windows = crate::test_support::window_permit();
    let _lock = lock_rules();
    let settings = settings();
    let dialog = dialog_for(&settings);
    apply_text(&entry(&dialog), "*.tmp");
    let before = crate::settings::global_ignore_rules(Some(&settings));
    assert_eq!(before.len(), 3);
    reset(&dialog).emit_clicked();
    assert_eq!(
        crate::settings::global_ignore_rules(Some(&settings)),
        crate::worktree::app_ignore::default_rules()
    );
    let toast = last_ignore_toast().expect("toast");
    assert_eq!(toast.title().as_deref(), Some("Rules reset"));
    assert_eq!(toast.button_label().as_deref(), Some("Undo"));
    assert_eq!(toast.timeout(), 30);
    toast.emit_by_name::<()>("button-clicked", &[]);
    assert_eq!(
        crate::settings::global_ignore_rules(Some(&settings)),
        before
    );
}

#[gtk::test]
fn reset_sensitive_only_off_default() {
    let _windows = crate::test_support::window_permit();
    let _lock = lock_rules();
    let settings = settings();
    let dialog = dialog_for(&settings);
    let button = reset(&dialog);
    assert!(!button.is_sensitive());
    apply_text(&entry(&dialog), "*.tmp");
    assert!(reset(&dialog).is_sensitive());
    reset(&dialog).emit_clicked();
    assert!(!reset(&dialog).is_sensitive());
}

#[gtk::test]
fn add_rule_keeps_text_and_shows_caption() {
    let _windows = crate::test_support::window_permit();
    let _lock = lock_rules();
    let settings = settings();
    let dialog = dialog_for(&settings);
    let row = entry(&dialog);
    apply_text(&row, "!");
    assert_eq!(row.text().as_str(), "!");
    assert!(row.has_css_class("error"));
    let note = caption(&dialog);
    assert!(note.is_visible());
    assert_eq!(
        note.text().as_str(),
        crate::worktree::app_ignore::NEGATION_REASON
    );
    assert!(note.has_css_class("dim-label"));
    assert!(note.has_css_class("caption"));
    assert_eq!(
        crate::settings::global_ignore_rules(Some(&settings)),
        crate::worktree::app_ignore::default_rules()
    );
}

#[gtk::test]
fn duplicate_rule_says_already_in_the_list() {
    let _windows = crate::test_support::window_permit();
    let _lock = lock_rules();
    let settings = settings();
    let dialog = dialog_for(&settings);
    let row = entry(&dialog);
    apply_text(&row, "*.tmp");
    apply_text(&row, "*.tmp");
    assert_eq!(row.text().as_str(), "*.tmp");
    assert!(row.has_css_class("error"));
    assert_eq!(caption(&dialog).text().as_str(), "Already in the list.");
    let mut with_tmp = crate::worktree::app_ignore::default_rules();
    with_tmp.push("*.tmp".to_string());
    assert_eq!(
        crate::settings::global_ignore_rules(Some(&settings)),
        with_tmp
    );
}

#[gtk::test]
fn preferences_group_hidden_when_key_missing() {
    let _windows = crate::test_support::window_permit();
    if option_env!("GM_TEST_SCHEMA_DIR").is_none() {
        eprintln!("skipping preferences_group_hidden_when_key_missing: schema dir unset");
        return;
    }
    let dir = tempfile::tempdir().expect("temp");
    let xml = format!(
        r#"<?xml version="1.0" encoding="UTF-8"?>
<schemalist>
  <schema id="{}" path="/io/github/gitmanager/GitManager/">
    <key name="style-variant" type="s">
      <default>'follow'</default>
    </key>
  </schema>
</schemalist>
"#,
        crate::identity::APP_ID
    );
    std::fs::write(
        dir.path()
            .join("io.github.gitmanager.GitManager.gschema.xml"),
        xml,
    )
    .expect("xml");
    let status = std::process::Command::new("glib-compile-schemas")
        .arg(dir.path())
        .status()
        .expect("glib-compile-schemas");
    assert!(status.success());
    let source =
        gio::SettingsSchemaSource::from_directory(dir.path(), None, false).expect("source");
    let stale = crate::settings::load_from(&source).expect("stale");
    assert_eq!(
        crate::settings::global_ignore_rules(Some(&stale)),
        crate::worktree::app_ignore::default_rules()
    );
    let dialog = dialog_for(&stale);
    assert!(find_group(&dialog).is_none());
}

#[gtk::test]
fn first_edit_clears_the_refusal() {
    let _windows = crate::test_support::window_permit();
    let _lock = lock_rules();
    let settings = settings();
    let dialog = dialog_for(&settings);
    let row = entry(&dialog);
    apply_text(&row, "!");
    assert!(row.has_css_class("error"));
    let note = caption(&dialog);
    assert!(note.is_visible());
    assert_eq!(
        note.text().as_str(),
        "App rules can only add ignores. Un-ignore paths in the repo's .gitignore."
    );
    row.set_text("!x");
    assert!(
        !row.has_css_class("error"),
        "the first edit left the error class"
    );
    assert!(
        !caption(&dialog).is_visible(),
        "the first edit left the caption"
    );
    assert_eq!(caption(&dialog).text().as_str(), "");
    assert_eq!(
        crate::settings::global_ignore_rules(Some(&settings)),
        crate::worktree::app_ignore::default_rules()
    );
    row.set_text("!!");
    assert!(
        !row.has_css_class("error"),
        "an edit re-validated before apply"
    );
    assert!(!caption(&dialog).is_visible());
}

#[gtk::test]
fn entry_stays_last_row_after_reset_undo_add_and_remove() {
    let _windows = crate::test_support::window_permit();
    let _lock = lock_rules();
    let settings = settings();
    let dialog = dialog_for(&settings);
    assert_entry_is_last_row(&dialog);
    apply_text(&entry(&dialog), "*.tmp");
    assert_entry_is_last_row(&dialog);
    assert!(rule_titles(&dialog).contains(&"*.tmp".to_string()));
    click_remove(&dialog, "*.tmp");
    assert_entry_is_last_row(&dialog);
    let removed = last_ignore_toast().expect("remove toast");
    removed.emit_by_name::<()>("button-clicked", &[]);
    assert!(rule_titles(&dialog).contains(&"*.tmp".to_string()));
    assert_entry_is_last_row(&dialog);
    reset(&dialog).emit_clicked();
    assert_eq!(
        crate::settings::global_ignore_rules(Some(&settings)),
        crate::worktree::app_ignore::default_rules()
    );
    assert_entry_is_last_row(&dialog);
    let restored = last_ignore_toast().expect("reset toast");
    restored.emit_by_name::<()>("button-clicked", &[]);
    assert!(rule_titles(&dialog).contains(&"*.tmp".to_string()));
    assert_entry_is_last_row(&dialog);
}
