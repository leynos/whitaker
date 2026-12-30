//! Shared test support for the spike CLI integration tests.
//!
//! The fake compiler executor and the path helpers live here so that the
//! conformance scenarios and the report snapshot tests cannot drift apart in
//! the outcomes they answer with. The fake is deliberately generous: it only
//! rejects the NLL profile on the canary and on `bor001`'s rewritten source,
//! which is exactly what the primary manifests expect.

use camino::{Utf8Path, Utf8PathBuf};
use spike_harness::{
    profile::{
        CANARY_CODE,
        CANARY_PACKAGE,
        CONTROL_PACKAGE,
        CargoMessage,
        CommandExecutor,
        CompileReport,
        FormatReport,
    },
    spike_error::HarnessError,
};

/// The pinned compiler commit every fixture manifest expects.
pub(crate) const PINNED_COMMIT: &str = "57d06900fd7d9ee06d3a7f323bb77f17ab3cfaf8";

/// The spike's primary fixture directory.
#[must_use]
pub(crate) fn fixture_root() -> Utf8PathBuf {
    Utf8PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .and_then(Utf8Path::parent)
        .expect("the CLI package sits two levels below the spike root")
        .join("fixtures")
}

/// The `rewrite-spike` binary Cargo built for these tests.
#[must_use]
pub(crate) fn executable() -> Utf8PathBuf { Utf8PathBuf::from(env!("CARGO_BIN_EXE_rewrite-spike")) }

/// A fake compiler executor that answers the probe and every fixture compile.
pub(crate) struct FakeExecutor;

impl FakeExecutor {
    /// Return the canned report for `package` under `flags`.
    fn answer(package: &str, flags: &[String]) -> CompileReport {
        if package == CONTROL_PACKAGE {
            return accepted();
        }
        if package == CANARY_PACKAGE {
            return if flags.iter().any(|flag| flag == "-Zpolonius=next") {
                accepted()
            } else {
                rejected(CANARY_CODE)
            };
        }
        let is_bor001_candidate = package == "bor001-conditional-lookup-candidate";
        let is_polonius = flags.iter().any(|flag| flag == "-Zpolonius=next");
        if is_bor001_candidate && !is_polonius {
            rejected(CANARY_CODE)
        } else {
            accepted()
        }
    }
}

impl CommandExecutor for FakeExecutor {
    fn compile(&mut self, package: &str, flags: &[String]) -> Result<CompileReport, HarnessError> {
        Ok(Self::answer(package, flags))
    }

    fn compile_sources(
        &mut self,
        package: &str,
        _sources: &spike_contract::SourceMap,
        flags: &[String],
    ) -> Result<CompileReport, HarnessError> {
        Ok(Self::answer(package, flags))
    }

    fn check_formatting(
        &mut self,
        _package: &str,
        _sources: &spike_contract::SourceMap,
    ) -> Result<FormatReport, HarnessError> {
        Ok(FormatReport {
            exit_code: Some(0),
            stdout: String::new(),
            stderr: String::new(),
        })
    }

    fn compiler_commit(&mut self) -> Result<Option<String>, HarnessError> {
        Ok(Some(String::from(PINNED_COMMIT)))
    }
}

/// Return an accepted compile report.
fn accepted() -> CompileReport {
    CompileReport {
        messages: vec![CargoMessage::BuildFinished { success: true }],
        exit_code: Some(0),
    }
}

/// Return a rejected compile report carrying `code`.
fn rejected(code: &str) -> CompileReport {
    CompileReport {
        messages: vec![
            CargoMessage::Diagnostic {
                code: Some(String::from(code)),
                level: String::from("error"),
            },
            CargoMessage::BuildFinished { success: false },
        ],
        exit_code: Some(101),
    }
}
