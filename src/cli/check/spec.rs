//! Cargo package-ID specification matching for the coverage listing.
//!
//! `-p` and `--exclude` accept Cargo's package-ID specifications: a bare name,
//! `name@version` with a full or partial version, a glob pattern, or a
//! `source#fragment` form whose source is a path URL. The listing resolves
//! those forms against the workspace members it read from `cargo metadata`;
//! Cargo remains the authority, so a form this resolver cannot express leaves
//! the listing unavailable rather than printing a guessed set.
//!
//! The supported forms are documented in Cargo's package-ID specification
//! reference. Registry sources cannot name a workspace member, and percent
//! escapes in a path URL are compared literally.

use camino::Utf8Path;

use super::glob;
use crate::ports::{PackageFacts, PackageSpec};

/// A version requirement taken from a package-ID specification.
///
/// Cargo accepts a partial version (`1`, `1.2`) as well as a complete one, so
/// the text is compared component-wise rather than parsed as a full `SemVer`
/// requirement.
#[derive(Debug, Clone, Copy)]
struct VersionSpec<'a>(&'a str);

impl<'a> VersionSpec<'a> {
    /// Wrap the version text from a specification.
    const fn new(text: &'a str) -> Self { Self(text) }

    /// Borrow the version text.
    const fn as_str(self) -> &'a str { self.0 }
}

/// Report whether a selector names a package.
///
/// # Examples
///
/// ```
/// use whitaker::{
///     cli::check::spec::matches,
///     ports::{PackageFacts, PackageSpec},
/// };
///
/// let package = PackageFacts {
///     name: "app".to_owned(),
///     version: "0.1.0".to_owned(),
///     manifest_path: "/work/app/Cargo.toml".into(),
///     targets: Vec::new(),
///     resolved_features: None,
///     dependency_features: None,
/// };
/// assert_eq!(matches(&PackageSpec::from("app"), &package), Some(true));
/// assert_eq!(matches(&PackageSpec::from("app@0.1"), &package), Some(true));
/// assert_eq!(
///     matches(&PackageSpec::from("app@0.2"), &package),
///     Some(false)
/// );
/// ```
/// Report whether a selector names a package.
///
/// `None` means the selector's form could not be resolved at all, such as a
/// percent-escape the decoder rejects; the caller must not treat that as a
/// confirmed non-match and must suppress the listing instead.
#[must_use]
pub fn matches(spec: &PackageSpec, package: &PackageFacts) -> Option<bool> {
    // Cargo parses a source spec before it considers a glob, and a `file` URL
    // may contain `[` or `]` in its path. Testing the pattern first would send
    // such a selector to the bare-name matcher and lose the match.
    if let Some((source, fragment)) = split_source(spec) {
        if !source_matches(source, package)? {
            return Some(false);
        }
        return Some(fragment.is_empty() || fragment_matches(fragment, package));
    }
    if glob::is_pattern(spec) {
        return Some(glob::matches(spec, package));
    }
    Some(named_matches(spec, package))
}

/// Match the forms built from a package name.
fn named_matches(spec: &PackageSpec, package: &PackageFacts) -> bool {
    let text = spec.as_str();
    if text.starts_with("registry+") || text.starts_with("git+") {
        // A registry or Git package is never a workspace member.
        return false;
    }
    match split_name_version(text) {
        Some((name, version)) => name == package.name && version_matches(version, &package.version),
        None => text == package.name,
    }
}

/// Split `name@version` or `name:version`.
///
/// Cargo accepts both separators in a package-ID specification. The source
/// forms are handled before this point, so a `:` here cannot be a URL scheme.
fn split_name_version(text: &str) -> Option<(&str, VersionSpec<'_>)> {
    text.split_once('@')
        .or_else(|| text.split_once(':'))
        .map(|(name, version)| (name, VersionSpec::new(version)))
}

/// Split a path-sourced specification into its source and fragment.
///
/// `path+file:///work/app#member_a@0.1.0` names the workspace member in that
/// directory. A specification without a fragment names the package at the URL,
/// so the source alone is the constraint.
fn split_source(spec: &PackageSpec) -> Option<(&str, &str)> {
    let text = spec.as_str();
    if !(text.starts_with("path+file://") || text.starts_with("file://")) {
        return None;
    }
    Some(text.split_once('#').unwrap_or((text, "")))
}

/// Match a source URL against the package's directory.
///
/// A path source names the package directory; the manifest path is accepted
/// too, because both spellings occur in handwritten specifications. Percent
/// escapes are compared literally, so an escaped path may fail to resolve and
/// leave the listing unavailable rather than guess.
///
/// A Windows file URL spells the drive as `/C:/work/app`, which no native
/// path equals, so that slash is stripped there before the comparison. On
/// Unix the same text denotes a literal `C:` directory and is left alone.
fn source_matches(source: &str, package: &PackageFacts) -> Option<bool> {
    let source_path = source
        .strip_prefix("path+file://")
        .or_else(|| source.strip_prefix("file://"))?;
    let trimmed = source_path.strip_suffix('/').unwrap_or(source_path);
    let decoded = percent_decode(trimmed)?;
    let bytes = decoded.as_bytes();
    let is_drive = cfg!(windows)
        && bytes.len() >= 3
        && bytes.first() == Some(&b'/')
        && bytes.get(1).is_some_and(u8::is_ascii_alphabetic)
        && bytes.get(2) == Some(&b':');
    let normalized = if is_drive {
        decoded.strip_prefix('/').unwrap_or(&decoded)
    } else {
        decoded.as_str()
    };
    // Compare as paths, not as text: a file URL always spells separators as
    // `/`, while a Windows path uses `\`. `Utf8Path` equality treats the two
    // as the same separator there and leaves a Unix path's bytes untouched.
    let candidate = Utf8Path::new(normalized);
    Some(candidate == package.directory() || candidate == package.manifest_path)
}

/// Decode the percent escapes Cargo uses in a path URL.
///
/// An escape this decoder cannot read leaves the selector unresolved rather
/// than comparing the encoded text, which would turn a real exclusion into a
/// silent non-match.
fn percent_decode(text: &str) -> Option<String> {
    let bytes = text.as_bytes();
    let mut decoded = Vec::with_capacity(bytes.len());
    let mut index = 0;
    while let Some(&byte) = bytes.get(index) {
        if byte != b'%' {
            decoded.push(byte);
            index += 1;
            continue;
        }
        let high = hex_value(*bytes.get(index + 1)?)?;
        let low = hex_value(*bytes.get(index + 2)?)?;
        decoded.push(high * 16 + low);
        index += 3;
    }
    String::from_utf8(decoded).ok()
}

/// Read one hexadecimal digit.
const fn hex_value(byte: u8) -> Option<u8> {
    match byte {
        b'0'..=b'9' => Some(byte - b'0'),
        b'a'..=b'f' => Some(byte - b'a' + 10),
        b'A'..=b'F' => Some(byte - b'A' + 10),
        _ => None,
    }
}

/// Match the fragment of a source specification.
fn fragment_matches(fragment: &str, package: &PackageFacts) -> bool {
    if fragment.is_empty() {
        return false;
    }
    if let Some((name, version)) = split_name_version(fragment) {
        return name == package.name && version_matches(version, &package.version);
    }
    if fragment == package.name {
        return true;
    }
    // A fragment that starts with a digit is a version (package names start
    // with a letter), so it names the member's version rather than its name.
    fragment.starts_with(|character: char| character.is_ascii_digit())
        && version_matches(VersionSpec::new(fragment), &package.version)
}

/// Report whether a (possibly partial) version matches a package version.
///
/// `1`, `1.2` and `1.2.3` all match `1.2.3`; the comparison is component-wise
/// so a partial specification cannot match a different minor or patch. A
/// pre-release suffix stays attached to its component, so `0.1.0` does not
/// match `0.1.0-alpha`. Build metadata is different: a selector that omits it
/// leaves it unconstrained, as Cargo's own partial-version matching does, so
/// `0.1.0` matches `0.1.0+build.5` and `0.1.0-alpha.1` matches
/// `0.1.0-alpha.1+build.5`, while an explicit `+build.5` must appear.
fn version_matches(spec: VersionSpec<'_>, version: &str) -> bool {
    // A selector without build metadata constrains only the core; an
    // explicit `+build` must appear in the package version too.
    let (spec_core, spec_build) = spec
        .as_str()
        .split_once('+')
        .map_or((spec.as_str(), None), |(core, build)| (core, Some(build)));
    let (version_core, version_build) = version
        .split_once('+')
        .map_or((version, None), |(core, build)| (core, Some(build)));
    let core_matches = core_matches(spec_core, version_core);
    // A selector without build metadata constrains only the core.
    spec_build.map_or(core_matches, |build| {
        core_matches && Some(build) == version_build
    })
}

/// Compare a selector's core version against a version's core, component-wise.
fn core_matches(spec_core: &str, version_core: &str) -> bool {
    if spec_core.contains('-') || version_core.contains('-') {
        // A prerelease is matched whole, so a dotted identifier such as
        // `0.1.0-alpha.1` matches itself and nothing else.
        return spec_core == version_core;
    }
    let spec_parts: Vec<&str> = spec_core.split('.').collect();
    let version_parts: Vec<&str> = version_core.split('.').collect();
    spec_parts.len() <= 3
        && spec_parts.len() <= version_parts.len()
        && spec_parts
            .iter()
            .zip(version_parts.iter())
            .all(|(wanted, actual)| wanted == actual)
}

#[cfg(test)]
mod tests {
    //! The selector forms Cargo accepts, resolved against one package.

    use rstest::rstest;

    use super::matches;
    use crate::ports::{PackageFacts, PackageSpec, TargetFacts};

    /// One workspace member at `/work/app/member_a`.
    fn package() -> PackageFacts {
        PackageFacts {
            name: "member_a".to_owned(),
            version: "0.1.0".to_owned(),
            manifest_path: "/work/app/member_a/Cargo.toml".into(),
            targets: vec![TargetFacts {
                name: "member_a".to_owned(),
                kinds: vec!["lib".to_owned()],
                required_features: Vec::new(),
                has_test_harness: true,
            }],
            resolved_features: None,
            dependency_features: None,
        }
    }

    /// A package with a prerelease version.
    fn prerelease_package() -> PackageFacts {
        let mut package = package();
        package.version = "0.1.0-alpha.1".to_owned();
        package
    }

    /// Compare prerelease selectors whole, never as a partial version.
    #[rstest]
    #[case::exact_prerelease("member_a@0.1.0-alpha.1", true)]
    #[case::partial_numeric("member_a@0.1", false)]
    #[case::full_numeric("member_a@0.1.0", false)]
    #[case::colon_prerelease("member_a:0.1.0-alpha.1", true)]
    fn prerelease_versions_match_whole_only(#[case] spec: &str, #[case] expected: bool) {
        assert_eq!(
            matches(&PackageSpec::from(spec), &prerelease_package()),
            Some(expected),
            "selector {spec:?} against a prerelease version"
        );
    }

    /// Match each documented form, and refuse the near misses.
    #[rstest]
    #[case::name("member_a", true)]
    #[case::other_name("member_b", false)]
    #[case::exact_version("member_a@0.1.0", true)]
    #[case::minor("member_a@0.1", true)]
    #[case::colon_version("member_a:0.1.0", true)]
    #[case::colon_minor("member_a:0.1", true)]
    #[case::major("member_a@0", true)]
    #[case::wrong_version("member_a@0.2", false)]
    #[case::pre_release_is_not_partial("member_a@0.1.0-alpha", false)]
    #[case::name_pattern("member_*", true)]
    #[case::bracket_pattern("member_[ab]", true)]
    #[case::pkgid_name_and_version("path+file:///work/app/member_a#member_a@0.1.0", true)]
    #[case::pkgid_version("path+file:///work/app/member_a#0.1.0", true)]
    #[case::pkgid_colon_version("path+file:///work/app/member_a#member_a:0.1.0", true)]
    #[case::pkgid_percent_encoded("path+file:///work%2Fapp/member_a#member_a", true)]
    #[case::pkgid_partial("path+file:///work/app/member_a#0.1", true)]
    #[case::pkgid_name("path+file:///work/app/member_a#member_a", true)]
    #[case::pkgid_directory_only("path+file:///work/app/member_a", true)]
    #[case::pkgid_trailing_slash("path+file:///work/app/member_a/#member_a", true)]
    #[case::pkgid_manifest("file:///work/app/member_a/Cargo.toml", true)]
    #[case::pkgid_wrong_name("path+file:///work/app/member_a#member_b", false)]
    #[case::pkgid_other_directory("path+file:///work/app/member_b#member_a", false)]
    #[case::registry_source("registry+https://example.invalid#member_a@0.1.0", false)]
    fn selector_forms_are_resolved(#[case] spec: &str, #[case] expected: bool) {
        assert_eq!(
            matches(&PackageSpec::from(spec), &package()),
            Some(expected),
            "selector {spec:?}"
        );
    }

    /// Leave build metadata unconstrained unless the selector names it.
    ///
    /// Cargo's partial-version matching treats `0.1.0` as `0.1.0+*`, including
    /// for a prerelease core, while an explicit `+build.5` must appear.
    #[rstest]
    #[case::core_omits_build("0.1.0+build.5", "0.1.0", true)]
    #[case::core_names_build("0.1.0+build.5", "0.1.0+build.5", true)]
    #[case::core_other_build("0.1.0+build.5", "0.1.0+build.6", false)]
    #[case::prerelease_omits_build("0.1.0-alpha.1+build.5", "0.1.0-alpha.1", true)]
    #[case::prerelease_names_build("0.1.0-alpha.1+build.5", "0.1.0-alpha.1+build.5", true)]
    #[case::prerelease_other_core("0.1.0-alpha.1+build.5", "0.1.0-alpha.2", false)]
    fn build_metadata_is_unconstrained_unless_named(
        #[case] package_version: &str,
        #[case] spec: &str,
        #[case] expected: bool,
    ) {
        let mut package = package();
        package.version = package_version.to_owned();

        assert_eq!(
            matches(&PackageSpec::new(format!("member_a@{spec}")), &package),
            Some(expected),
            "selector {spec:?} against {package_version}"
        );
    }

    /// Compare a drive-letter file URL against the native path it names.
    ///
    /// The URL spelling is `/C:/work/app`; the native path is `C:\\work\\app`.
    #[cfg(windows)]
    #[test]
    fn a_windows_file_url_matches_its_native_path() {
        let mut package = package();
        package.manifest_path = "C:\\work\\app\\member_a\\Cargo.toml".into();

        assert_eq!(
            matches(
                &PackageSpec::from("path+file:///C:/work/app/member_a"),
                &package
            ),
            Some(true),
            "a drive-letter file URL must name the directory it denotes"
        );
    }

    /// Keep a Unix path that begins with a drive-like component intact.
    ///
    /// `file:///C:/work/app` denotes a directory literally named `C:` under
    /// the root on Unix, so no normalization may strip the slash there.
    #[cfg(not(windows))]
    #[test]
    fn a_unix_path_with_a_drive_like_name_is_not_rewritten() {
        let mut package = package();
        package.manifest_path = "/C:/work/app/Cargo.toml".into();

        assert_eq!(
            matches(&PackageSpec::from("path+file:///C:/work/app"), &package),
            Some(true),
            "the Unix path must compare verbatim"
        );
    }
}
