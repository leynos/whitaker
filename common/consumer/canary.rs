//! The fresh-consumer canary: a downstream program that uses the public API.
//!
//! The check builds and runs it. It reads an embedded catalogue, so it also
//! proves that the packaged crate carries its locales and build script.

use whitaker_common::{Localizer, MethodInfo, SimplePath, cohesion_components};

/// Exercise path parsing, cohesion analysis and the embedded catalogue.
fn main() {
    let path = SimplePath::parse("tokio::test");
    assert_eq!(path.last(), Some("test"), "the last path segment");

    let methods: [MethodInfo; 0] = [];
    assert_eq!(
        cohesion_components(&methods),
        0,
        "no methods, no components"
    );

    let localizer = Localizer::new(Some("en-GB"));
    assert!(
        !localizer.used_fallback(),
        "the en-GB catalogue is packaged"
    );
}
