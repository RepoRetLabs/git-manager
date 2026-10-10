//! Run `glib-compile-schemas` for the test schema directory.
//! A missing or failed tool returns a warning. This module does not use a shell.

use std::io;
use std::path::Path;
use std::process::{Command, ExitStatus};

/// Run `program` on `schema_dir`.
///
/// `Ok` when the tool exits 0. `Err` is a warning when the tool is missing
/// or exits non-zero. This never panics and does not use a shell.
pub(crate) fn compile_schema_dir(program: &str, schema_dir: &Path) -> Result<(), String> {
    let ran = Command::new(program).arg(schema_dir).status();
    schema_compile_outcome(program, ran)
}

fn schema_compile_outcome(program: &str, ran: io::Result<ExitStatus>) -> Result<(), String> {
    match ran {
        Ok(status) if status.success() => Ok(()),
        Ok(status) => Err(format!(
            "{program} failed ({status}); skipping GM_TEST_SCHEMA_DIR"
        )),
        Err(err) => Err(format!(
            "{program} is missing or could not start ({err}); skipping GM_TEST_SCHEMA_DIR"
        )),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn missing_schema_tool_skips_without_panic() {
        let missing = "git-manager-glib-compile-schemas-missing";
        let err = compile_schema_dir(missing, Path::new("schemas")).expect_err("missing tool");
        assert!(err.contains(missing), "{err}");
        assert!(err.contains("skipping GM_TEST_SCHEMA_DIR"), "{err}");
        assert!(!err.contains("cargo:rustc-env"), "{err}");
    }

    #[test]
    fn schema_tool_start_error_is_a_skip_warning() {
        let err = schema_compile_outcome(
            "glib-compile-schemas",
            Err(io::Error::new(io::ErrorKind::NotFound, "missing")),
        )
        .expect_err("not found");
        assert!(err.contains("glib-compile-schemas"), "{err}");
        assert!(err.contains("skipping GM_TEST_SCHEMA_DIR"), "{err}");
    }
}
