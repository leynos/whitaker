# dylint_testing

[docs.rs documentation]

<!-- cargo-rdme start -->

This crate provides convenient access to the [`compiletest_rs`] package for
testing [Dylint] libraries.

**Note: If your test has dependencies, you must use `ui_test_example` or
`ui_test_examples`.** See the [`question_mark_in_expression`] example in this
repository.

This crate provides three UI test functions and one driver preparation function:

- [`ui_test`] - test a library on all source files in a directory
- [`ui_test_example`] - test a library on one example target
- [`ui_test_examples`] - test a library on all example targets
- `prepare_driver` - prepare and return the driver for the pinned toolchain

For most situations, you can add the following to your library's `lib.rs` file:

```rust
#[test]
fn ui() {
    dylint_testing::ui_test(env!("CARGO_CRATE_NAME"), "ui");
}
```

And include one or more `.rs` and `.stderr` files in a `ui` directory alongside
your library's `src` directory. See the [examples] in this repository.

## Test builder

In addition to the above three functions, [`ui::Test`] is a test "builder."
Currently, the main advantage of using `Test` over the above functions is that
`Test` allows flags to be passed to `rustc`. For an example of its use, see
[`non_thread_safe_call_in_test`] in this repository.

`Test` has three constructors, which correspond to the above three functions as
follows:

- [`ui::Test::src_base`] <-> [`ui_test`]
- [`ui::Test::example`] <-> [`ui_test_example`]
- [`ui::Test::examples`] <-> [`ui_test_examples`]

In each case, the constructor's arguments are exactly those of the
corresponding function.

A `Test` instance has the following methods:

- `dylint_toml` - set the `dylint.toml` file's contents (for testing
  [configurable libraries])
- `rustc_flags` - pass flags to the compiler when running the test
- `run` - run the test

## Updating `.stderr` files

If the standard error that results from running your `.rs` file differs from
the contents of your `.stderr` file, `compiletest_rs` will produce a report
like the following:

```text
diff of stderr:

 error: calling `std::env::set_var` in a test could affect the outcome of other tests
   --> $DIR/main.rs:8:5
    |
 LL |     std::env::set_var("KEY", "VALUE");
    |     ^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^
    |
    = note: `-D non-thread-safe-call-in-test` implied by `-D warnings`

-error: aborting due to previous error
+error: calling `std::env::set_var` in a test could affect the outcome of other tests
+  --> $DIR/main.rs:23:9
+   |
+LL |         std::env::set_var("KEY", "VALUE");
+   |         ^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^
+
+error: aborting due to 2 previous errors



The actual stderr differed from the expected stderr.
Actual stderr saved to ...
```

The meaning of each line is as follows:

- A line beginning with a plus (`+`) is in the actual standard error, but not
  in your `.stderr` file.
- A line beginning with a minus (`-`) is in your `.stderr` file, but not in the
  actual standard error.
- A line beginning with a space (` `) is in both the actual standard error and
  your `.stderr` file, and is provided for context.
- All other lines (e.g., `diff of stderr:`) contain `compiletest_rs` messages.

**Note:** In the actual standard error, a blank line usually follows the
`error: aborting due to N previous errors` line. So a correct `.stderr` file
will typically contain one blank line at the end.

In general, it is not too hard to update a `.stderr` file by hand. However, the
`compiletest_rs` report should contain a line of the form
`Actual stderr saved to PATH`. Copying `PATH` to your `.stderr` file should
update it completely.

Additional documentation on `compiletest_rs` can be found in [its repository].

[Dylint]: https://github.com/trailofbits/dylint/tree/master
[`compiletest_rs`]: https://github.com/Manishearth/compiletest-rs
[`non_thread_safe_call_in_test`]: https://github.com/trailofbits/dylint/tree/master/examples/general/non_thread_safe_call_in_test/src/lib.rs
[`question_mark_in_expression`]: https://github.com/trailofbits/dylint/tree/master/examples/restriction/question_mark_in_expression/Cargo.toml
[`ui::Test::example`]: https://docs.rs/dylint_testing/latest/dylint_testing/ui/struct.Test.html#method.example
[`ui::Test::examples`]: https://docs.rs/dylint_testing/latest/dylint_testing/ui/struct.Test.html#method.examples
[`ui::Test::src_base`]: https://docs.rs/dylint_testing/latest/dylint_testing/ui/struct.Test.html#method.src_base
[`ui::Test`]: https://docs.rs/dylint_testing/latest/dylint_testing/ui/struct.Test.html
[`ui_test_example`]: https://docs.rs/dylint_testing/latest/dylint_testing/fn.ui_test_example.html
[`ui_test_examples`]: https://docs.rs/dylint_testing/latest/dylint_testing/fn.ui_test_examples.html
[`ui_test`]: https://docs.rs/dylint_testing/latest/dylint_testing/fn.ui_test.html
[configurable libraries]: https://github.com/trailofbits/dylint/tree/master#configurable-libraries
[docs.rs documentation]: https://docs.rs/dylint_testing/latest/dylint_testing/
[examples]: https://github.com/trailofbits/dylint/tree/master/examples
[its repository]: https://github.com/Manishearth/compiletest-rs

<!-- cargo-rdme end -->

## Whitaker patch

This source is based on `dylint_testing` 6.5.0. Whitaker's local patch makes
example-target discovery accept Cargo commands that place a compiler wrapper
before `rustc`. The test runner can then keep configured compiler wrappers
active while recovering the example's linking flags. It also groups the five
`run_example_test` arguments into an `ExampleTestContext`, so the crate meets
Whitaker's argument limit without a lint suppression. Finally, the
`-C metadata` value that forces each example to recompile adds the current time
to upstream's process ID, so a reused process ID cannot make Cargo skip the
compiler invocation the parser needs. It also drops `-L native=` linker paths
from the flags handed to `compiletest`, which flattens them into one
space-delimited string: metadata-only UI tests do not need them, and on Windows
they contain spaces (`C:\Program Files\...`). The example-testing code lives in
`src/example.rs` rather than upstream's `lib.rs`, keeping each file within
Whitaker's 400-line limit; `example_targets` returns its list directly instead
of an infallible `Result`; and Cargo's `Running` lines are parsed without a
regex, removing a production `unwrap()` and the `regex` dependency.

The `build_env` module answers the questions Whitaker's UI tests used to settle
by setting `DYLINT_LINK_ENABLE_COPY_LIBRARY` and `VCPKG_ROOT` on the test
process. `initialize` treats the toolchain-qualified library as prepared unless
the caller set the flag to `0`, and computes its location directly instead of
asking `dylint_libs`, which reads the flag from the process. It looks in the
build directory's `debug` directory first and then the target directory's,
because Cargo writes a `cdylib` to either when the two are split; on Windows it
passes `VCPKG_ROOT` to the library build's own command when that variable is
absent. Whitaker's UI tests therefore do not set either around a run.
`compiletest` has no way to pass other variables, such as `DYLINT_LOCALE`, to
the compiler, so a test that needs one re-runs itself in a child process whose
environment is set at spawn time
(`whitaker_common::test_support::run_in_child`) instead of changing its own.

Whitaker also exposes `prepare_driver()` so the Makefile can warm the driver
before tests run with Cargo offline, plus two examples it invokes:
`warm_driver`, which prepares the driver during `make fetch`, and
`cargo_test_driver`, which serves prepared metadata to `cargo-llvm-cov` during
`make coverage` and routes its Nextest call to the standalone binary. The
routing drops the workspace `--manifest-path` that Cargo's coverage driver
adds, because Nextest rejects that flag alongside `--cargo-metadata`.

Both examples are thin shims over library modules, so the behaviour is testable
without spawning the binaries. `src/warm_driver.rs` reports a preparation
failure with the step that failed. `src/cargo_test_driver.rs` holds the routing
and metadata logic, and `tests/cargo_test_driver.rs` exercises it against real
child processes: served metadata bytes, exit-status propagation, and the
missing-cache and missing-`CARGO_REAL` failures.
`tests/driver_support/executable.rs` adds the executable boundary: environment
resolution, exit status, and nonzero failures observed only through the built
example. The routing treats every `--manifest-path` occurrence as significant
up to a bare `--`, so a repeated flag naming another workspace keeps the query
away from the prepared metadata while arguments after the separator belong to
the test program. A selector is dropped only when the current directory is the
prepared workspace; started elsewhere, the routed call keeps the workspace the
caller named.

The examples carry no `tracing` or `metrics` instrumentation. Their observable
surface is stdout for prepared metadata, their own operation-named error on
stderr before a child exists, and the child's inherited diagnostics afterwards.
Adding instrumentation dependencies to this patched vendored crate would widen
the surface the local patch has to maintain, and a library cannot install the
subscriber the events would need; the integration tests assert the boundary
instead.

Remove this patch when an upstream release handles wrapped compiler commands.
The upstream licence is MIT OR Apache-2.0; this vendored copy uses the MIT
option in [LICENSE-MIT](LICENSE-MIT).

### Spaced dependency paths

`compiletest_rs` 0.11.2 accepts extra compiler flags only as the single
`Config::target_rustcflags` string. `runtest.rs::split_maybe_args` splits that
string on literal spaces and does not interpret quoting, so an `--extern` or
`-L dependency=` value under a directory such as `dylint testing ...` became
several rustc arguments. Quotes cannot protect the value because no shell is
involved.

`src/argfile.rs` rewrites only the arguments that contain a literal space. Each
one is written verbatim, plus one trailing line feed, to `<n>.rsp` in a
space-free temporary directory created in the working directory, and it is
replaced at its original position by `@<directory>/<n>.rsp`. rustc expands a
response file into one argument per line, so the boundary survives
`compiletest`'s split. Arguments without a literal space are joined exactly as
before, and whitespace-only arguments stay inline so `compiletest` still drops
them.

Transport restrictions:

- Only spaced arguments require a writable working directory. When no argument
  contains a space, no directory is created.
- A transported argument must not contain a line feed, end with a carriage
  return, or start with `@`. Those forms would change meaning inside a response
  file, so encoding fails instead of rewriting them silently.
- The `-L native=` filter remains. Metadata-only UI tests do not link, so those
  paths, which commonly contain spaces on Windows, are still dropped before
  encoding.

Whitaker intends to request an argument-vector interface in
`Manishearth/compiletest-rs` and its adoption in `trailofbits/dylint`; link the
upstream issues here once they are filed. Remove `src/argfile.rs` and the
`encode` call in `run_tests` when a released `dylint_testing` depends on a
`compiletest_rs` that accepts an argument vector. The regression and its
spaced-path fixture are described in the
[Developer's Guide](../../docs/developers-guide.md#example-target-staging).

Upstream context: [PR #528] and its [discussion of the spaced-path limitation].

[discussion of the spaced-path limitation]:
  https://github.com/leynos/whitaker/pull/528#discussion_r4409692650
[PR #528]: https://github.com/leynos/whitaker/pull/528
