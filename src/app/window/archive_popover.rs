//! The card archive icon's own popover.
//!
//! Status with auto-update, then Archive locally or Update Archive,
//! Archive & Close, and Open Archive. Not in the ⋯ menu.

use gtk::prelude::{PopoverExt, WidgetExt};

use super::archive_freshness::ArchiveStateButton;
use super::card_archive_menu::{archive_focus_choice, ArchiveFocusTarget};

/// Pop this icon's archive menu and focus the first live row.
///
/// A hidden button does nothing. Checking or archiving leaves the action
/// rows insensitive, so focus falls on the popover.
pub(crate) fn popup(mark: &ArchiveStateButton) {
    if !mark.button.is_visible() {
        return;
    }
    mark.popover.popup();
    let menu = &mark.menu;
    let choice = archive_focus_choice(
        menu.archive.is_visible() && menu.archive.is_sensitive(),
        menu.close.is_visible() && menu.close.is_sensitive(),
        menu.open.is_visible() && menu.open.is_sensitive(),
    );
    match choice {
        ArchiveFocusTarget::Archive => {
            menu.archive.grab_focus();
        }
        ArchiveFocusTarget::Close => {
            menu.close.grab_focus();
        }
        ArchiveFocusTarget::Open => {
            menu.open.grab_focus();
        }
        ArchiveFocusTarget::Popover => {
            mark.popover.grab_focus();
        }
    }
}
