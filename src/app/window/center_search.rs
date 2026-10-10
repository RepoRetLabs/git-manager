//! Repository Center search: the header box, row scores, and visible rows.
//!
//! Lists keep their rows. A query hides rows that miss and ranks the rest.
//! The Archived section is only in the list while the query is non-empty.

use std::cell::RefCell;
use std::cmp::Ordering;
use std::collections::HashMap;
use std::path::Path;
use std::rc::Rc;

use gtk::prelude::*;

use crate::library::name_search::{self, Score};

/// Fixed width of the header search box.
pub(crate) const CATALOG_SEARCH_WIDTH: i32 = 180;

pub(crate) const SEARCH_PLACEHOLDER: &str = "Search repositories";

pub(crate) const SEARCH_TOOLTIP: &str = "Type to search. Esc clears.";

pub(crate) const ARCHIVED_HEADING: &str = "Archived";

pub(crate) const ARCHIVED_SUBTITLE: &str = "Restore to use";

const SEARCH_NAME: &str = "gm-center-search-name";
const SEARCH_INDEX: &str = "gm-center-search-index";

/// Shared query text and the scores from the last change.
#[derive(Clone)]
pub(crate) struct SearchState {
    pub(crate) query: Rc<RefCell<String>>,
    pub(crate) scores: Rc<RefCell<HashMap<String, Score>>>,
}

impl SearchState {
    #[must_use]
    pub(crate) fn new() -> Self {
        Self {
            query: Rc::new(RefCell::new(String::new())),
            scores: Rc::new(RefCell::new(HashMap::new())),
        }
    }
}

/// Placeholder line when nothing matches. Uses the typed query.
#[must_use]
pub(crate) fn empty_copy(query: &str) -> String {
    format!("No repositories match \u{201C}{query}\u{201D}")
}

/// True when the query has no words.
#[must_use]
pub(crate) fn query_is_blank(query: &str) -> bool {
    name_search::terms(query).is_empty()
}

/// Remember the name this row is ranked by. The key is the widget name.
pub(crate) fn remember_name(row: &impl IsA<gtk::Widget>, name: &str) {
    let widget = row.as_ref();
    unsafe {
        widget.set_data(SEARCH_NAME, name.to_string());
    }
}

/// Stable list order used when the query is empty.
pub(crate) fn remember_index(row: &gtk::ListBoxRow, index: u32) {
    unsafe {
        row.set_data(SEARCH_INDEX, index);
    }
}

#[must_use]
pub(crate) fn row_key(row: &gtk::ListBoxRow) -> String {
    row.widget_name().to_string()
}

#[must_use]
pub(crate) fn row_name(row: &gtk::ListBoxRow) -> String {
    let ptr = unsafe { row.data::<String>(SEARCH_NAME) };
    match ptr {
        Some(ptr) => unsafe { ptr.as_ref() }.clone(),
        None => String::new(),
    }
}

#[must_use]
fn row_index(row: &gtk::ListBoxRow) -> u32 {
    let ptr = unsafe { row.data::<u32>(SEARCH_INDEX) };
    match ptr {
        Some(ptr) => unsafe { *ptr.as_ref() },
        None => u32::MAX,
    }
}

/// A row the filter left in the list and that is not itself hidden.
///
/// `get_visible` is the row's own flag. `is_visible` is also false while a
/// parent section is hidden, which would hide every archive match before the
/// section can be shown.
#[must_use]
pub(crate) fn row_is_shown(row: &impl IsA<gtk::ListBoxRow>) -> bool {
    let row = row.upcast_ref::<gtk::ListBoxRow>();
    row.get_visible() && row.is_child_visible()
}

/// Shown, and every parent is shown. A hidden section does not take focus.
#[must_use]
pub(crate) fn row_branch_visible(row: &gtk::ListBoxRow) -> bool {
    if !row_is_shown(row) {
        return false;
    }
    let mut parent = row.parent();
    while let Some(widget) = parent {
        if !widget.is_visible() {
            return false;
        }
        parent = widget.parent();
    }
    true
}

/// Rows that pass the filter, in current list order.
#[must_use]
pub(crate) fn shown_rows(list: &gtk::ListBox) -> Vec<gtk::ListBoxRow> {
    let mut rows = Vec::new();
    let mut index = 0;
    while let Some(row) = list.row_at_index(index) {
        if row_is_shown(&row) {
            rows.push(row);
        }
        index += 1;
    }
    rows
}

#[must_use]
pub(crate) fn shown_count(list: &gtk::ListBox) -> usize {
    shown_rows(list).len()
}

#[must_use]
pub(crate) fn first_shown(list: &gtk::ListBox) -> Option<gtk::ListBoxRow> {
    shown_rows(list).into_iter().next()
}

#[must_use]
pub(crate) fn last_shown(list: &gtk::ListBox) -> Option<gtk::ListBoxRow> {
    shown_rows(list).into_iter().next_back()
}

/// Number the rows in visit order so an empty query sorts back to that order.
pub(crate) fn assign_indexes(lists: &[&gtk::ListBox]) {
    let mut index = 0u32;
    for list in lists {
        let mut row_index = 0;
        while let Some(row) = list.row_at_index(row_index) {
            remember_index(&row, index);
            index = index.saturating_add(1);
            row_index += 1;
        }
    }
}

/// One archived repository row. The widget name is the zip path.
#[must_use]
pub(crate) fn archive_row(zip: &Path) -> adw::ActionRow {
    let name = zip
        .file_stem()
        .and_then(|stem| stem.to_str())
        .unwrap_or("archive");
    let row = adw::ActionRow::builder()
        .title(name)
        .activatable(false)
        .build();
    row.set_widget_name(&zip.to_string_lossy());
    remember_name(&row, name);
    row
}

/// Install filter and sort. Both copy out of the shared cells before comparing.
pub(crate) fn bind_list(list: &gtk::ListBox, state: &SearchState) {
    let query = Rc::clone(&state.query);
    let scores = Rc::clone(&state.scores);
    list.set_filter_func(move |row| {
        let text = query.borrow().clone();
        if query_is_blank(&text) {
            return true;
        }
        let key = row_key(row);
        let matched = scores.borrow().contains_key(&key);
        matched
    });
    let query = Rc::clone(&state.query);
    let scores = Rc::clone(&state.scores);
    list.set_sort_func(move |left, right| {
        let text = query.borrow().clone();
        let left_index = row_index(left);
        let right_index = row_index(right);
        if query_is_blank(&text) {
            return gtk_order(left_index.cmp(&right_index));
        }
        let left_key = row_key(left);
        let right_key = row_key(right);
        let left_score = scores.borrow().get(&left_key).cloned();
        let right_score = scores.borrow().get(&right_key).cloned();
        let order = match (left_score, right_score) {
            (Some(left_score), Some(right_score)) => left_score
                .cmp(&right_score)
                .then(left_index.cmp(&right_index)),
            (Some(_), None) => Ordering::Less,
            (None, Some(_)) => Ordering::Greater,
            (None, None) => left_index.cmp(&right_index),
        };
        gtk_order(order)
    });
}

fn gtk_order(order: Ordering) -> gtk::Ordering {
    match order {
        Ordering::Less => gtk::Ordering::Smaller,
        Ordering::Equal => gtk::Ordering::Equal,
        Ordering::Greater => gtk::Ordering::Larger,
    }
}

/// Score every row once, store the map by widget name, then invalidate filter and sort.
pub(crate) fn publish_scores(state: &SearchState, lists: &[&gtk::ListBox], query: &str) {
    let terms = name_search::terms(query);
    let mut rows = Vec::new();
    if !terms.is_empty() {
        for list in lists {
            let mut index = 0;
            while let Some(row) = list.row_at_index(index) {
                rows.push((row_key(&row), row_name(&row)));
                index += 1;
            }
        }
    }
    let names: Vec<&str> = rows.iter().map(|(_, name)| name.as_str()).collect();
    let ranked = name_search::rank(&names, query);
    let mut next = HashMap::new();
    if !ranked.is_empty() {
        for (key, name) in rows {
            if let Some(scored) = name_search::score(&name, &terms) {
                next.insert(key, scored);
            }
        }
    }
    *state.query.borrow_mut() = query.to_string();
    *state.scores.borrow_mut() = next;
    for list in lists {
        list.invalidate_filter();
        list.invalidate_sort();
    }
}

/// The first visible repository row in section order, selected once.
///
/// `grab` is false while the search box has focus, so arrows inside the
/// text stay there.
pub(crate) fn select_first_match(lists: &[&gtk::ListBox], grab: bool) -> bool {
    let mut chosen = None;
    for list in lists {
        if let Some(row) = first_shown(list) {
            chosen = Some(((*list).clone(), row));
            break;
        }
    }
    let Some((list, row)) = chosen else {
        for list in lists {
            list.unselect_all();
        }
        return false;
    };
    for other in lists {
        if other.upcast_ref::<gtk::Widget>() != list.upcast_ref::<gtk::Widget>() {
            other.unselect_all();
        }
    }
    list.select_row(Some(&row));
    if grab {
        row.grab_focus();
    }
    true
}

/// Unmodified Escape while the box has text.
#[must_use]
pub(crate) fn escape_clears(key: gtk::gdk::Key, mods: gtk::gdk::ModifierType, text: &str) -> bool {
    if key != gtk::gdk::Key::Escape || !text.chars().any(|ch| !ch.is_whitespace()) {
        return false;
    }
    !mods.contains(gtk::gdk::ModifierType::CONTROL_MASK)
        && !mods.contains(gtk::gdk::ModifierType::ALT_MASK)
        && !mods.contains(gtk::gdk::ModifierType::SHIFT_MASK)
        && !mods.contains(gtk::gdk::ModifierType::SUPER_MASK)
}

/// Printable character with no Ctrl, Alt, or Super. Space is not included.
#[must_use]
pub(crate) fn typeahead_char(key: gtk::gdk::Key, mods: gtk::gdk::ModifierType) -> Option<char> {
    let restricting = mods.contains(gtk::gdk::ModifierType::CONTROL_MASK)
        || mods.contains(gtk::gdk::ModifierType::ALT_MASK)
        || mods.contains(gtk::gdk::ModifierType::SUPER_MASK);
    super::picker::picker_typeahead_char(key, restricting)
}

#[must_use]
pub(crate) fn focus_is_entry(focus: Option<&gtk::Widget>, entry: &gtk::SearchEntry) -> bool {
    let Some(focus) = focus else {
        return false;
    };
    let entry_widget: &gtk::Widget = entry.upcast_ref();
    focus == entry_widget || focus.is_ancestor(entry_widget) || entry_widget.is_ancestor(focus)
}

#[must_use]
pub(crate) fn focus_in_list(focus: Option<&gtk::Widget>, list: &gtk::ListBox) -> bool {
    let Some(focus) = focus else {
        return false;
    };
    let list_widget: &gtk::Widget = list.upcast_ref();
    focus == list_widget || focus.is_ancestor(list_widget)
}

/// Left, Right, Home, and End stay in the entry.
#[must_use]
pub(crate) fn entry_keeps_horizontal(key: gtk::gdk::Key) -> bool {
    matches!(
        key,
        gtk::gdk::Key::Left
            | gtk::gdk::Key::KP_Left
            | gtk::gdk::Key::Right
            | gtk::gdk::Key::KP_Right
            | gtk::gdk::Key::Home
            | gtk::gdk::Key::KP_Home
            | gtk::gdk::Key::End
            | gtk::gdk::Key::KP_End
    )
}

#[must_use]
pub(crate) fn is_space(key: gtk::gdk::Key) -> bool {
    matches!(key, gtk::gdk::Key::space | gtk::gdk::Key::KP_Space)
}

/// Insert `ch` at the cursor.
pub(crate) fn insert_char(entry: &gtk::SearchEntry, ch: char) {
    let position = entry.position();
    let mut chars: Vec<char> = entry.text().chars().collect();
    if position < 0 {
        chars.push(ch);
    } else {
        let at = (position as usize).min(chars.len());
        chars.insert(at, ch);
    }
    let next = chars.into_iter().collect::<String>();
    entry.set_text(&next);
    if position < 0 {
        entry.set_position(-1);
    } else {
        entry.set_position(position.saturating_add(1));
    }
}

/// Activate a focused button that is not the card Open or menu.
///
/// Those two are handled before this. Space uses this so it never starts a search.
#[must_use]
pub(crate) fn activate_focused_button(focus: Option<&gtk::Widget>) -> bool {
    let Some(focus) = focus else {
        return false;
    };
    let mut current = Some(focus.clone());
    while let Some(widget) = current {
        if let Some(button) = widget.downcast_ref::<gtk::Button>() {
            if button.is_sensitive() && button.is_visible() {
                button.emit_clicked();
                return true;
            }
        }
        current = widget.parent();
    }
    false
}

/// Step among visible rows only. Home and End land on the ends of that set.
#[must_use]
pub(crate) fn nudge_visible(list: &gtk::ListBox, key: gtk::gdk::Key) -> Option<gtk::ListBoxRow> {
    let rows = shown_rows(list);
    if rows.is_empty() {
        return None;
    }
    let current = list.selected_row();
    let pos = current
        .as_ref()
        .and_then(|selected| rows.iter().position(|row| row == selected));
    let next = match key {
        gtk::gdk::Key::Up | gtk::gdk::Key::KP_Up => pos.map(|index| index.saturating_sub(1)),
        gtk::gdk::Key::Down | gtk::gdk::Key::KP_Down => Some(
            pos.map(|index| (index + 1).min(rows.len() - 1))
                .unwrap_or(0),
        ),
        gtk::gdk::Key::Page_Up => Some(pos.map(|index| index.saturating_sub(8)).unwrap_or(0)),
        gtk::gdk::Key::Page_Down => Some(
            pos.map(|index| (index + 8).min(rows.len() - 1))
                .unwrap_or(0),
        ),
        gtk::gdk::Key::Home => Some(0),
        gtk::gdk::Key::End => Some(rows.len() - 1),
        _ => None,
    }?;
    rows.get(next).cloned()
}

/// Zip path stored as the archived row's widget name.
#[must_use]
pub(crate) fn archive_path(row: &gtk::ListBoxRow) -> Option<std::path::PathBuf> {
    let name = row.widget_name();
    let name = name.as_str();
    if name.is_empty() {
        return None;
    }
    Some(std::path::PathBuf::from(name))
}

/// Build the header entry. The caller packs `slot` and keeps `entry`.
#[must_use]
pub(crate) fn build_search_entry() -> (adw::Clamp, gtk::SearchEntry) {
    let entry = gtk::SearchEntry::builder()
        .placeholder_text(SEARCH_PLACEHOLDER)
        .tooltip_text(SEARCH_TOOLTIP)
        .width_request(CATALOG_SEARCH_WIDTH)
        .hexpand(true)
        .build();
    entry.set_search_delay(0);
    entry.update_property(&[gtk::accessible::Property::Label(SEARCH_PLACEHOLDER)]);
    let slot = adw::Clamp::new();
    slot.set_maximum_size(CATALOG_SEARCH_WIDTH);
    slot.set_tightening_threshold(CATALOG_SEARCH_WIDTH);
    slot.set_hexpand(false);
    slot.set_halign(gtk::Align::Center);
    slot.set_child(Some(&entry));
    (slot, entry)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn empty_copy_uses_the_typed_query() {
        assert_eq!(empty_copy("zz"), "No repositories match \u{201C}zz\u{201D}");
    }

    #[test]
    fn typeahead_skips_space_and_shortcuts() {
        let plain = gtk::gdk::ModifierType::empty();
        let ctrl = gtk::gdk::ModifierType::CONTROL_MASK;
        assert_eq!(typeahead_char(gtk::gdk::Key::a, plain), Some('a'));
        assert_eq!(typeahead_char(gtk::gdk::Key::space, plain), None);
        assert_eq!(typeahead_char(gtk::gdk::Key::o, ctrl), None);
        assert_eq!(typeahead_char(gtk::gdk::Key::Return, plain), None);
        assert!(escape_clears(gtk::gdk::Key::Escape, plain, "notes"));
        assert!(!escape_clears(gtk::gdk::Key::Escape, plain, ""));
        assert!(!escape_clears(
            gtk::gdk::Key::Escape,
            gtk::gdk::ModifierType::CONTROL_MASK | gtk::gdk::ModifierType::SHIFT_MASK,
            "notes"
        ));
    }

    #[gtk::test]
    fn publish_scores_keeps_accented_rows_by_widget_name() {
        let _ = adw::init();
        let list = gtk::ListBox::new();
        let upper = adw::ActionRow::new();
        upper.set_widget_name("upper");
        remember_name(&upper, "Ärger");
        let lower = adw::ActionRow::new();
        lower.set_widget_name("lower");
        remember_name(&lower, "ärger");
        list.append(&upper);
        list.append(&lower);
        let state = SearchState::new();
        publish_scores(&state, &[&list], "ärger");
        let scores = state.scores.borrow().clone();
        assert!(
            scores.contains_key("upper"),
            "Ärger stays under its row key"
        );
        assert!(
            scores.contains_key("lower"),
            "ärger stays under its row key"
        );
        assert_eq!(scores.len(), 2);
    }
}
