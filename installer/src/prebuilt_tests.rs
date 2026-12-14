//! Unit tests for prebuilt artefact orchestration.

use rstest::rstest;

use super::*;
use crate::{
    artefact::{download::MockArtefactDownloader, extraction::MockArtefactExtractor},
    test_utils::{prebuilt_manifest_json, sha256_hex},
};

const FAKE_ARCHIVE: &[u8] = b"fake archive content";
const TARGET: &str = "x86_64-unknown-linux-gnu";
const TOOLCHAIN: &str = "nightly-2026-05-28";

fn base_config(destination_dir: &Utf8Path) -> PrebuiltConfig<'_> {
    PrebuiltConfig {
        target: TARGET,
        toolchain: TOOLCHAIN,
        destination_dir,
        quiet: true,
        allow_source_fallback: true,
    }
}

fn destination_dir() -> std::io::Result<(tempfile::TempDir, Utf8PathBuf)> {
    let temp = tempfile::tempdir()?;
    let root = Utf8PathBuf::try_from(temp.path().to_path_buf())
        .map_err(|_| std::io::Error::other("temporary directory path must be UTF-8"))?;
    let path = root.join("lints").join(TOOLCHAIN).join(TARGET).join("lib");
    Ok((temp, path))
}

/// Run a fallback scenario: set up mocks via `$setup_mocks`, call the
/// orchestrator, and assert `Fallback` whose reason contains
/// `$expected_reason_substring`.
///
/// Expressed as a macro so the fallible setup stays inside the calling test
/// body and failures report the caller's line number.
macro_rules! test_fallback_scenario {
    ($setup_mocks:expr, $expected_reason_substring:expr $(,)?) => {{
        let setup_mocks: &dyn Fn(&mut MockArtefactDownloader, &mut MockArtefactExtractor) =
            &$setup_mocks;
        let expected_reason_substring: &str = $expected_reason_substring;
        let (_temp, destination_dir) =
            destination_dir().expect("destination directory should be created");
        let config = base_config(&destination_dir);

        let mut downloader = MockArtefactDownloader::new();
        let mut extractor = MockArtefactExtractor::new();
        setup_mocks(&mut downloader, &mut extractor);

        let mut stderr = Vec::new();
        let result = attempt_prebuilt_with(&config, &downloader, &extractor, &mut stderr);
        match result {
            PrebuiltResult::Fallback { reason } => {
                assert!(
                    reason.contains(expected_reason_substring),
                    "reason: {reason}"
                );
            }
            other @ PrebuiltResult::Success { .. } => panic!("expected Fallback, got {other:?}"),
        }
    }};
}

#[test]
fn happy_path_returns_success() {
    let (_temp, destination_dir) =
        destination_dir().expect("destination directory should be created");
    let config = base_config(&destination_dir);
    let fake_sha = sha256_hex(FAKE_ARCHIVE);
    let manifest_json = prebuilt_manifest_json(TOOLCHAIN, TARGET, &fake_sha);

    let mut downloader = MockArtefactDownloader::new();
    // The installer names its own toolchain: it must not be handed whichever
    // generation the rolling release happens to hold.
    downloader
        .expect_download_manifest()
        .withf(|toolchain, target| toolchain.as_str() == TOOLCHAIN && target.as_str() == TARGET)
        .times(1)
        .returning(move |_, _| Ok(manifest_json.clone()));
    downloader
        .expect_download_archive()
        .returning(|_filename, dest| std::fs::write(dest, FAKE_ARCHIVE).map_err(DownloadError::Io));

    let mut extractor = MockArtefactExtractor::new();
    extractor.expect_extract().returning(|_archive, dest| {
        let source_name = "libwhitaker_suite.so".to_owned();
        std::fs::write(dest.join(&source_name), b"fake").expect("write extracted file");
        Ok(vec![source_name])
    });

    let mut stderr = Vec::new();
    let result = attempt_prebuilt_with(&config, &downloader, &extractor, &mut stderr);
    match result {
        PrebuiltResult::Success { staging_path, .. } => assert_eq!(staging_path, destination_dir),
        other @ PrebuiltResult::Fallback { .. } => panic!("expected Success, got {other:?}"),
    }
}

#[rstest]
#[case::http_error(make_http_error, "download")]
#[case::not_found(make_not_found_error, "not found")]
fn manifest_download_errors_return_fallback(
    #[case] make_error: fn() -> DownloadError,
    #[case] expected_substring: &str,
) {
    test_fallback_scenario!(
        |downloader, _extractor| {
            downloader
                .expect_download_manifest()
                .returning(move |_, _| Err(make_error()));
        },
        expected_substring,
    );
}

fn make_http_error() -> DownloadError {
    DownloadError::HttpError {
        url: "http://example.com".to_owned(),
        reason: "connection refused".to_owned(),
    }
}

fn make_not_found_error() -> DownloadError {
    DownloadError::NotFound {
        url: "http://example.com/manifest".to_owned(),
    }
}

#[test]
fn manifest_validation_errors_return_fallback() {
    let test_cases = vec![
        ("nightly-2025-01-01", TARGET, "toolchain mismatch"),
        (TOOLCHAIN, "aarch64-apple-darwin", "target mismatch"),
    ];

    for (toolchain, target, expected_reason_substring) in test_cases {
        test_fallback_scenario!(
            |downloader, _extractor| {
                let manifest_json = prebuilt_manifest_json(toolchain, target, "a".repeat(64));
                downloader
                    .expect_download_manifest()
                    .returning(move |_, _| Ok(manifest_json.clone()));
            },
            expected_reason_substring,
        );
    }
}

#[test]
fn checksum_mismatch_returns_fallback() {
    test_fallback_scenario!(
        |downloader, _extractor| {
            // Manifest claims SHA = "aaa...a" but the file will hash differently.
            let manifest_json = prebuilt_manifest_json(TOOLCHAIN, TARGET, "a".repeat(64));
            downloader
                .expect_download_manifest()
                .returning(move |_, _| Ok(manifest_json.clone()));
            downloader
                .expect_download_archive()
                .returning(|_filename, dest| {
                    std::fs::write(dest, b"wrong content").map_err(DownloadError::Io)
                });
        },
        "checksum mismatch",
    );
}

#[test]
fn extraction_failure_returns_fallback() {
    test_fallback_scenario!(
        |downloader, extractor| {
            let fake_sha = sha256_hex(FAKE_ARCHIVE);
            let manifest_json = prebuilt_manifest_json(TOOLCHAIN, TARGET, &fake_sha);
            downloader
                .expect_download_manifest()
                .returning(move |_, _| Ok(manifest_json.clone()));
            downloader
                .expect_download_archive()
                .returning(|_filename, dest| {
                    std::fs::write(dest, FAKE_ARCHIVE).map_err(DownloadError::Io)
                });
            extractor.expect_extract().returning(|_archive, _dest| {
                Err(crate::artefact::extraction::ExtractionError::EmptyArchive)
            });
        },
        "extraction",
    );
}

#[test]
fn destination_creation_failure_returns_fallback() {
    let temp = tempfile::tempdir().expect("temp dir");
    let root = Utf8PathBuf::try_from(temp.path().to_path_buf()).expect("UTF-8 path");
    let occupied = root.join("occupied");
    std::fs::write(occupied.as_std_path(), b"file").expect("write occupied file");
    let destination_dir = occupied.join("child").join("lib");
    let config = base_config(&destination_dir);

    let fake_sha = sha256_hex(FAKE_ARCHIVE);
    let manifest_json = prebuilt_manifest_json(TOOLCHAIN, TARGET, &fake_sha);

    let mut downloader = MockArtefactDownloader::new();
    downloader
        .expect_download_manifest()
        .returning(move |_, _| Ok(manifest_json.clone()));
    downloader
        .expect_download_archive()
        .returning(|_filename, dest| std::fs::write(dest, FAKE_ARCHIVE).map_err(DownloadError::Io));

    let extractor = MockArtefactExtractor::new();
    let mut stderr = Vec::new();
    let result = attempt_prebuilt_with(&config, &downloader, &extractor, &mut stderr);
    match result {
        PrebuiltResult::Fallback { reason } => assert!(
            reason.contains("download failed"),
            "unexpected fallback reason: {reason}"
        ),
        other @ PrebuiltResult::Success { .. } => panic!("expected Fallback, got {other:?}"),
    }
}

/// A quiet run that forbids a fallback still carries the reason to its caller.
///
/// `--quiet` suppresses the pipeline's progress lines, including the
/// unavailable-artefact notice. That loses nothing, because the reason travels
/// in the returned `Fallback` and the caller turns it into
/// `SourceFallbackForbidden`, whose message names both the artefact and the
/// reason. This test holds that contract: silence on the stream, reason in the
/// value.
#[test]
fn a_quiet_forbidden_run_returns_the_reason_without_writing_to_stderr() {
    let (_temp, destination_dir) =
        destination_dir().expect("destination directory should be created");
    let config = PrebuiltConfig {
        quiet: true,
        allow_source_fallback: false,
        ..base_config(&destination_dir)
    };

    let mut downloader = MockArtefactDownloader::new();
    downloader.expect_download_manifest().returning(|_, _| {
        Err(DownloadError::NotFound {
            url: "https://example.invalid/manifest.json".to_owned(),
        })
    });
    let extractor = MockArtefactExtractor::new();

    let mut stderr = Vec::new();
    let result = attempt_prebuilt_with(&config, &downloader, &extractor, &mut stderr);

    assert!(
        stderr.is_empty(),
        "a quiet run must write nothing, got: {}",
        String::from_utf8_lossy(&stderr)
    );
    match result {
        PrebuiltResult::Fallback { reason } => assert!(
            reason.contains("artefact not found"),
            "the reason must survive the quiet guard so the refusal can name it, got: {reason}"
        ),
        other @ PrebuiltResult::Success { .. } => panic!("expected Fallback, got {other:?}"),
    }
}

/// A loud run that forbids a fallback reports the absence and promises nothing.
///
/// The two lines are independent. The unavailable notice explains what happened
/// and is worth writing whatever the policy; the fallback line is a promise
/// about what happens next, and under `--no-source-fallback` nothing does. This
/// test holds both halves, because keeping the notice while dropping only the
/// promise is the whole point of the separate flag.
#[test]
fn a_loud_forbidden_run_reports_the_absence_without_promising_a_fallback() {
    let (_temp, destination_dir) =
        destination_dir().expect("destination directory should be created");
    let config = PrebuiltConfig {
        quiet: false,
        allow_source_fallback: false,
        ..base_config(&destination_dir)
    };

    let mut downloader = MockArtefactDownloader::new();
    downloader.expect_download_manifest().returning(|_, _| {
        Err(DownloadError::NotFound {
            url: "https://example.invalid/manifest.json".to_owned(),
        })
    });
    let extractor = MockArtefactExtractor::new();

    let mut stderr = Vec::new();
    let result = attempt_prebuilt_with(&config, &downloader, &extractor, &mut stderr);
    let written = String::from_utf8(stderr).expect("stderr should be utf-8");

    assert!(
        written.contains("Prebuilt download unavailable"),
        "the absence must be reported, got: {written}"
    );
    assert!(
        !written.contains("Falling back to local compilation."),
        "promising a fallback the policy forbids says the opposite of what happens next, got: \
         {written}"
    );
    assert!(
        matches!(result, PrebuiltResult::Fallback { .. }),
        "expected Fallback, got {result:?}"
    );
}
