//! Operating-system spell check for editable text.
//!
//! [`check`] returns byte spans and does not use GTK. [`bind`] paints those spans
//! on a text view. A missing dictionary is unavailable and does not block editing.

mod bind;
mod broker;
mod check;

pub(crate) use bind::attach;
