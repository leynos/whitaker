//! Usage text for the `rewrite-spike` binary.
//!
//! The text is data rather than generated, because it is also what the
//! end-to-end tests assert: a usage line that drifts from the parser is a
//! user-visible bug with no other guard.

/// Return the top-level usage text.
pub const fn top_level() -> &'static str {
    concat!(
        "usage: rewrite-spike <subcommand> [options]\n",
        "\n",
        "subcommands:\n",
        "  materialize --backend <name> --fixture-root <dir> --fixture <name> --outcome <file>\n",
        "      run one backend once and write its outcome\n",
        "  compare --backend <name> --report <file> [--runs <n>] [--fixture-root <dir>]\n",
        "      run the validation pipeline against every fixture\n",
        "  fixtures --root <dir>\n",
        "      check the fixture corpus and the compiler outcomes\n",
        "  backends\n",
        "      list the registered backend names\n",
    )
}
