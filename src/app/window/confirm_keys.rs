//! Confirm dialog defaults.
//!
//! Enter runs the safe action, or stays on Cancel. Escape always cancels.
//! Arrow keys and Tab are the toolkit's own focus movement.

use adw::prelude::*;

/// Which response Enter runs.
pub(crate) enum ConfirmDefault {
    /// The safe action. `id` matches `add_response`.
    Main(&'static str),
    /// Leave the destructive action off Enter.
    Cancel,
}

/// Enter runs `Main`, or stays on Cancel. Escape always cancels.
pub(crate) fn apply_confirm_keys(dialog: &adw::AlertDialog, default: ConfirmDefault) {
    let id = match default {
        ConfirmDefault::Main(id) => id,
        ConfirmDefault::Cancel => "cancel",
    };
    dialog.set_default_response(Some(id));
    dialog.set_close_response("cancel");
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample(default: ConfirmDefault) -> adw::AlertDialog {
        let dialog = adw::AlertDialog::builder()
            .heading("Heading")
            .body("Body")
            .build();
        dialog.add_response("cancel", "Cancel");
        dialog.add_response("save", "Save anyway");
        apply_confirm_keys(&dialog, default);
        dialog
    }

    #[gtk::test]
    fn main_default_sets_the_main_button() {
        let _ = adw::init();
        let dialog = sample(ConfirmDefault::Main("save"));
        assert_eq!(dialog.default_response().as_deref(), Some("save"));
        assert_eq!(dialog.close_response().as_str(), "cancel");
    }

    #[gtk::test]
    fn cancel_default_sets_cancel() {
        let _ = adw::init();
        let dialog = sample(ConfirmDefault::Cancel);
        assert_eq!(dialog.default_response().as_deref(), Some("cancel"));
        assert_eq!(dialog.close_response().as_str(), "cancel");
    }
}
