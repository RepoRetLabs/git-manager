//! System handler for a jailed preview file or an allowed URI.
//!
//! Scheme checks and the repo jail stay in [`crate::preview::safety`].
//! Tests record the address and do not ask the system to open it.

use std::path::Path;
use std::rc::Rc;

#[cfg(test)]
use std::cell::RefCell;

use gtk::gio;
use gtk::gio::prelude::FileExt;
use gtk::prelude::{Cast, WidgetExt};

use adw::prelude::{AdwDialogExt, AlertDialogExt};

use crate::preview::safety::{classify_open_file, OpenClass, OpenHold};

/// Copy and responses for the system-open confirm. Hold has no launch response.
pub(crate) struct OpenPrompt {
    pub heading: String,
    pub body: String,
    /// `"open"` when the dialog may hand the file to the OS. `None` on Hold.
    pub launch_response: Option<&'static str>,
    /// A text Hold file can still open in the editor. This does not launch.
    pub editor_response: bool,
}

/// Prompt for `file_name`. The dialog builder uses this. It does not launch.
pub(crate) fn open_prompt(file_name: &str, class: OpenClass) -> OpenPrompt {
    let name = if file_name.is_empty() {
        "this file"
    } else {
        file_name
    };
    match class {
        OpenClass::Open => OpenPrompt {
            heading: format!("Open {name}?"),
            body: "Another application will open this file. Git Manager does not run it."
                .to_string(),
            launch_response: Some("open"),
            editor_response: false,
        },
        OpenClass::Hold(flag) => OpenPrompt {
            heading: format!("{name} was held"),
            body: format!(
                "This file has a {}. Git Manager will not open it in another application.",
                hold_label(flag)
            ),
            launch_response: None,
            editor_response: flag != OpenHold::Elf,
        },
    }
}

fn hold_label(flag: OpenHold) -> &'static str {
    match flag {
        OpenHold::Executable => "executable bit",
        OpenHold::Desktop => "desktop entry",
        OpenHold::Shebang => "shebang",
        OpenHold::Elf => "ELF program",
        OpenHold::DesktopExec => "desktop Exec line",
    }
}

/// Confirm dialog. Cancel is the default. Hold has no Open response.
/// This does not call the launcher.
pub(crate) fn open_confirm_dialog(
    file_name: &str,
    class: OpenClass,
    allow_editor: bool,
) -> adw::AlertDialog {
    let mut prompt = open_prompt(file_name, class);
    if !allow_editor {
        prompt.editor_response = false;
    }
    let dialog = adw::AlertDialog::builder()
        .heading(&prompt.heading)
        .body(&prompt.body)
        .build();
    dialog.add_response("cancel", "Cancel");
    if prompt.editor_response {
        dialog.add_response("editor", "Open in editor");
    }
    if prompt.launch_response == Some("open") {
        dialog.add_response("open", "Open");
    }
    dialog.set_default_response(Some("cancel"));
    dialog.set_close_response("cancel");
    dialog
}

/// Open a jailed preview file with the system handler.
///
/// The raster too-large page is the caller. A **Hold** file and a symlink
/// that leaves the worktree return without a launch. Tests record the
/// address through [`launch_allowed_uri`] and do not ask the system to open it.
pub(crate) fn launch_jailed_file(parent: Option<&gtk::Window>, workdir: &Path, rel: &Path) {
    let Ok(abs) = crate::workdir::jail_open_abs(workdir, rel) else {
        return;
    };
    if !matches!(classify_open_file(&abs), OpenClass::Open) {
        return;
    }
    let file = gio::File::for_path(&abs);
    let uri = file.uri();
    if sink_recorded(uri.as_str()) {
        return;
    }
    let launcher = gtk::FileLauncher::new(Some(&file));
    let window = parent.cloned();
    let shown = window.clone();
    launcher.launch(shown.as_ref(), gio::Cancellable::NONE, move |result| {
        if let Err(err) = result {
            let message = format!("Could not open the file: {err}");
            if let Some(window) = window.as_ref() {
                toast_on_window(window, &message);
            }
        }
    });
}

/// Ask before a system open. Hold has no Open response. This returns before
/// the user answers. The response calls [`launch_jailed_file`] only for Open.
pub(crate) fn present_native_open(
    parent: &gtk::Widget,
    workdir: &Path,
    rel: &Path,
    on_editor: Option<Rc<dyn Fn()>>,
) {
    let name = rel
        .file_name()
        .and_then(|name| name.to_str())
        .unwrap_or("this file");
    let Ok(abs) = crate::workdir::jail_open_abs(workdir, rel) else {
        return;
    };
    let class = classify_open_file(&abs);
    let dialog = open_confirm_dialog(name, class, on_editor.is_some());
    let workdir = workdir.to_path_buf();
    let rel = rel.to_path_buf();
    let parent_for_response = parent.clone();
    dialog.connect_response(None, move |_, response| {
        if response == "editor" {
            if let Some(open) = on_editor.as_ref() {
                open();
            }
            return;
        }
        if response != "open" {
            return;
        }
        let window = parent_for_response
            .root()
            .and_then(|root| root.downcast::<gtk::Window>().ok());
        launch_jailed_file(window.as_ref(), &workdir, &rel);
    });
    dialog.present(Some(parent));
}

/// Open `uri` with the system handler. Callers already decided it may open.
///
/// Tests inject [`install_launch_sink`]. While that sink is set, this records
/// the address and does not ask the system to open it.
pub(crate) fn launch_allowed_uri(parent: Option<&gtk::Window>, uri: &str) {
    if sink_recorded(uri) {
        return;
    }
    gtk::UriLauncher::new(uri).launch(parent, gio::Cancellable::NONE, |_| {});
}

fn sink_recorded(uri: &str) -> bool {
    #[cfg(test)]
    {
        LAUNCH_SINK.with(|slot| {
            let slot = slot.borrow();
            let Some(sink) = slot.as_ref() else {
                return false;
            };
            sink.borrow_mut().push(uri.to_string());
            true
        })
    }
    #[cfg(not(test))]
    {
        let _ = uri;
        false
    }
}

fn toast_on_window(window: &gtk::Window, message: &str) {
    fn find(widget: &gtk::Widget) -> Option<adw::ToastOverlay> {
        if let Ok(overlay) = widget.clone().downcast::<adw::ToastOverlay>() {
            return Some(overlay);
        }
        let mut child = widget.first_child();
        while let Some(node) = child {
            if let Some(found) = find(&node) {
                return Some(found);
            }
            child = node.next_sibling();
        }
        None
    }
    if let Some(overlay) = find(window.upcast_ref()) {
        crate::host::linux::common::worktree::gitignore_sync::deliver_overlay_toast(
            &overlay,
            adw::Toast::new(message),
        );
    }
}

#[cfg(test)]
thread_local! {
    static LAUNCH_SINK: RefCell<Option<Rc<RefCell<Vec<String>>>>> = const { RefCell::new(None) };
}

/// Records every [`launch_allowed_uri`] until dropped. The previous sink is restored.
#[cfg(test)]
#[must_use]
pub(crate) struct LaunchSinkGuard {
    previous: Option<Rc<RefCell<Vec<String>>>>,
}

#[cfg(test)]
pub(crate) fn install_launch_sink(sink: Rc<RefCell<Vec<String>>>) -> LaunchSinkGuard {
    let previous = LAUNCH_SINK.with(|slot| slot.replace(Some(sink)));
    LaunchSinkGuard { previous }
}

#[cfg(test)]
impl Drop for LaunchSinkGuard {
    fn drop(&mut self) {
        let previous = self.previous.take();
        LAUNCH_SINK.with(|slot| {
            *slot.borrow_mut() = previous;
        });
    }
}

#[cfg(test)]
mod tests {
    use std::cell::RefCell;
    use std::rc::Rc;

    use super::{open_confirm_dialog, open_prompt, OpenPrompt};
    use crate::preview::safety::{OpenClass, OpenHold};
    use adw::prelude::AlertDialogExt;
    use gtk::prelude::Cast;

    #[gtk::test]
    fn system_open_failure_uses_the_window_toast() {
        let _windows = crate::test_support::window_permit();
        let overlay = adw::ToastOverlay::new();
        let window = adw::ApplicationWindow::builder().content(&overlay).build();
        let seen = Rc::new(RefCell::new(Vec::<String>::new()));
        let record = Rc::clone(&seen);
        crate::host::linux::common::worktree::gitignore_sync::install_toast_poster(
            &overlay,
            move |toast| {
                if let Some(title) = toast.title() {
                    record.borrow_mut().push(title.to_string());
                }
            },
        );
        super::toast_on_window(
            window.upcast_ref::<gtk::Window>(),
            "Could not open the file: missing",
        );
        assert!(
            seen.borrow()
                .iter()
                .any(|title| title == "Could not open the file: missing"),
            "system open failure did not use the window toast"
        );
    }

    fn hold_has_no_launch(prompt: &OpenPrompt) {
        assert!(
            prompt.launch_response.is_none(),
            "a held file still offered a system open"
        );
    }

    #[test]
    fn local_file_open_uses_the_file_launcher() {
        let src = include_str!("launch.rs");
        let start = src.find("fn launch_jailed_file").expect("launch");
        let body = &src[start..start + 700];
        assert!(
            body.contains("FileLauncher"),
            "a local file still uses UriLauncher"
        );
    }

    #[test]
    fn open_prompt_names_the_file_and_holds_without_a_launch() {
        let held = open_prompt("run.sh", OpenClass::Hold(OpenHold::Executable));
        hold_has_no_launch(&held);
        assert!(
            held.body.contains("executable bit"),
            "the hold warning did not name the flag"
        );
        assert!(held.editor_response, "a text hold did not offer the editor");
        let elf = open_prompt("bin.dat", OpenClass::Hold(OpenHold::Elf));
        hold_has_no_launch(&elf);
        assert!(!elf.editor_response, "an ELF hold offered the editor");
        let open = open_prompt("notes.txt", OpenClass::Open);
        assert_eq!(open.launch_response, Some("open"));
        assert!(
            open.body.contains("does not run it"),
            "the open warning did not say the app will not run the file"
        );
        assert!(
            open.heading.contains("notes.txt"),
            "the open warning did not name the file"
        );
    }

    #[gtk::test]
    fn open_confirm_defaults_to_cancel() {
        let _ = adw::init();
        let dialog = open_confirm_dialog("notes.txt", OpenClass::Open, false);
        assert_eq!(
            dialog.default_response().as_deref(),
            Some("cancel"),
            "Open did not default to Cancel"
        );
        assert_eq!(dialog.close_response().as_str(), "cancel");
        let held = open_confirm_dialog("run.sh", OpenClass::Hold(OpenHold::Executable), true);
        assert_eq!(held.default_response().as_deref(), Some("cancel"));
        assert_eq!(held.heading().as_deref(), Some("run.sh was held"));
    }
}
