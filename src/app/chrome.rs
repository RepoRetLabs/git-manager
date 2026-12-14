//! Header tooltips, primary-menu accel items, shortcuts overlay.
//!
//! Extracted from markdown-editor helpers::tooltip_with_shortcut and
//! window.rs shortcuts / accel_item.

use gtk::gio;
use gtk::prelude::*;

/// Tooltip with the platform accelerator in parentheses (`New Window (Ctrl+N)`).
#[must_use]
pub fn tooltip_with_shortcut(label: &str, accel: &str) -> String {
    tooltip_with_shortcuts(label, &[accel])
}

/// Tooltip with one or more platform accelerators (`Sidebar (Ctrl+[, F9)`).
#[must_use]
pub fn tooltip_with_shortcuts(label: &str, accels: &[&str]) -> String {
    let mut labels = Vec::new();
    for accel in accels {
        if let Some((key, mods)) = gtk::accelerator_parse(*accel) {
            let shortcut = gtk::accelerator_get_label(key, mods);
            if !shortcut.is_empty() {
                labels.push(shortcut);
            }
        }
    }
    if labels.is_empty() {
        label.to_string()
    } else {
        format!("{label} ({})", labels.join(", "))
    }
}

#[must_use]
pub fn accel_item(label: &str, action: &str, accel: &str) -> gio::MenuItem {
    let item = gio::MenuItem::new(Some(label), Some(action));
    item.set_attribute_value("accel", Some(&accel.to_variant()));
    item
}

/// Ctrl+O while the Repository Center list has focus.
pub const SHORTCUT_CTRL_O_SUBTITLE: &str = "In Repository Center, opens the selected repository";
/// Ctrl+Shift+O opens the window, and the same chord closes it.
pub const SHORTCUT_CTRL_SHIFT_O_SUBTITLE: &str = "Opens or closes it";
/// Ctrl+Enter while Repository Center is open.
pub const SHORTCUT_CTRL_ENTER_SUBTITLE: &str = "In Repository Center, runs the card's button";

#[allow(deprecated)]
#[must_use]
pub fn shortcuts_window() -> gtk::ShortcutsWindow {
    let general = gtk::ShortcutsGroup::builder().title("General").build();
    add_shortcut(&general, "Files tab", "<Ctrl>1");
    add_shortcut(&general, "GitHub tab", "<Ctrl>2");
    add_shortcut(&general, "History tab", "<Ctrl>3");
    add_shortcut(&general, "Repository Management", "<Ctrl><Shift>g");
    add_shortcut(&general, "Pull / Push", "<Ctrl><Shift>p");
    add_shortcut(&general, "Refresh", "<Ctrl>r F5");
    add_shortcut(&general, "Create New", "<Ctrl><Shift>n");
    add_shortcut_with_subtitle(
        &general,
        "Repository list",
        "<Ctrl>O",
        Some(SHORTCUT_CTRL_O_SUBTITLE),
    );
    add_shortcut_with_subtitle(
        &general,
        "Repository Center",
        "<Ctrl><Shift>o",
        Some(SHORTCUT_CTRL_SHIFT_O_SUBTITLE),
    );
    add_shortcut_with_subtitle(
        &general,
        "Run the card's button",
        "<Ctrl>Return",
        Some(SHORTCUT_CTRL_ENTER_SUBTITLE),
    );
    add_shortcut(&general, "Sidebar", "F9 <Ctrl>bracketleft");
    add_shortcut(&general, "Tools pane", "F4 <Ctrl>bracketright");
    add_shortcut(&general, "Maximize Tools pane", "<Ctrl><Shift>braceright");
    add_shortcut(&general, "New Tools tab", "<Ctrl><Shift>t");
    add_shortcut(&general, "Close Tools tab", "<Ctrl><Shift>w");
    add_shortcut(&general, "Switch session", "<Ctrl>equal");
    add_shortcut(&general, "Tools copy", "<Ctrl><Shift>c");
    add_shortcut(&general, "Tools paste (terminal focused)", "<Ctrl><Shift>v");
    add_shortcut(&general, "Tools select all", "<Ctrl><Shift>a");
    add_shortcut(&general, "Commit", "<Ctrl>Return");
    add_shortcut(&general, "Preferences", "<Ctrl>comma");
    add_shortcut(&general, "Keyboard shortcuts", "<Ctrl>question");
    add_shortcut(&general, "Fullscreen", "F11");
    add_shortcut(&general, "Main menu", "F10");
    add_shortcut(&general, "About", "F1");
    add_shortcut(&general, "Quit", "<Ctrl>Q");
    add_shortcut(&general, "Actual size", "<Ctrl>0");
    add_shortcut(&general, "Fit", "<Ctrl>9");

    let changes = gtk::ShortcutsGroup::builder().title("GitHub").build();
    add_shortcut(&changes, "Previous file", "Up");
    add_shortcut(&changes, "Next file", "Down");
    add_shortcut(&changes, "Page up", "Page_Up");
    add_shortcut(&changes, "Page down", "Page_Down");
    add_shortcut(&changes, "First file", "Home");
    add_shortcut(&changes, "Last file", "End");
    add_shortcut(&changes, "Add to stage", "plus");
    add_shortcut(&changes, "Remove from stage", "minus");
    add_shortcut(&changes, "Stage all", "<Ctrl>plus");
    add_shortcut(&changes, "Unstage all", "<Ctrl>minus");
    add_shortcut(&changes, "Select last file", "Return");
    add_shortcut(&changes, "Deselect file", "Escape");
    add_shortcut(&changes, "Line changes", "<Ctrl>l");

    let tree = gtk::ShortcutsGroup::builder().title("Files").build();
    add_shortcut(&tree, "Previous file", "Up");
    add_shortcut(&tree, "Next file", "Down");
    add_shortcut(&tree, "Expand folder", "Right");
    add_shortcut(&tree, "Collapse folder", "Left");
    add_shortcut(&tree, "Filter files", "<Ctrl><Shift>f");
    add_shortcut(&tree, "Repository search", "<Ctrl><Alt>f");
    add_shortcut(&tree, "New file", "<Ctrl>n");
    add_shortcut(&tree, "New folder", "<Ctrl><Shift>n");
    add_shortcut(&tree, "Copy", "<Ctrl>c");
    add_shortcut(&tree, "Paste", "<Ctrl>v");
    add_shortcut(&tree, "Rename", "F2");
    add_shortcut(&tree, "Delete", "Delete");
    add_shortcut(&tree, "Save", "<Ctrl>s");
    add_shortcut(&tree, "Undo", "<Ctrl>z");
    add_shortcut(&tree, "Redo", "<Ctrl><Shift>z");
    add_shortcut(&tree, "Find", "<Ctrl>f");
    add_shortcut(&tree, "Replace", "<Ctrl>h");
    add_shortcut(&tree, "Find next", "F3");
    add_shortcut(&tree, "Viewer", "<Ctrl><Alt>1");
    add_shortcut(&tree, "Viewer + Editor", "<Ctrl><Alt>2");
    add_shortcut(&tree, "Editor", "<Ctrl><Alt>3");
    add_shortcut(&tree, "Versions", "<Ctrl><Shift>v");
    add_shortcut(&tree, "Italic", "<Ctrl>i");
    add_shortcut(&tree, "Bold", "<Ctrl>b");
    add_shortcut(&tree, "Markdown Map", "<Ctrl>m");
    add_shortcut(&tree, "Commit message", "<Ctrl>m");
    add_shortcut(&tree, "Worklist", "<Ctrl>e");
    add_shortcut(&tree, "Copy Worklist path", "<Ctrl>c");
    add_shortcut(&tree, "Pin file", "<Ctrl><Shift>period");
    add_shortcut(&tree, "Back", "<Alt>Left");
    add_shortcut(&tree, "Forward", "<Alt>Right");
    add_shortcut(&tree, "Older version", "<Alt>Left");
    add_shortcut(&tree, "Newer version", "<Alt>Right");
    add_shortcut(&tree, "Copy version into file", "Return");
    add_shortcut(&tree, "Line changes", "<Ctrl>l");

    let history = gtk::ShortcutsGroup::builder().title("History").build();
    add_shortcut(&history, "Previous commit or file", "Up");
    add_shortcut(&history, "Next commit or file", "Down");
    add_shortcut(&history, "Page up", "Page_Up");
    add_shortcut(&history, "Page down", "Page_Down");
    add_shortcut(&history, "First commit", "Home");
    add_shortcut(&history, "Last commit or file", "End");
    add_shortcut(&history, "Expand", "Right");
    add_shortcut(&history, "Collapse", "Left");
    add_shortcut(&history, "Expand or open", "Return");
    add_shortcut(&history, "Deselect or collapse", "Escape");
    add_shortcut(&history, "Line changes", "<Ctrl>l");

    let section = gtk::ShortcutsSection::builder()
        .section_name("shortcuts")
        .build();
    section.add_group(&general);
    section.add_group(&tree);
    section.add_group(&changes);
    section.add_group(&history);

    let window = gtk::ShortcutsWindow::builder().modal(true).build();
    window.add_section(&section);
    window
}

#[allow(deprecated)]
fn add_shortcut(group: &gtk::ShortcutsGroup, title: &str, accel: &str) {
    add_shortcut_with_subtitle(group, title, accel, None);
}

#[allow(deprecated)]
fn add_shortcut_with_subtitle(
    group: &gtk::ShortcutsGroup,
    title: &str,
    accel: &str,
    subtitle: Option<&str>,
) {
    let mut shortcut = gtk::ShortcutsShortcut::builder()
        .title(title)
        .accelerator(accel);
    if let Some(subtitle) = subtitle {
        shortcut = shortcut.subtitle(subtitle);
    }
    group.add_shortcut(&shortcut.build());
}

#[cfg(test)]
mod tests {
    #[test]
    fn shortcuts_overlay_names_both_ctrl_o_uses() {
        let src = include_str!("chrome.rs");
        let list = src
            .find("\"Repository list\"")
            .expect("repository list shortcut");
        let center = src[list..]
            .find("\"Repository Center\"")
            .expect("repository center shortcut");
        let list_body = &src[list..list + center];
        assert!(list_body.contains("SHORTCUT_CTRL_O_SUBTITLE"));
        assert!(src.contains("In Repository Center, opens the selected repository"));
        let center_at = list + center;
        let center_body = &src[center_at..center_at + 220];
        assert!(center_body.contains("SHORTCUT_CTRL_SHIFT_O_SUBTITLE"));
        assert!(src.contains("Opens or closes it"));
        assert!(src.contains("\"Repository list\""));
        assert!(src.contains("\"Repository Center\""));
    }

    #[test]
    fn shortcuts_overlay_lists_ctrl_enter() {
        let src = include_str!("chrome.rs");
        let title = src
            .find("\"Run the card's button\"")
            .expect("card button shortcut");
        let accel = src[title..].find("\"<Ctrl>Return\"").expect("ctrl return");
        assert!(accel < 80);
        assert!(src.contains("SHORTCUT_CTRL_ENTER_SUBTITLE"));
        assert_eq!(
            super::SHORTCUT_CTRL_ENTER_SUBTITLE,
            "In Repository Center, runs the card's button"
        );
    }
}
