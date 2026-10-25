//! Linux host adapters for GitHub. Protocol types stay in `crate::github`.

mod chrome;
mod clone_url;
mod oauth;
mod secret;

pub(crate) use chrome::{effective_client_id, sign_out_session};
pub(crate) use clone_url::AnonymousSoup3Lookup;
pub(crate) use oauth::Soup3Transport;
pub(crate) use secret::LibsecretTokenStore;

#[cfg(test)]
#[path = "tests.rs"]
mod tests;
