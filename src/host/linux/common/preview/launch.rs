//! System handler for a jailed preview file or an allowed URI.
//!
//! Scheme checks and the repo jail stay in [`crate::preview::safety`].
//! Tests record the address and do not ask the system to open it.

use std::path::Path;

#[cfg(test)]
use std::cell::RefCell;
#[cfg(test)]
use std::rc::Rc;

use gtk::gio;
use gtk::gio::prelude::FileExt;

use crate::preview::safety::jail_preview_src;

/// Open a jailed preview file with the system handler.
///
/// The raster too-large page is the caller. Tests record the address
/// through [`launch_allowed_uri`] and do not ask the system to open it.
pub(crate) fn launch_jailed_file(parent: Option<&gtk::Window>, workdir: &Path, rel: &Path) {
    let Some(rel) = rel.to_str() else {
        return;
    };
    let Ok(abs) = jail_preview_src(workdir, rel) else {
        return;
    };
    let file = gio::File::for_path(abs);
    let uri = file.uri();
    launch_allowed_uri(parent, uri.as_str());
}

/// Open `uri` with the system handler. Callers already decided it may open.
///
/// Tests inject [`install_launch_sink`]. While that sink is set, this records
/// the address and does not ask the system to open it.
pub(crate) fn launch_allowed_uri(parent: Option<&gtk::Window>, uri: &str) {
    #[cfg(test)]
    {
        let recorded = LAUNCH_SINK.with(|slot| {
            let slot = slot.borrow();
            let Some(sink) = slot.as_ref() else {
                return false;
            };
            sink.borrow_mut().push(uri.to_string());
            true
        });
        if recorded {
            return;
        }
    }
    gtk::UriLauncher::new(uri).launch(parent, gio::Cancellable::NONE, |_| {});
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
