//! Operating-system spell check for editable text.
//!
//! [`check`] returns byte spans and suggestion strings and does not use GTK.
//! [`bind`] paints those spans on a text view and adds suggestion rows to the
//! view's existing extra menu. A missing dictionary is unavailable and does not
//! block editing.

mod bind;
mod broker;
mod check;

pub(crate) use bind::attach;
