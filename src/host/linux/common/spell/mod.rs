//! Linux host spell check. Enchant and the text-view tags.
//! The checker stays in `crate::spell`.

mod bind;
pub(crate) mod broker;

pub(crate) use bind::attach;
