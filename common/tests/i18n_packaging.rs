//! Regression coverage for crate-relative localization packaging.
//!
//! The `whitaker-common` crate is published independently, so its Fluent
//! bundles must be present in the packaged tarball rather than only in the
//! checkout.

#[cfg(unix)]
mod unix {
    //! Unix-only packaging checks that shell out to `cargo package` and `tar`.
    //!
    //! These helpers stage a temporary target directory, build the package
    //! tarball, and list its contents so the test can assert that every
    //! checkout Fluent bundle ships with the crate.

    use std::{error::Error, io, path::Path, process::Command};

    use camino::{Utf8Path, Utf8PathBuf};
    use cap_std::{ambient_authority, fs_utf8::Dir};
    use tempfile::{Builder, TempDir};
    use whitaker_common::i18n::{locales_root, packaged_locale_path};

    type TestResult<T = ()> = Result<T, Box<dyn Error>>;

    #[test]
    fn fluent_bundles_are_included_in_the_package_tarball() -> TestResult {
        let target_dir = package_target_dir()?;
        let target_path = Utf8Path::from_path(target_dir.path())
            .ok_or("temporary package target directory must be UTF-8")?;
        let crate_path = package_crate_path(target_path)?;
        let tar_listing = package_tar_listing(&crate_path)?;
        let expected_entries = checkout_locale_entries()?
            .into_iter()
            .map(|(locale, file)| {
                packaged_locale_path(&locale, &file)
                    .to_string_lossy()
                    .replace('\\', "/")
            })
            .collect::<Vec<_>>();

        if expected_entries.is_empty() {
            return Err("the checkout must contain at least one Fluent resource".into());
        }

        let missing = missing_packaged_entries(&expected_entries, &tar_listing);

        if missing.is_empty() {
            Ok(())
        } else {
            Err(format!(
                "expected packaged tarball to include every checkout Fluent bundle, but these \
                 were missing: {missing:?}"
            )
            .into())
        }
    }

    /// Return the expected entries absent from a tarball listing.
    fn missing_packaged_entries<'a>(expected: &'a [String], listing: &str) -> Vec<&'a String> {
        expected
            .iter()
            .filter(|entry| !listing.lines().any(|line| line == entry.as_str()))
            .collect()
    }

    #[test]
    fn packaging_gate_reports_a_missing_bundle() {
        let expected = vec![
            String::from("locales/cy/common.ftl"),
            String::from("locales/gd/common.ftl"),
        ];
        let listing = "locales/cy/common.ftl\nlocales/gd/other.ftl\n";
        let gaelic = String::from("locales/gd/common.ftl");

        assert_eq!(
            missing_packaged_entries(&expected, listing),
            vec![&gaelic],
            "only the bundle absent from the listing should be reported"
        );
        assert!(
            missing_packaged_entries(&expected, "locales/cy/common.ftl\nlocales/gd/common.ftl\n")
                .is_empty(),
            "a complete listing must report no missing bundles"
        );
    }

    /// List every `(locale, file)` pair under the checkout's `locales` tree.
    fn checkout_locale_entries() -> TestResult<Vec<(String, String)>> {
        let root_path = Utf8PathBuf::from_path_buf(locales_root())
            .map_err(|path| format!("locale root is not UTF-8: {}", path.display()))?;
        let root = Dir::open_ambient_dir(&root_path, ambient_authority())?;
        let mut entries = Vec::new();

        for raw_locale in root.entries()? {
            let locale = raw_locale?;
            if locale.file_type()?.is_dir() {
                let locale_name = locale.file_name()?;
                locale_entries(&root, &locale_name, &mut entries)?;
            }
        }

        entries.sort();
        Ok(entries)
    }

    /// Append every Fluent resource in one locale directory.
    fn locale_entries(
        root: &Dir,
        locale: &str,
        entries: &mut Vec<(String, String)>,
    ) -> io::Result<()> {
        let directory = root.open_dir(locale)?;
        for raw_file in directory.entries()? {
            let file = raw_file?;
            if !file.file_type()?.is_file() {
                continue;
            }
            let file_name = file.file_name()?;
            if is_ftl_file_name(&file_name) {
                entries.push((locale.to_owned(), file_name));
            }
        }
        Ok(())
    }

    /// Report whether `name` is a Fluent resource file name.
    fn is_ftl_file_name(name: &str) -> bool {
        Path::new(name)
            .extension()
            .is_some_and(|extension| extension.eq_ignore_ascii_case("ftl"))
    }

    fn package_target_dir() -> io::Result<TempDir> {
        let manifest_dir = Utf8Path::new(env!("CARGO_MANIFEST_DIR"));
        let target_root = manifest_dir.join("target");
        let crate_root = Dir::open_ambient_dir(manifest_dir, ambient_authority())?;
        crate_root.create_dir_all("target")?;

        Builder::new()
            .prefix("whitaker-common-package-")
            .tempdir_in(&target_root)
    }

    fn package_crate_path(target_dir: &Utf8Path) -> TestResult<camino::Utf8PathBuf> {
        let status = Command::new("cargo")
            .current_dir(env!("CARGO_MANIFEST_DIR"))
            .env("CARGO_TARGET_DIR", target_dir)
            .args([
                "package",
                "--frozen",
                "-p",
                "whitaker-common",
                "--allow-dirty",
                "--no-verify",
            ])
            .status()?;

        if !status.success() {
            return Err(format!("cargo package should succeed, but exited with {status}").into());
        }

        let expected_name = format!(
            "{}-{}.crate",
            env!("CARGO_PKG_NAME"),
            env!("CARGO_PKG_VERSION")
        );
        let package_root = Dir::open_ambient_dir(target_dir, ambient_authority())?;
        for entry_result in package_root.read_dir("package")? {
            let entry = entry_result?;
            if entry.file_name()? == expected_name {
                return Ok(target_dir.join("package").join(expected_name));
            }
        }

        Err(format!("cargo package should produce {expected_name}").into())
    }

    fn package_tar_listing(crate_path: &Utf8Path) -> TestResult<String> {
        let output = Command::new("tar").arg("-tf").arg(crate_path).output()?;

        if !output.status.success() {
            return Err(format!(
                "tar should succeed when listing the packaged crate: {}",
                String::from_utf8_lossy(&output.stderr)
            )
            .into());
        }

        String::from_utf8(output.stdout).map_err(Into::into)
    }
}
