//! Linux host adapters for the library. Catalog facts stay in `crate::library`.

mod identity_cache_dir;
mod recents;
mod trash;

pub(crate) use identity_cache_dir::platform_identity_cache_dir;
pub(crate) use recents::{load, remember};
pub(crate) use trash::trash_path;
