//! GitHub license templates for the publish dialog.
//!
//! `None` omits `license_template`. Every other row is a GitHub template key
//! and its SPDX id. The file body is the template text GitHub publishes for
//! that key. `[year]` and `[fullname]` are filled in when present.
//! `auto_init` stays false; the worktree `LICENSE` is what the first push sends.

/// One GitHub license template. Not `None`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct GithubLicenseOption {
    /// Short name shown beside the SPDX id.
    pub label: &'static str,
    /// SPDX identifier.
    pub spdx: &'static str,
    /// `license_template` value on create.
    pub template: &'static str,
    body: &'static str,
}

const LICENSES: &[GithubLicenseOption] = &[
    GithubLicenseOption {
        label: "MIT License",
        spdx: "MIT",
        template: "mit",
        body: include_str!("licenses/mit.txt"),
    },
    GithubLicenseOption {
        label: "Apache License 2.0",
        spdx: "Apache-2.0",
        template: "apache-2.0",
        body: include_str!("licenses/apache-2.0.txt"),
    },
    GithubLicenseOption {
        label: "GNU General Public License v3.0",
        spdx: "GPL-3.0",
        template: "gpl-3.0",
        body: include_str!("licenses/gpl-3.0.txt"),
    },
    GithubLicenseOption {
        label: "GNU General Public License v2.0",
        spdx: "GPL-2.0",
        template: "gpl-2.0",
        body: include_str!("licenses/gpl-2.0.txt"),
    },
    GithubLicenseOption {
        label: "GNU Lesser General Public License v2.1",
        spdx: "LGPL-2.1",
        template: "lgpl-2.1",
        body: include_str!("licenses/lgpl-2.1.txt"),
    },
    GithubLicenseOption {
        label: "GNU Affero General Public License v3.0",
        spdx: "AGPL-3.0",
        template: "agpl-3.0",
        body: include_str!("licenses/agpl-3.0.txt"),
    },
    GithubLicenseOption {
        label: "BSD 2-Clause License",
        spdx: "BSD-2-Clause",
        template: "bsd-2-clause",
        body: include_str!("licenses/bsd-2-clause.txt"),
    },
    GithubLicenseOption {
        label: "BSD 3-Clause License",
        spdx: "BSD-3-Clause",
        template: "bsd-3-clause",
        body: include_str!("licenses/bsd-3-clause.txt"),
    },
    GithubLicenseOption {
        label: "Mozilla Public License 2.0",
        spdx: "MPL-2.0",
        template: "mpl-2.0",
        body: include_str!("licenses/mpl-2.0.txt"),
    },
    GithubLicenseOption {
        label: "Boost Software License 1.0",
        spdx: "BSL-1.0",
        template: "bsl-1.0",
        body: include_str!("licenses/bsl-1.0.txt"),
    },
    GithubLicenseOption {
        label: "Eclipse Public License 2.0",
        spdx: "EPL-2.0",
        template: "epl-2.0",
        body: include_str!("licenses/epl-2.0.txt"),
    },
    GithubLicenseOption {
        label: "Creative Commons Zero v1.0 Universal",
        spdx: "CC0-1.0",
        template: "cc0-1.0",
        body: include_str!("licenses/cc0-1.0.txt"),
    },
    GithubLicenseOption {
        label: "The Unlicense",
        spdx: "Unlicense",
        template: "unlicense",
        body: include_str!("licenses/unlicense.txt"),
    },
];

/// Menu label for no license. Create omits `license_template`.
pub const GITHUB_LICENSE_NONE: &str = "None";

/// `None`, then each GitHub template as `Name (SPDX)`.
#[must_use]
pub fn github_license_menu_labels() -> Vec<String> {
    let mut labels = Vec::with_capacity(LICENSES.len() + 1);
    labels.push(GITHUB_LICENSE_NONE.to_string());
    for license in LICENSES {
        labels.push(format!("{} ({})", license.label, license.spdx));
    }
    labels
}

/// Template key for a menu index. `0` and an unknown index are `None`.
#[must_use]
pub fn github_license_template_at(index: usize) -> Option<&'static str> {
    index
        .checked_sub(1)
        .and_then(|slot| LICENSES.get(slot))
        .map(|license| license.template)
}

/// True when `template` is one of the GitHub license template keys.
#[must_use]
pub fn github_license_template_known(template: &str) -> bool {
    let template = template.trim();
    LICENSES.iter().any(|license| license.template == template)
}

/// License file body for `template`. Fills `[year]` and `[fullname]`.
///
/// An empty holder becomes `the copyright holder`. Unknown templates return `None`.
#[must_use]
pub fn github_license_text(template: &str, year: i32, holder: &str) -> Option<String> {
    let template = template.trim();
    let license = LICENSES
        .iter()
        .find(|license| license.template == template)?;
    let holder = holder.trim();
    let holder = if holder.is_empty() {
        "the copyright holder"
    } else {
        holder
    };
    let mut text = license
        .body
        .replace("[year]", &year.to_string())
        .replace("[fullname]", holder);
    if !text.ends_with('\n') {
        text.push('\n');
    }
    Some(text)
}
