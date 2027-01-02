.PHONY: help all clean fetch test warm-test-builds trybuild-contracts test-doc mutation-baseline mutation-baseline-build coverage build release lint fmt check-fmt markdownlint nixie publish-check typecheck install-smoke installer-msrv-check release-installer-dry-run package-root-cli package-lints workflow-test workflow-test-deps test-workflow-contracts test-markdown-format test-glibc-baseline test-prune-safety test-sccache-health test-clippy-nightly-gap verus kani install-verus install-kani verus-clone-detector kani-clone-detector verus-string-literals verus-paragraph verus-async-trait kani-string-literals verus-node-origin verus-brain-type spelling skill-frontmatter-lint skill-manifest-validate skill-metadata-check skill-manifest-check test-skill-metadata-check clippy-snapshot clippy-snapshot-bundle dylint-env dylint-smoke dylint-tools interrogate test-root-lib test-lint-core-gated lint-python lint-clippy lint-whitaker spike-rewrite-fmt spike-rewrite-check-fmt spike-rewrite-lint spike-rewrite-test spike-rewrite-check spike-rewrite-fixtures verus-rewrite-edit-plan

# Make chooses the recipe shell itself, so the `shell: bash` default in the
# workflows does not reach recipes; the `/bin/sh` it would otherwise use
# rejects the `pipefail` that the validation targets require.
SHELL := bash

# Appended only on targets that invoke binaries commonly installed under these
# prefixes (cargo/bun/user-local), so the default recipe environment stays
# aligned with the caller's PATH.
TOOL_PATH_SUFFIX = $$HOME/.cargo/bin:$$HOME/.bun/bin:$$HOME/.local/bin

APP ?= whitaker-installer
# The brain_type gate proof's pinned obligation count. The runner fails when
# the verifier's summary names a different number, so adding or deleting a
# lemma must update this pin in the same change.
BRAIN_TYPE_VERIFIED_COUNT ?= 27
PATH := $(HOME)/.cargo/bin:$(HOME)/.bun/bin:$(PATH)
CARGO ?= $(or $(shell command -v cargo 2>/dev/null),$(shell [ -x "$(HOME)/.cargo/bin/cargo" ] && echo "$(HOME)/.cargo/bin/cargo"))
CARGO_LOCKED ?= --locked
CARGO_NEXTEST ?= cargo-nextest
CARGO_LLVM_COV ?= cargo-llvm-cov
CARGO_TEST_CARGO ?= $(CARGO)
CARGO_TEST_WRAPPER ?= $(DYLINT_WARMUP_TARGET_DIR)/debug/examples/cargo_test_driver$(CARGO_EXE_SUFFIX)
CARGO_TEST_METADATA_CACHE ?=
CARGO_TEST_METADATA_ROOT ?= $(CURDIR)
TEST_RUSTUP_TOOLCHAIN ?= $(shell rustup show active-toolchain 2>/dev/null | cut -d' ' -f1)
NEXTTEST_CARGO_METADATA ?= $(DYLINT_WARMUP_TARGET_DIR)/nextest-cargo-metadata.json
LLVM_COV_CARGO_METADATA ?= $(DYLINT_WARMUP_TARGET_DIR)/llvm-cov-cargo-metadata.json
BUILD_JOBS ?=
CARGO_FLAGS ?= --workspace --all-targets --all-features
# Dylint UI fixtures live under `examples/` because `dylint_testing::Test::example`
# builds them with each lint crate's dev-dependencies (tokio, rstest); `ui/`
# fixtures are standalone and cannot carry those. Every file there is a
# `fail_*`/`pass_*` fixture that deliberately contains the anti-patterns the
# suite detects, so each fixture scopes those diagnostics with a narrowly
# targeted `#[expect(..., reason = "...")]` rather than weakening the
# workspace policy.
# The patched UI helper has a `deny_warnings` feature that changes fixture
# diagnostics, so exercise its parser tests separately without all features.
TEST_EXCLUDES ?= --exclude rustc_ast --exclude rustc_attr_data_structures \
	--exclude rustc_hir --exclude rustc_hir_typeck --exclude rustc_lint \
	--exclude rustc_middle --exclude rustc_session --exclude rustc_span \
	--exclude whitaker_lint_core \
	--exclude function_attrs_follow_docs --exclude module_max_lines \
	--exclude no_expect_outside_tests --exclude dylint_testing
TEST_CARGO_FLAGS ?= $(CARGO_FLAGS) $(TEST_EXCLUDES)
# The Dylint driver feature links compiler-private crates. Cargo unifies that
# feature for the all-workspace pass, so exercise core's ordinary tests in a
# dedicated feature-free invocation rather than excluding their coverage.
CORE_TEST_CARGO_FLAGS ?= -p whitaker_lint_core --no-default-features
# Doctests cannot run for a crate that links `rustc_private` unless the example
# opts into it. A doctest is compiled as its own crate without
# `#![feature(rustc_private)]`, so most lint crates, the `rustc_*` proxy shims,
# `clippy_utils`, the `whitaker_lint_core` crate, and the suite fail at `E0658` before a
# single assertion runs. The remaining packages hold the documented public API
# and are the doctest lane. `bumpy_road_function` is doctested: its examples
# carry hidden `rustc_private` setup lines, including the compile-fail contract
# for the removed legacy settings name. `macro_aware_cognitive_complexity` is
# excluded from the `--all-features` lane because its `dylint-driver` feature
# links `rustc_private`; its compiler-free policy examples run in the
# default-feature step of `test-doc` instead.
DOCTEST_EXCLUDES ?= --exclude clippy_utils \
	--exclude conditional_max_n_branches --exclude function_attrs_follow_docs \
	--exclude brain_type --exclude macro_aware_cognitive_complexity \
	--exclude module_max_lines --exclude module_must_have_inner_docs \
	--exclude no_expect_outside_tests --exclude no_std_fs_operations \
	--exclude no_unwrap_or_else_panic --exclude rstest_helper_should_be_fixture \
	--exclude rustc_ast --exclude rustc_attr_data_structures --exclude rustc_hir \
	--exclude rustc_hir_typeck --exclude rustc_lint --exclude rustc_middle \
	--exclude rustc_session \
	--exclude rustc_span --exclude single_binding_paragraph \
	--exclude test_must_not_have_example \
	--exclude whitaker_lint_core --exclude whitaker_suite
DOCTEST_CARGO_FLAGS ?= --workspace --all-features $(DOCTEST_EXCLUDES)
NEXTEST_PROFILE ?=
# What each nextest pass of `make test` runs under. `test` and
# `warm-test-builds` both read these, so the preparation builds with exactly
# the environment, features and RUSTFLAGS of the pass it prepares: a build
# under different flags would fill other cache entries and leave the timed run
# as cold as before. `PATH` carries the user-local tool directories on each
# command itself, because the recipes that use these run each command in its own
# shell and an `export` on another line would not reach it.
TEST_PASS_ENV = PATH="$$PATH:$(TOOL_PATH_SUFFIX)" RUSTUP_TOOLCHAIN="$(TEST_RUSTUP_TOOLCHAIN)" CARGO="$(CARGO_TEST_CARGO)" CARGO_REAL="$(CARGO)" CARGO_NEXTEST_REAL="$(CARGO_NEXTEST)" CARGO_METADATA_CACHE="$(CARGO_TEST_METADATA_CACHE)" CARGO_METADATA_ROOT="$(CARGO_TEST_METADATA_ROOT)" CARGO_NET_OFFLINE=true
MAIN_PASS_RUSTFLAGS = -C prefer-dynamic -Z force-unstable-if-unmarked $(RUST_FLAGS) $(DEV_STANDARD_FLAGS)
CORE_PASS_RUSTFLAGS = $(RUST_FLAGS) $(DEV_STANDARD_FLAGS)
# `warm-test-builds` builds these runs' test binaries, then runs the tests
# that compile through nested Cargo (trybuild fixtures, lint-library builds)
# once, so their own build trees are filled before the timed pass. A plain
# `--no-run` leaves those trees empty: the `whitaker-common` contract took 58 s
# after it and 2 s on the next run. The names are the ones `.config/nextest.toml`
# gives its compile-contract and nested-build overrides.
#
# The macro-aware parity and feature-matrix tests, the suite smoke test and the
# `whitaker-common` packaging test are left out on purpose. Each builds into a
# per-run directory it removes when it finishes, so a first run would fill
# nothing the timed run could reuse and would only pay for the build twice. Their allowances in `.config/nextest.toml`
# carry that cost; what the preparation does for them is the shared build of
# their test binaries.
NESTED_BUILD_FILTER ?= $(TRYBUILD_CONTRACT_FILTER) | binary(integration_exclusion) | binary(no_default_features_build) | test(crate_builds_without_dylint_driver_feature)
# Builds only; `coverage`, `coverage-build` and `trybuild-contracts` replace it
# with `true`, because they run their own builds (instrumented, or the contract
# tests themselves) that a plain build would not match.
WARM_RUNNER ?= $(CARGO_NEXTEST) nextest run
# Invoke Nextest directly so Cargo does not replace the selected Cargo
# executable in its test environment. Coverage uses cargo-llvm-cov instead.
TEST_RUNNER ?= $(CARGO_NEXTEST) nextest run
# The driver for the feature-free `whitaker_lint_core` pass. `coverage`
# overrides this as well, so instrumenting both passes composes one report.
CORE_TEST_RUNNER ?= $(CARGO_NEXTEST) nextest run
# The trybuild contract tests assert that small fixtures compile or fail to
# compile; they run no workspace code the coverage report attributes. Under
# instrumentation they only cost build time (about 250 s of the 616 s test
# phase), so `make coverage` leaves nine of the ten out and `make trybuild-contracts`
# runs all ten in a plain, uninstrumented run (the `windows-compat` lane's
# `make test` runs them in CI; this target is for running them locally).
# The names are the ones `.config/nextest.toml` gives its compile-contract
# override. `fixture_expansion_lint_attribute_contract` stays in the coverage
# run: it expands the whitaker_test_macros proc macro inside rustc, and leaving
# it out lowers that crate's line coverage by 4 lines. A workflow contract keeps
# the lists in step. Naming a filterset replaces the profile's
# `default-filter`, so COVERAGE_BASE_FILTER repeats the default profile's.
TRYBUILD_CONTRACT_FILTER ?= test(ortho_config_and_clap_derives_compile_together) | test(dependency_check_result_contract_is_public) | test(fixture_expansion_lint_attribute_contract) | test(public_const_api_works_in_const_context) | test(release_packaging_error_is_non_exhaustive) | test(renamed_common_apis_are_public_and_legacy_names_stay_removed) | test(renamed_sarif_api_is_public_and_legacy_names_stay_removed) | test(sha2_0_11_pre_migration_patterns_fail_to_compile) | test(trybuild_cases_compile_without_diagnostics) | test(trybuild_fixtures_compile_without_diagnostics)
COVERAGE_SKIPPED_TRYBUILD_FILTER ?= test(ortho_config_and_clap_derives_compile_together) | test(dependency_check_result_contract_is_public) | test(public_const_api_works_in_const_context) | test(release_packaging_error_is_non_exhaustive) | test(renamed_common_apis_are_public_and_legacy_names_stay_removed) | test(renamed_sarif_api_is_public_and_legacy_names_stay_removed) | test(sha2_0_11_pre_migration_patterns_fail_to_compile) | test(trybuild_cases_compile_without_diagnostics) | test(trybuild_fixtures_compile_without_diagnostics)
COVERAGE_BASE_FILTER ?= not ((package(whitaker-installer) & binary(/^slow_/)) | kind(example))
COVERAGE_NEXTEST_FILTER ?= $(COVERAGE_BASE_FILTER) & not ($(COVERAGE_SKIPPED_TRYBUILD_FILTER))
COVERAGE_OUTPUT ?= lcov.info
# Both the outer coverage driver and nested Cargo invocations must use this
# exact directory. cargo-llvm-cov otherwise passes its target only as a
# Nextest argument, which Dylint's nested Cargo build cannot observe.
COVERAGE_TARGET_DIR ?= $(CURDIR)/target/llvm-cov-target
DYLINT_WARMUP_TARGET_DIR ?= $(CURDIR)/target/dylint-warmup
CARGO_EXE_SUFFIX ?= $(if $(filter Windows_NT,$(OS)),.exe,)
# Nextest runs each test case in a separate process. Keep one online-merged
# profile per instrumented binary instead of one raw profile per process, as
# cargo-llvm-cov's default `%p` pattern does.
COVERAGE_PROFILE_FILE_NAME ?= whitaker-%m.profraw
# The stand-in that turns `cargo llvm-cov show-env` into the instrumented
# `cargo nextest --no-run` the coverage cache is keyed on. The test recipe
# executes `$(TEST_RUNNER)` directly, so this script must be named there as
# well as in `CARGO`; a bare `nextest` is not on PATH (only `cargo-nextest`).
COVERAGE_BUILD_CARGO ?= $(CURDIR)/scripts/cargo-coverage-build.sh
RUST_FLAGS ?= -D warnings
# The build standard's parallel frontend and linker. The opt-in fragment
# `tools/dev-fast/config.toml` carries both (`.cargo/config.toml` deliberately
# does not; see ADR 010), and the gate recipes that assign `RUSTFLAGS` restate
# them here, because an assigned `RUSTFLAGS` replaces every configuration source.
# `mold` ships for Linux only, so the linker flag is set only on a Linux host.
BUILD_HOST_OS ?= $(shell uname -s)
DEV_LINUX_LINK_ARG := $(if $(filter Linux,$(BUILD_HOST_OS)),-Clink-arg=-fuse-ld=mold)
DEV_THREADS_FLAG ?= -Zthreads=8
DEV_STANDARD_FLAGS = $(DEV_THREADS_FLAG) $(DEV_LINUX_LINK_ARG)
# The installer MSRV check and the publish check each build in a scratch
# tree they discard afterwards. The trees live at fixed paths rather than
# under `mktemp`, because sccache keys a compilation on its absolute paths: a
# directory named afresh on every run made every one of those compilations a
# miss on every run, 340 Rust misses a run in `linux-full`.
#
# They stay outside the workspace, as the `mktemp` directories were: Cargo
# walks up from a package it installs, and a packaged crate extracted under
# this checkout finds the root `Cargo.toml` and refuses to build.
#
# The root is the user's own cache directory rather than a shared temporary
# directory, so no other user can pre-create or swap a tree these recipes
# clear. Each name ends in the first 16 hex digits of the SHA-256 of this
# checkout's path: two checkouts on one host never share a tree, however
# their paths are spelled, one checkout gets the same tree on every run, and
# the name stays short however deep the checkout sits.
SCRATCH_ROOT ?= $(or $(XDG_CACHE_HOME),$(HOME)/.cache)/whitaker/scratch
SCRATCH_ID := $(shell printf '%s' '$(CURDIR)' | { sha256sum 2>/dev/null || shasum -a 256; } | cut -c1-16)
INSTALLER_MSRV_DIR ?= $(SCRATCH_ROOT)/installer-msrv-$(SCRATCH_ID)
PUBLISH_CHECK_DIR ?= $(SCRATCH_ROOT)/publish-check-$(SCRATCH_ID)
# `release-installer-dry-run` writes to a temporary directory unless the caller
# names one; a caller-supplied directory must be empty, so a stale archive can
# never pass the completeness check.
RELEASE_DIST_DIR ?=
# Run before either recipe clears its tree. `XDG_CACHE_HOME` can point
# anywhere, so the root's location alone proves nothing: it is created
# private, and then it must belong to this user and be writable by nobody
# else, or the recipe stops before `rm -rf` touches anything.
SCRATCH_ROOT_CHECK = mkdir -p -m 700 "$(SCRATCH_ROOT)"; \
	if [ -z "$$(find "$(SCRATCH_ROOT)" -maxdepth 0 -user "$$(id -u)" ! -perm -g=w ! -perm -o=w)" ]; then \
		echo "$(SCRATCH_ROOT) must belong to $$(id -un) and be writable by no one else" >&2; \
		exit 1; \
	fi
RUSTDOC_FLAGS ?= --cfg docsrs -D warnings
# `markdownlint` passes MDLINT to xargs as one command word, so overrides must
# name a single executable path rather than include command-line arguments.
MDLINT ?= $(shell command -v markdownlint-cli2 2>/dev/null || printf '%s' "$$HOME/.bun/bin/markdownlint-cli2")
# `make fmt` and `make check-fmt` call mdtablefix directly. `--git` selects the
# Markdown files Git tracks and `--include-untracked` adds the untracked files
# Git does not ignore, so a new document is formatted before it is staged.
# Both modes need mdtablefix 0.6.0 or later; CI pins the version at the
# install-mdtablefix step.
MDTABLEFIX_SELECT = --git --include-untracked
MDTABLEFIX_RULES = --wrap --renumber --breaks --ellipsis --fences
MDTABLEFIX ?= mdtablefix
NIXIE ?= nixie
WHITAKER_REPO ?= $(CURDIR)
WHITAKER_REV ?= HEAD
PUBLISH_PACKAGES ?=
UV ?= uv
UV_ENV = UV_CACHE_DIR=.uv-cache UV_TOOL_DIR=.uv-tools

# The CV-005 CodeScene contracts live in shared-actions and run from a full
# commit, so a fix is a pin bump. `.github/cv005.toml` holds this repository's
# only parameters.
CV005_CONTRACTS_REF ?= 56b5ee0bdce16f04c9dab3a401be5a5fdedacd11
CV005_CONTRACTS = $(UV_ENV) $(UV) tool run --python 3.13 \
	--from 'git+https://github.com/leynos/shared-actions@$(CV005_CONTRACTS_REF)\#subdirectory=packages/cv005-contracts' \
	cv005-contracts
TYPOS_CONFIG_BUILDER_VERSION ?= v0.1.3
TYPOS_CONFIG_BUILDER = $(UV_ENV) $(UV) tool run --python 3.14 --from \
	"git+https://github.com/leynos/typos-config-builder.git@$(TYPOS_CONFIG_BUILDER_VERSION)" \
	typos-config-builder
# Agent Skills manifest validation. `lint` depends on `skill-manifest-check`,
# so a malformed manifest fails the standard gate rather than shipping. The
# pins live here rather than in a project manifest because this repository has
# no Python project; they run through uv like the other pins.
SKILL_DIRS ?= $(sort $(dir $(wildcard skills/*/SKILL.md)))
YAMLLINT_VERSION ?= 1.38.0
# Mirrors the inline `pyyaml` pin in `scripts/check_skill_metadata.py`; the
# unit tests resolve this one with `uv run --with`.
PYYAML_VERSION ?= 6.0.2
# Cyclopts is the CLI framework for the project's scripts. The checker declares
# `cyclopts>=2.9` in its inline metadata, so its tests run against two selected
# releases from that admitted range: the pinned current release and the last
# 2.x patch.
CYCLOPTS_VERSION ?= 5.2.0
CYCLOPTS_MINIMUM_VERSION ?= 2.9.9
SKILLS_REF_COMMIT := 69ef37e9424c0a7ea9dd2293b559e43ec8176379
SKILLS_REF_SOURCE := git+https://github.com/agentskills/agentskills.git@$(SKILLS_REF_COMMIT)\#subdirectory=skills-ref
SKILLS_REF_PATH := $(shell printf '%s' '$(PATH)' | tr ':' '\n' | awk -v lody='$(HOME)/.lody' '$$0 != lody && index($$0, lody "/") != 1 { printf "%s%s", separator, $$0; separator = ":" }')
YAMLLINT := $(UV_ENV) $(UV) tool run yamllint@$(YAMLLINT_VERSION)
# Ruff owns the Python lint and format gates. The rule set is checked in as
# `ruff.toml`, so this pin decides only which release enforces it; raising the
# pin is a reviewed change to the gate rather than an incidental upgrade.
RUFF_VERSION ?= 0.17.6
RUFF := $(UV_ENV) $(UV) tool run ruff@$(RUFF_VERSION)
# Lody's session environment can inject GitHub URL rewrites, PATH shims, and a
# custom Git exec path. This public, pinned validator uses standard Git.
SKILLS_REF := env -u GIT_CONFIG_COUNT -u GIT_EXEC_PATH PATH="$(SKILLS_REF_PATH)" \
	$(UV_ENV) $(UV) tool run --python 3.14 \
	--from "$(SKILLS_REF_SOURCE)" skills-ref
# A manifest `description` is legitimately one long line, so the default
# `line-length` rule is disabled rather than wrapping the frontmatter.
SKILL_YAMLLINT_CONFIG := {extends: default, rules: {line-length: disable}}
WORKFLOW_TEST_VENV ?= .venv
LINT_CRATES ?= bumpy_road_function conditional_max_n_branches function_attrs_follow_docs module_max_lines module_must_have_inner_docs no_expect_outside_tests test_must_not_have_example no_std_fs_operations no_unwrap_or_else_panic whitaker_suite
CARGO_DYLINT_VERSION ?= 6.3.0
DYLINT_LINK_VERSION ?= 6.3.0
# The pinned host tools are downloaded once into a durable directory rather
# than a temporary root, so CI can cache them under one owner and a warm run
# observes a hit instead of repeating the download.
DYLINT_TOOLS_DIR ?= $(HOME)/.cache/whitaker-dylint-tools
# Retained only so the provisioning script's argument contract is unchanged.
# The host tools are now downloaded as verified prebuilt binaries, so no
# toolchain participates in their installation.
DYLINT_TOOLS_TOOLCHAIN ?= stable
WHITAKER_SCRIPT ?= $(HOME)/.local/bin/whitaker
# The Clippy history Dylint's driver build reads. `installer/clippy-snapshot.toml`
# pins it; `make clippy-snapshot` installs the verified generation, and every
# target that can build a driver reads it through `DYLINT_CLIPPY_REPO`, so no
# local build ever clones public Clippy. The driver directory is keyed by the
# Dylint release and snapshot commit, so a re-pin never reuses a driver built
# from other inputs.
CLIPPY_SNAPSHOT_MANIFEST := installer/clippy-snapshot.toml
# No double quotes in the program: Windows runners mangle them inside
# `$(shell)`, which left the commit empty. `.` matches the TOML quote, and the
# trailing `.*` absorbs a CRLF line ending.
CLIPPY_SNAPSHOT_COMMIT := $(shell sed -n 's/^commit = .\([0-9a-f]*\).*/\1/p' $(CLIPPY_SNAPSHOT_MANIFEST))
CLIPPY_SNAPSHOT_ROOT ?= $(HOME)/.cache/whitaker-clippy-snapshot
# A local `whitaker-clippy-snapshot-<commit>.bundle`, with its `.sha256` sidecar
# beside it, to install instead of the published asset.
CLIPPY_SNAPSHOT_BUNDLE ?=
CLIPPY_SNAPSHOT_DIST ?= $(CURDIR)/dist
DYLINT_DRIVER_ROOT ?= $(HOME)/.cache/whitaker-dylint-drivers
# Dylint requires absolute native paths; under Git Bash on Windows `$(HOME)`
# is `/c/Users/...`, which Windows does not treat as absolute.
ifeq ($(OS),Windows_NT)
native_path = $(shell cygpath -m '$(1)')
else
native_path = $(1)
endif
DYLINT_CLIPPY_REPO ?= $(call native_path,$(CLIPPY_SNAPSHOT_ROOT))/$(CLIPPY_SNAPSHOT_COMMIT)
DYLINT_DRIVER_PATH ?= $(call native_path,$(DYLINT_DRIVER_ROOT))/dylint-$(CARGO_DYLINT_VERSION)/clippy-$(CLIPPY_SNAPSHOT_COMMIT)
export DYLINT_CLIPPY_REPO DYLINT_DRIVER_PATH
# The snapshot tool builds in its own target directory: the test lane's
# `RUSTFLAGS` differ, and sharing `target/` would rebuild one for the other.
# It is preparation, so it must not inherit a caller's offline mode: its own
# build can need the registry before `fetch` has populated it.
CLIPPY_SNAPSHOT_TOOL = env -u CARGO_NET_OFFLINE \
	CARGO_TARGET_DIR="$(CURDIR)/target/clippy-snapshot-tool" \
	$(CARGO) run $(CARGO_LOCKED) --quiet -p whitaker-installer --features release-tools --bin whitaker-clippy-snapshot --
# The driver build is preparation, so it runs online. `dylint-smoke` reuses
# this after emptying the keyed slot, which is why it cannot lean on `fetch`.
WARM_DRIVER = env -u CARGO_NET_OFFLINE CARGO_TARGET_DIR="$(DYLINT_WARMUP_TARGET_DIR)" \
	$(CARGO) run $(CARGO_LOCKED) -p dylint_testing --example warm_driver

# Markdown sources checked by `check-fmt`. Keep generated output and local tool
# caches out of this list; the checker itself never writes to these sources.
MD_FILES_FIND = find . \
	\( -type d \( -name .git -o -name target -o -name .venv -o \
	-name .uv-cache -o -name .uv-tools -o -name .pytest_cache -o \
	-name .vtcode -o -name memories -o -name .memories -o -name .verus -o -name node_modules \) -prune \) -o \
	\( -type f -name '*.md' -print0 \)
WHITAKER ?= whitaker
# Crates linted by the Whitaker suite (DF12-120): every workspace member, with
# every target. Two lint crates keep deliberately violating UI fixtures under
# `examples/` (`fail_*` files whose diagnostics their `.stderr` goldens pin).
# The suite cannot honour an in-source `#[allow]` or `#[expect]` for its own
# lints (https://github.com/leynos/whitaker/issues/270), so those fixtures
# cannot be scoped the way a Clippy-only fixture is. Those two crates are left
# out of the whole-workspace run, and the second run below lints everything
# else in them: library, binaries, tests, benches, and the `pass_*` examples.
# Only the `fail_*` examples go unlinted, by name.
WHITAKER_FIXTURE_CRATES ?= no_expect_outside_tests no_unwrap_or_else_panic
WHITAKER_PACKAGES ?= --workspace $(addprefix --exclude ,$(WHITAKER_FIXTURE_CRATES))
WHITAKER_FIXTURE_PACKAGES ?= $(addprefix -p ,$(WHITAKER_FIXTURE_CRATES))

# Both build `APP` from the installer's manifest. They are phony recipes rather
# than a `target/%/$(APP)` file rule: a rule whose name is built by expansion
# could be a special target, so a reader of this Makefile (concordat's
# nested-Cargo preparation reader) refuses to read any recipe in it. `APP` still
# selects the binary, as it did through that rule.
APP_MANIFEST = $$(grep -l whitaker-installer */Cargo.toml crates/*/Cargo.toml)

build: ## Build debug binary
	$(CARGO) build $(CARGO_LOCKED) $(BUILD_JOBS) --bin $(APP) --manifest-path "$(APP_MANIFEST)"
release: ## Build release binary
	$(CARGO) build $(CARGO_LOCKED) $(BUILD_JOBS) --release --bin $(APP) --manifest-path "$(APP_MANIFEST)"

# The rewrite-materialization spike is a standalone workspace (ADR 0007
# §Repository placement), so the root workspace's `--workspace` targets never
# reach it. These variables name it once. Its build output lives under
# `target/rewrite-spike/` so `rm -rf target/rewrite-spike` clears everything it
# produced and no fixture build writes into /tmp.
SPIKE_MANIFEST ?= spikes/rewrite-materialization/Cargo.toml
SPIKE_TARGET_DIR ?= $(CURDIR)/target/rewrite-spike
SPIKE_CARGO = CARGO_TARGET_DIR="$(SPIKE_TARGET_DIR)" $(CARGO) --manifest-path $(SPIKE_MANIFEST) $(CARGO_LOCKED)
# The spike's own nextest target directory, named separately because nextest
# reads `CARGO_TARGET_DIR` to find the binaries Cargo just built.
SPIKE_NEXTEST = CARGO_TARGET_DIR="$(SPIKE_TARGET_DIR)" $(CARGO_NEXTEST) nextest run \
	--manifest-path $(SPIKE_MANIFEST) $(CARGO_LOCKED) --no-tests=fail \
	$(if $(NEXTEST_PROFILE),--profile $(NEXTEST_PROFILE)) $(BUILD_JOBS)
SPIKE_REWRITE_BIN = $(SPIKE_TARGET_DIR)/debug/rewrite-spike$(CARGO_EXE_SUFFIX)
# `coverage-build` swaps `CARGO` for a compile-only stand-in that runs nothing,
# and `trybuild-contracts` narrows the executed set. Either would run the spike
# somewhere it cannot work, so both clear this switch and `test` consults it.
SPIKE_REWRITE_TEST ?= 1
# The packages whose tests need neither a real compiler nor a fixture build.
# Windows runs only these: the rest drive nested Cargo copies and processes,
# which are slow and fragile there, and the Windows lane's job is to prove the
# pure logic still compiles and passes.
SPIKE_PURE_PACKAGES ?= -p spike_contract -p spike_plan
SPIKE_ALL_PACKAGES ?= -p spike_contract -p spike_plan -p spike_harness \
	-p spike_test_backends -p spike_cli


all: release ## Default target builds release binary

clean: ## Remove build artefacts
	$(CARGO) clean
	rm -rf .uv-cache .uv-tools

fetch: clippy-snapshot ## Fetch dependencies and warm Dylint before tests
	# Fetch each future committed standalone fixture with `cargo fetch --locked --manifest-path <m>`.
	env -u CARGO_NET_OFFLINE $(CARGO) fetch $(CARGO_LOCKED)
	# The rewrite spike is one such committed standalone workspace, and its
	# own `Cargo.lock` is the lock `--locked` checks.
	env -u CARGO_NET_OFFLINE CARGO_TARGET_DIR="$(SPIKE_TARGET_DIR)" \
		$(CARGO) fetch $(CARGO_LOCKED) --manifest-path $(SPIKE_MANIFEST)
	$(WARM_DRIVER)
	mkdir -p "$(DYLINT_WARMUP_TARGET_DIR)"
	env -u CARGO_NET_OFFLINE $(CARGO) metadata --format-version 1 $(CARGO_LOCKED) > "$(NEXTTEST_CARGO_METADATA)"
	env -u CARGO_NET_OFFLINE $(CARGO) metadata --no-deps --format-version 1 $(CARGO_LOCKED) > "$(LLVM_COV_CARGO_METADATA)"
	env -u CARGO_NET_OFFLINE CARGO_TARGET_DIR="$(DYLINT_WARMUP_TARGET_DIR)" $(CARGO) build $(CARGO_LOCKED) -p dylint_testing --example cargo_test_driver

# ---------------------------------------------------------------------------
# Rewrite-materialization spike (ADR 0007)
#
# `cargo fmt --all` formats only the root workspace's members, so every root
# gate that should also cover the spike names it explicitly here. The spike is
# deliberately not a root member: neither candidate library may enter
# Whitaker's dependency graph before the spike selects one.
# ---------------------------------------------------------------------------

spike-rewrite-fmt: ## Format the rewrite spike workspace
	$(CARGO) fmt --manifest-path $(SPIKE_MANIFEST) --all

spike-rewrite-check-fmt: ## Verify the rewrite spike's formatting
	$(CARGO) fmt --manifest-path $(SPIKE_MANIFEST) --all -- --check

# The spike's own `clippy.toml` and lint tables are copies of the root's, kept
# honest by `crates/spike_cli/tests/lint_policy.rs`. `RUSTDOCFLAGS` denies
# warnings for the same reason the root's rustdoc run does.
spike-rewrite-lint: ## Lint the rewrite spike with warnings denied
	RUSTDOCFLAGS="$(RUSTDOC_FLAGS)" CARGO_TARGET_DIR="$(SPIKE_TARGET_DIR)" \
		$(CARGO) doc --manifest-path $(SPIKE_MANIFEST) $(CARGO_LOCKED) --workspace --no-deps
	CARGO_TARGET_DIR="$(SPIKE_TARGET_DIR)" $(CARGO) clippy \
		--manifest-path $(SPIKE_MANIFEST) $(CARGO_LOCKED) --workspace --all-targets \
		--all-features -- $(RUST_FLAGS)

spike-rewrite-check: spike-rewrite-check-fmt spike-rewrite-lint ## Verify formatting and lint the rewrite spike

# `--no-tests=fail` keeps a filter that stops matching from passing silently,
# and `--profile` is passed only when the caller set one, because the spike's
# nextest configuration defines `default` and `ci` and nothing else. The
# environment is scrubbed of the values the root test lane sets, so a nested
# Cargo run in a spike test compiles the fixture, not the workspace.
spike-rewrite-test: ## Run the rewrite spike's tests
	@export PATH="$$PATH:$(TOOL_PATH_SUFFIX)"; command -v "$(CARGO_NEXTEST)" >/dev/null || { echo "Install cargo-nextest (cargo install cargo-nextest)"; exit 1; }
	@if [ "$(OS)" = "Windows_NT" ]; then \
		echo "spike-rewrite-test: skipping spike_harness, spike_test_backends, and spike_cli on Windows:"; \
		echo "  they build fixture packages and spawn backend processes, which this lane does not run"; \
		$(SPIKE_NEXTEST) $(SPIKE_PURE_PACKAGES); \
	else \
		$(SPIKE_NEXTEST) $(SPIKE_ALL_PACKAGES); \
	fi

spike-rewrite-fixtures: ## Check the rewrite spike's shared fixture corpus against the compiler
	CARGO_TARGET_DIR="$(SPIKE_TARGET_DIR)" $(CARGO) run \
		--manifest-path $(SPIKE_MANIFEST) $(CARGO_LOCKED) -p spike_cli -- fixtures \
		--root "$(CURDIR)/spikes/rewrite-materialization"

# Pays for the nested builds the timed tests would otherwise start cold. Each
# nextest pass of `test` gets a build with its own environment, features and
# RUSTFLAGS (`TEST_PASS_ENV` and the two `*_PASS_RUSTFLAGS`), so the timed run
# reuses it; the nested-build tests then run once for real (see
# `NESTED_BUILD_FILTER`). The `ci` profile's allowances for them apply here too.
# Cargo prints `Fresh` for every unit of the second invocation: check with `-v`.
warm-test-builds: fetch ## Build the test binaries and nested builds `make test` times
	@export PATH="$$PATH:$(TOOL_PATH_SUFFIX)"; command -v "$(CARGO_NEXTEST)" >/dev/null || { echo "Install cargo-nextest (cargo install cargo-nextest)"; exit 1; }
	$(TEST_PASS_ENV) RUSTFLAGS="$(MAIN_PASS_RUSTFLAGS)" $(WARM_RUNNER) $(CARGO_LOCKED) $(TEST_CARGO_FLAGS) $(BUILD_JOBS) $(if $(NEXTEST_PROFILE),--profile $(NEXTEST_PROFILE)) --cargo-metadata "$(NEXTTEST_CARGO_METADATA)" --no-run
	$(TEST_PASS_ENV) RUSTFLAGS="$(CORE_PASS_RUSTFLAGS)" $(WARM_RUNNER) $(CARGO_LOCKED) $(CORE_TEST_CARGO_FLAGS) $(BUILD_JOBS) $(if $(NEXTEST_PROFILE),--profile $(NEXTEST_PROFILE)) --cargo-metadata "$(NEXTTEST_CARGO_METADATA)" --no-run
	$(TEST_PASS_ENV) RUSTFLAGS="$(MAIN_PASS_RUSTFLAGS)" $(WARM_RUNNER) $(CARGO_LOCKED) $(TEST_CARGO_FLAGS) $(BUILD_JOBS) $(if $(NEXTEST_PROFILE),--profile $(NEXTEST_PROFILE)) --cargo-metadata "$(NEXTTEST_CARGO_METADATA)" --no-tests=pass -E '$(NESTED_BUILD_FILTER)'

test: fetch warm-test-builds ## Run tests with warnings treated as errors
	@export PATH="$$PATH:$(TOOL_PATH_SUFFIX)"; command -v "$(CARGO_NEXTEST)" >/dev/null || { echo "Install cargo-nextest (cargo install cargo-nextest)"; exit 1; }
	@# Prefer dynamic linking during local `cargo test` runs to avoid rustc_private
	@# linkage pitfalls when building cdylib-based lints; `publish-check` omits
	@# this flag to exercise production-like linking behaviour.
	@# Run tests with backup/restore safeguard in a single shell with trap
	@# to ensure cleanup runs even when tests fail.
	@set -eu; \
	export PATH="$$PATH:$(TOOL_PATH_SUFFIX)"; \
	WHITAKER_BACKUP=""; \
	HAD_WHITAKER=false; \
	cleanup() { \
		EXIT_CODE=$$?; \
		if [ -n "$$WHITAKER_BACKUP" ] && [ -f "$$WHITAKER_BACKUP" ]; then \
			if [ "$$HAD_WHITAKER" = "true" ]; then \
				if [ ! -f "$(WHITAKER_SCRIPT)" ] || ! diff -q "$(WHITAKER_SCRIPT)" "$$WHITAKER_BACKUP" >/dev/null 2>&1; then \
					echo "ERROR: Tests modified $(WHITAKER_SCRIPT) - restoring backup"; \
					cp "$$WHITAKER_BACKUP" "$(WHITAKER_SCRIPT)"; \
					rm -f "$$WHITAKER_BACKUP"; \
					exit 1; \
				fi; \
			fi; \
			rm -f "$$WHITAKER_BACKUP"; \
		elif [ "$$HAD_WHITAKER" = "false" ] && [ -f "$(WHITAKER_SCRIPT)" ]; then \
			echo "ERROR: Tests created $(WHITAKER_SCRIPT) (file did not exist before tests)"; \
			if [ -n "$${CI:-}" ] || [ -n "$${WHITAKER_TEST_STRICT:-}" ]; then \
				echo "Cleaning up $(WHITAKER_SCRIPT) because strict test mode is enabled (CI/WHITAKER_TEST_STRICT)"; \
				rm -f "$(WHITAKER_SCRIPT)"; \
			else \
				echo "Leaving $(WHITAKER_SCRIPT) in place (not running under CI; set WHITAKER_TEST_STRICT=1 to enforce cleanup)"; \
			fi; \
			exit 1; \
		fi; \
		exit $$EXIT_CODE; \
	}; \
	trap cleanup EXIT; \
	WHITAKER_BACKUP=$$(mktemp "$${TMPDIR:-/tmp}/.whitaker-test-backup-XXXXXX"); \
	if cp "$(WHITAKER_SCRIPT)" "$$WHITAKER_BACKUP" 2>/dev/null; then \
		HAD_WHITAKER=true; \
	else \
		rm -f "$$WHITAKER_BACKUP"; \
		WHITAKER_BACKUP=""; \
	fi; \
	$(TEST_PASS_ENV) RUSTFLAGS="$(MAIN_PASS_RUSTFLAGS)" $(TEST_RUNNER) $(CARGO_LOCKED) $(TEST_CARGO_FLAGS) $(BUILD_JOBS) $(if $(NEXTEST_PROFILE),--profile $(NEXTEST_PROFILE)) --cargo-metadata "$(NEXTTEST_CARGO_METADATA)"; \
	$(TEST_PASS_ENV) RUSTFLAGS="$(CORE_PASS_RUSTFLAGS)" $(CORE_TEST_RUNNER) $(CARGO_LOCKED) $(CORE_TEST_CARGO_FLAGS) $(BUILD_JOBS) $(if $(NEXTEST_PROFILE),--profile $(NEXTEST_PROFILE)) --cargo-metadata "$(NEXTTEST_CARGO_METADATA)"; \
	RUSTUP_TOOLCHAIN="$(TEST_RUSTUP_TOOLCHAIN)" CARGO_TEST_DRIVER_EXAMPLE="$(CARGO_TEST_WRAPPER)" CARGO_NET_OFFLINE=true RUSTFLAGS="-C prefer-dynamic -Z force-unstable-if-unmarked $(RUST_FLAGS) $(DEV_STANDARD_FLAGS)" $(CARGO) test $(CARGO_LOCKED) -p dylint_testing --lib --test cargo_test_driver --no-default-features $(BUILD_JOBS); \
	$(MAKE) test-root-lib; \
	if [ "$(SPIKE_REWRITE_TEST)" = "1" ]; then \
		$(MAKE) spike-rewrite-test; \
	fi; \
	if [ "$${ACT_WORKFLOW_TESTS:-0}" = "1" ]; then \
		$(MAKE) workflow-test; \
	fi

# The root package's test binaries cannot build under `--all-features`: the
# `dylint-driver` feature pulls `rustc_private`, and rustc then reports "cannot
# satisfy dependencies so `std` only shows up once" for the 19 prelude crates.
# The root library does build, so its unit tests run here, and `--lib` is what
# keeps this target inside that buildable shape.
#
# The root library carries unit tests of its own (the adapters, including
# forwarding and library-path resolution), and this target runs them on their
# own, so a regression there is reported by a gate that names the package.
#
# `nextest run` is spelled out rather than taken from `TEST_RUNNER` so that
# `make coverage` still exercises these tests without instrumenting them: the
# coverage run already writes `lcov.info` through its own `--output-path`, and
# a second instrumented invocation would replace that file instead of adding
# to it.
test-root-lib: ## Run the whitaker root library unit tests on their own
	@export PATH="$$PATH:$(TOOL_PATH_SUFFIX)"; command -v cargo-nextest >/dev/null || { echo "Install cargo-nextest (cargo install cargo-nextest)"; exit 1; }
	CARGO_NET_OFFLINE=true RUSTFLAGS="$(RUST_FLAGS)" $(CARGO) nextest run $(CARGO_LOCKED) -p whitaker --lib --all-features $(BUILD_JOBS) $(if $(NEXTEST_PROFILE),--profile $(NEXTEST_PROFILE))

# The scheduled mutation caller passes `--workspace` with no feature
# selection, so cargo-mutants mutates every package and tests each one with
# its default features under nextest, the runner every other gate uses. `--all-features` enabled `dylint-driver` on the lint
# crates instead, Cargo unified it into their integration-test binaries, and
# those cannot link `rustc_private`: every shard of run 33961579896 failed
# its baseline with 19 duplicate-dependency errors before testing a mutant.
# The binaries that failed were `ui_harness`, `lint_template`, and
# `config_loading`, now in `whitaker_lint_core`. Reproduce those two
# packages' baselines here, with the lane's standard `-D warnings` and none
# of the Dylint dynamic-linking flags, so a pull request notices when either
# baseline stops linking. `make test` adds
# `-C prefer-dynamic -Z force-unstable-if-unmarked` and runs the core
# package with Nextest and `--no-default-features`, so neither shape is this
# one. Keep each command's feature selection as cargo-mutants runs it, and
# keep the command to the two packages the original failure reached: the
# caller now mutates every member, so this guard covers those two shapes
# rather than the whole package set. Use no `--all-features`, `--features`,
# `--all-targets`, Nextest, or Dylint dynamic-linking flags; `--locked` is
# this repository's addition, keeping the gate reproducible.
mutation-baseline: ## Run the mutation workflow's default-feature baselines
	$(CARGO) test $(CARGO_LOCKED) -p whitaker
	$(CARGO) test $(CARGO_LOCKED) -p whitaker_lint_core

# The compile-only twin of `mutation-baseline`, with the same packages and
# feature selection and therefore the same test binaries. `coverage-check` runs
# it, so that a baseline which stops linking fails the pull request without
# repeating the tests other lanes execute.
mutation-baseline-build: ## Compile the mutation baselines' tests without running them
	$(CARGO) test $(CARGO_LOCKED) -p whitaker --no-run
	$(CARGO) test $(CARGO_LOCKED) -p whitaker_lint_core --no-run

coverage: ## Generate LCOV coverage over the CI-tested crate subset
	@# Reuse the `test` recipe verbatim (same TEST_CARGO_FLAGS excludes,
	@# same prefer-dynamic RUSTFLAGS, same WHITAKER_SCRIPT safeguard) but
	@# swap both drivers to `cargo llvm-cov nextest`. This keeps the
	@# instrumented run in lockstep with the plain test run: the 11
	@# CI-excluded crates (rustc_* proxy shims, `whitaker_lint_core`, and the
	@# three lint crates whose dylint UI tests are excluded) stay excluded,
	@# so coverage never attempts a bare `--workspace` build the suite
	@# cannot support, and the separate feature-free `whitaker_lint_core`
	@# pass still contributes its lines to the same report.
	@# Both passes use `--no-report`, which retains coverage data between
	@# them so one final `report` step writes the composed LCOV file.
	@# `--no-report` and `--no-clean` are mutually exclusive in
	@# cargo-llvm-cov, so neither pass may add `--no-clean`.
	@# LLVM coverage maps carry source locations without DWARF debug info.
	@# Omit optional symbols from this throwaway target to limit runner disk use.
	@export PATH="$$PATH:$(TOOL_PATH_SUFFIX)"; command -v "$(CARGO_LLVM_COV)" >/dev/null || { echo "Install cargo-llvm-cov (cargo install cargo-llvm-cov)"; exit 1; }
	@# `fetch` builds the `cargo_test_driver` wrapper for the host, so an
	@# inherited cross-compilation target would leave it under a triple
	@# subdirectory this recipe cannot execute. Reject that configuration
	@# instead of running the tests through a wrapper that is not there.
	@if [ -n "$${CARGO_BUILD_TARGET:-}" ]; then echo "make coverage runs the host-built cargo_test_driver wrapper; unset CARGO_BUILD_TARGET"; exit 1; fi
	@export CARGO_LLVM_COV_TARGET_DIR="$(COVERAGE_TARGET_DIR)" \
		CARGO_TARGET_DIR="$(COVERAGE_TARGET_DIR)" \
		LLVM_PROFILE_FILE_NAME="$(COVERAGE_PROFILE_FILE_NAME)" \
		CARGO_PROFILE_DEV_DEBUG=0 CARGO_PROFILE_TEST_DEBUG=0; \
		$(CARGO) llvm-cov clean --workspace && \
		$(MAKE) test CARGO_TEST_CARGO="$(CARGO_TEST_WRAPPER)" \
			CARGO_TEST_METADATA_CACHE="$(LLVM_COV_CARGO_METADATA)" \
			TEST_RUNNER="$(CARGO_LLVM_COV) llvm-cov nextest --no-report -E '$(COVERAGE_NEXTEST_FILTER)'" \
			CORE_TEST_RUNNER="$(CARGO_LLVM_COV) llvm-cov nextest --no-report" \
			WARM_RUNNER=true && \
		$(CARGO) llvm-cov report --lcov --output-path $(COVERAGE_OUTPUT)

coverage-build: ## Compile the instrumented tests `make coverage` builds, without running them
	@# Same crate subset, RUSTFLAGS and target directory as `coverage`, so the
	@# compiler cache a later `make coverage` reads is warm. `cargo llvm-cov
	@# nextest --no-run` would only report, so the stand-in script builds with
	@# `cargo nextest run --no-run` under `cargo llvm-cov show-env`. The test
	@# recipe executes `$(TEST_RUNNER)` and `$(CORE_TEST_RUNNER)` directly, so
	@# the stand-in is named in `CARGO` and in both runners; a bare `nextest`
	@# is not on `PATH`, and its instrumentation setup would be skipped
	@# otherwise.
	@export PATH="$$PATH:$(TOOL_PATH_SUFFIX)"; command -v cargo-llvm-cov >/dev/null || { echo "Install cargo-llvm-cov (cargo install cargo-llvm-cov)"; exit 1; }
	@CARGO_LLVM_COV_TARGET_DIR="$(COVERAGE_TARGET_DIR)" \
		CARGO_TARGET_DIR="$(COVERAGE_TARGET_DIR)" \
		LLVM_PROFILE_FILE_NAME="$(COVERAGE_PROFILE_FILE_NAME)" \
		CARGO_PROFILE_DEV_DEBUG=0 CARGO_PROFILE_TEST_DEBUG=0 \
		$(MAKE) test CARGO="$(COVERAGE_BUILD_CARGO)" SPIKE_REWRITE_TEST=0 \
			TEST_RUNNER="$(COVERAGE_BUILD_CARGO) nextest run --no-run -E '$(COVERAGE_NEXTEST_FILTER)'" \
			CORE_TEST_RUNNER="$(COVERAGE_BUILD_CARGO) nextest run --no-run" \
			WARM_RUNNER=true

trybuild-contracts: ## Run the trybuild compile-contract tests, which `make coverage` skips
	@# `make coverage` leaves nine of these out (see TRYBUILD_CONTRACT_FILTER), so
	@# a developer runs them here, plain and uninstrumented, under the `ci`
	@# profile that gives them their serial group and build-sized allowance.
	@# Filter both passes: the separate `whitaker_lint_core` pass would
	@# otherwise run that crate's whole suite, so an unrelated core failure
	@# could fail this focused target. No contract test lives in
	@# `whitaker_lint_core` today, so its filtered pass matches nothing;
	@# `--no-tests=pass` keeps that expected emptiness from failing the target
	@# while still running a contract test if one moves there.
	@$(MAKE) test NEXTEST_PROFILE=ci SPIKE_REWRITE_TEST=0 \
		TEST_RUNNER="$(CARGO_NEXTEST) nextest run -E '$(TRYBUILD_CONTRACT_FILTER)'" \
		CORE_TEST_RUNNER="$(CARGO_NEXTEST) nextest run --no-tests=pass -E '$(TRYBUILD_CONTRACT_FILTER)'" \
		WARM_RUNNER=true

test-doc: ## Run the workspace doctests, which no other lane executes
	@# `cargo llvm-cov nextest` runs no doctests and `--all-targets` excludes
	@# them, so this target is the only place they run. The RUSTFLAGS here
	@# deliberately omit the `-C prefer-dynamic -Z force-unstable-if-unmarked`
	@# pair the test lane uses: a doctest is compiled as a separate crate, and
	@# `force-unstable-if-unmarked` then makes every one of them fail to load
	@# its own library at `E0658`.
	RUSTFLAGS="$(RUST_FLAGS) $(DEV_STANDARD_FLAGS)" $(CARGO) test --doc $(CARGO_LOCKED) $(DOCTEST_CARGO_FLAGS) $(BUILD_JOBS)
	@# `whitaker_lint_core` is excluded above because Cargo unifies the
	@# `dylint-driver` feature for an all-features run. Its doctests do run in
	@# the feature-free configuration, which is the same configuration
	@# CORE_TEST_CARGO_FLAGS exercises for its unit tests.
	RUSTFLAGS="$(RUST_FLAGS) $(DEV_STANDARD_FLAGS)" $(CARGO) test $(CARGO_LOCKED) $(CORE_TEST_CARGO_FLAGS) --doc $(BUILD_JOBS)
	@# `macro_aware_cognitive_complexity` is excluded from the all-features
	@# lane above because its `dylint-driver` feature links `rustc_private`,
	@# which a doctest crate cannot enable. Its policy examples are
	@# compiler-free, so run them with the default feature set, where they
	@# compile and pass.
	RUSTFLAGS="$(RUST_FLAGS) $(DEV_STANDARD_FLAGS)" $(CARGO) test --doc $(CARGO_LOCKED) -p macro_aware_cognitive_complexity $(BUILD_JOBS)
	@# `brain_type` is excluded from the all-features lane for the same reason;
	@# its policy examples are compiler-free and run with the default features.
	RUSTFLAGS="$(RUST_FLAGS) $(DEV_STANDARD_FLAGS)" $(CARGO) test --doc $(CARGO_LOCKED) -p brain_type $(BUILD_JOBS)

workflow-test: workflow-test-deps ## Run opt-in GitHub workflow smoke tests with act + pytest
	@export PATH="$$PATH:$(TOOL_PATH_SUFFIX)"; command -v act >/dev/null || { echo "Install act to run workflow tests"; exit 1; }
	@export PATH="$$PATH:$(TOOL_PATH_SUFFIX)"; command -v $(UV) >/dev/null || { echo "uv is required for workflow tests"; exit 1; }
	@test -x "$(WORKFLOW_TEST_VENV)/bin/python" || { \
		echo "workflow-test virtualenv is missing or invalid:"; \
		echo "  expected: $(WORKFLOW_TEST_VENV)/bin/python"; \
		echo "Run 'make workflow-test-deps' to create or refresh the virtualenv."; \
		exit 1; \
	}
	@ACT_WORKFLOW_TESTS=1 $(WORKFLOW_TEST_VENV)/bin/python -m pytest tests/workflows

# Worker count for the contract suite's pytest-xdist `-n`. CI passes the
# runner's vCPU budget (`LINUX_RUNNER_VCPUS`) so `auto` cannot oversubscribe it.
PYTEST_XDIST_WORKERS ?= auto

test-workflow-contracts: ## Validate the CV-005 CodeScene contracts and the workflow caller contracts
	@export PATH="$$PATH:$(TOOL_PATH_SUFFIX)"; command -v $(UV) >/dev/null || { echo "uv is required for workflow contract tests"; exit 1; }
	@export PATH="$$PATH:$(TOOL_PATH_SUFFIX)"; $(CV005_CONTRACTS) check --repository .
	@export PATH="$$PATH:$(TOOL_PATH_SUFFIX)"; $(UV) run --with 'pytest>=8' --with 'pyyaml>=6' --with 'ruamel.yaml>=0.19.1,<0.20' --with 'hypothesis>=6' --with 'pytest-xdist==3.8.0' pytest tests/workflow_contracts --doctest-modules -q -n $(PYTEST_XDIST_WORKERS) --dist loadfile

# The checker suites below (markdown format, glibc baseline, prune safety,
# sccache health, clippy nightly gap, skill metadata) run serial: each target is
# 5 to 38 tests and takes 0 to 16 s in CI (jobs API, 2026-12-07 and
# 2026-12-11), so xdist's worker start-up would cost more than it saves.
test-markdown-format: ## Validate the Markdown formatter checker
	@PYTHONPATH=scripts $(UV_ENV) $(UV) run --no-project --python 3.14 \
		--with pytest==9.0.2 --with hypothesis==6.151.9 \
		python -m pytest scripts/tests/test_check_markdown_format.py -c /dev/null \
		--rootdir=. -p no:cacheprovider

test-glibc-baseline: ## Validate the Linux release glibc-baseline checker
	@$(UV_ENV) $(UV) run --no-project --python 3.14 \
		--with pytest==9.0.2 --with hypothesis==6.151.9 \
		python -m pytest scripts/tests/test_check_glibc_baseline.py -c /dev/null \
		--rootdir=. -p no:cacheprovider

test-prune-safety: ## Validate the checker that stops unprunable lint archives publishing
	@$(UV_ENV) $(UV) run --no-project --python 3.14 \
		--with pytest==9.0.2 --with hypothesis==6.151.9 \
		python -m pytest scripts/tests/test_check_prune_safety.py \
		scripts/tests/test_check_prune_safety_rules.py \
		scripts/tests/test_check_prune_safety_rules_property.py -c /dev/null \
		--rootdir=. -p no:cacheprovider --doctest-modules \
		scripts/check_prune_safety.py scripts/prune_safety_rules.py

test-sccache-health: ## Validate the sccache health checker the gha lanes run
	@$(UV_ENV) $(UV) run --no-project --python 3.14 \
		--with pytest==9.0.2 --with hypothesis==6.151.9 \
		python -m pytest scripts/tests/test_check_sccache_health.py -c /dev/null \
		--rootdir=. -p no:cacheprovider --doctest-modules \
		scripts/check_sccache_health.py

# The checker suite and its doctests, run once per selected Cyclopts release.
CLIPPY_NIGHTLY_GAP_PYTEST = python -m pytest \
	scripts/tests/test_check_clippy_nightly_gap.py \
	scripts/tests/test_check_clippy_nightly_gap_fetch.py \
	scripts/tests/test_check_clippy_nightly_gap_cli.py \
	-c /dev/null --rootdir=. -p no:cacheprovider --doctest-modules \
	scripts/check_clippy_nightly_gap.py

test-clippy-nightly-gap: ## Validate the scheduled Clippy nightly-gap checker
	@$(UV_ENV) $(UV) run --no-project --python 3.14 \
		--with pytest==9.0.2 --with hypothesis==6.151.9 \
		--with cyclopts==$(CYCLOPTS_MINIMUM_VERSION) \
		$(CLIPPY_NIGHTLY_GAP_PYTEST)
	@$(UV_ENV) $(UV) run --no-project --python 3.14 \
		--with pytest==9.0.2 --with hypothesis==6.151.9 \
		--with cyclopts==$(CYCLOPTS_VERSION) \
		$(CLIPPY_NIGHTLY_GAP_PYTEST)

test-skill-metadata-check: ## Validate the Agent Skills metadata checker
	@$(UV_ENV) $(UV) run --no-project --python 3.14 \
		--with pyyaml==$(PYYAML_VERSION) --with pytest==9.0.2 \
		python -m pytest scripts/tests/test_check_skill_metadata.py -c /dev/null \
		--rootdir=. -p no:cacheprovider

workflow-test-deps: ## Install Python dependencies for workflow tests
	@export PATH="$$PATH:$(TOOL_PATH_SUFFIX)"; command -v $(UV) >/dev/null || { echo "uv is required for workflow tests"; exit 1; }
	@export PATH="$$PATH:$(TOOL_PATH_SUFFIX)"; $(UV) venv --allow-existing $(WORKFLOW_TEST_VENV)
	@export PATH="$$PATH:$(TOOL_PATH_SUFFIX)"; $(UV) pip install --python $(WORKFLOW_TEST_VENV)/bin/python -r tests/workflows/requirements.txt

skill-frontmatter-lint: ## Lint the YAML frontmatter of every skill manifest
	@# `errexit` and `pipefail` fail the target on the first offending manifest.
	@# Without them the loop exits with the status of its final iteration, so a
	@# conformant trailing skill masks a malformed earlier one, and an unreadable
	@# manifest is reported only by the pipeline.
	@set -euo pipefail; for skill_dir in $(SKILL_DIRS); do \
		skill_file="$${skill_dir%/}/SKILL.md"; \
		echo "yamllint $$skill_file frontmatter"; \
		awk 'NR == 1 { if ($$0 != "---") exit 1; print; next } $$0 == "---" { found = 1; print; exit } { print } END { if (!found) exit 1 }' "$$skill_file" | $(YAMLLINT) -d '$(SKILL_YAMLLINT_CONFIG)' -; \
	done

skill-manifest-validate: ## Validate every skill directory against the Agent Skills schema
	@set -eu; for skill_dir in $(SKILL_DIRS); do \
		echo "skills-ref validate $$skill_dir"; \
		$(SKILLS_REF) validate "$$skill_dir"; \
	done

skill-metadata-check: ## Reject skill metadata that is not a mapping of strings
	@# `set -e` stops the loop on the first offending manifest; without it the
	@# loop exits with the status of its final iteration, so a conformant
	@# trailing skill masks a malformed earlier one.
	@set -eu; $(UV_ENV) $(UV) run --no-project --python 3.14 \
		scripts/check_skill_metadata.py $(SKILL_DIRS)

skill-manifest-check: skill-frontmatter-lint skill-manifest-validate skill-metadata-check ## Validate every shipped skill manifest

# Interrogate measures docstring presence over every Python file the repository
# owns. Add a new Python directory to INTERROGATE_TARGETS. No `--python` pin: a
# managed interpreter would be downloaded, and a PyO3 build could link it.
INTERROGATE_VERSION ?= 1.7.0
INTERROGATE_TARGETS ?= installer/scripts scripts tests
# Level 2 prints a MISSED row per undocumented definition, which the
# `interrogate` target fails on: the rounded percentage alone passes a lone gap.
INTERROGATE_FLAGS ?= -vv --fail-under 100
INTERROGATE = $(UV) tool run \
	--from 'interrogate==$(INTERROGATE_VERSION)' interrogate

# Interrogate rounds its percentage to one decimal, so `--fail-under 100` alone
# passes a lone gap in a large repository; fail on any MISSED row as well.
interrogate: ## Enforce complete Python docstring coverage
	@report="$$($(INTERROGATE) $(INTERROGATE_FLAGS) $(INTERROGATE_TARGETS))"; \
	  status=$$?; \
	  printf '%s\n' "$$report"; \
	  test "$$status" -eq 0 || exit "$$status"; \
	  if printf '%s\n' "$$report" | grep -q '| *MISSED *|'; then \
	    printf '%s\n' 'interrogate: undocumented definitions remain; see the MISSED rows above' >&2; \
	    exit 1; \
	  fi

# `skill-manifest-check` is a prerequisite rather than part of either half:
# it validates the shipped skill manifests, which neither rustdoc nor the
# Dylint suite reads. Keeping it on the composed target means `make lint`
# still starts by rejecting a malformed manifest.
lint: interrogate skill-manifest-check lint-python lint-clippy lint-whitaker spike-rewrite-lint ## Run ruff, rustdoc, Clippy, and the Whitaker Dylint suite

# Ruff discovers its own source set from the repository root, guided by the
# checked-in `ruff.toml`: every Python file, tracked or untracked, that Git
# does not ignore. Naming directories here would reintroduce the two-file
# scope this gate was created to remove.
lint-python: ## Lint every Python file with Ruff
	@export PATH="$$PATH:$(TOOL_PATH_SUFFIX)"; \
	$(RUFF) check .

lint-clippy: ## Run rustdoc and Clippy with warnings denied
	RUSTDOCFLAGS="$(RUSTDOC_FLAGS)" $(CARGO) doc $(CARGO_LOCKED) --workspace --no-deps
	$(CARGO) clippy $(CARGO_LOCKED) $(CARGO_FLAGS) -- $(RUST_FLAGS)

# `--lib whitaker_suite` rather than `--all`: cargo-dylint warns and exits 0
# when it discovers no libraries, so `--all` would let a missing or
# partially-installed suite pass the gate silently. Naming the aggregate
# library makes that case an error. `whitaker_suite` aggregates every lint
# crate, so it covers the same lints `--all` would have run.
lint-whitaker: ## Run the Whitaker Dylint suite with warnings denied
	@export PATH="$$PATH:$(TOOL_PATH_SUFFIX)"; \
	RUSTFLAGS="$(RUST_FLAGS)" $(WHITAKER) --lib whitaker_suite -- $(WHITAKER_PACKAGES) --all-targets --all-features && \
	RUSTFLAGS="$(RUST_FLAGS)" $(WHITAKER) --lib whitaker_suite -- $(WHITAKER_FIXTURE_PACKAGES) --lib --bins --tests --benches --example 'pass_*' --all-features

fmt: ## Format Rust, Markdown, and Python sources
	$(CARGO) fmt --all
	$(CARGO) fmt --manifest-path $(SPIKE_MANIFEST) --all
	export PATH="$$PATH:$(TOOL_PATH_SUFFIX)"; $(MDTABLEFIX) --in-place $(MDTABLEFIX_SELECT) $(MDTABLEFIX_RULES)
	export PATH="$$PATH:$(TOOL_PATH_SUFFIX)"; $(MDLINT) --fix "**/*.md"
	@export PATH="$$PATH:$(TOOL_PATH_SUFFIX)"; $(RUFF) format .

check-fmt: ## Verify Rust, Markdown, and Python formatting
	$(CARGO) fmt --all -- --check
	$(CARGO) fmt --manifest-path $(SPIKE_MANIFEST) --all -- --check
	$(MDTABLEFIX) --check $(MDTABLEFIX_SELECT) $(MDTABLEFIX_RULES)
	@export PATH="$$PATH:$(TOOL_PATH_SUFFIX)"; $(RUFF) format --check .

markdownlint: spelling ## Lint Markdown files and enforce spelling
	export PATH="$$PATH:$(TOOL_PATH_SUFFIX)"; $(MD_FILES_FIND) | xargs -0 -r "$(MDLINT)"

spelling: ## Enforce en-GB-oxendict in tracked text
	$(TYPOS_CONFIG_BUILDER) gate --repository . --scope all

nixie:
	# Probe candidates by creating a directory: writable permissions alone do
	# not show whether the filesystem still has space for Nixie's scratch files.
	export PATH="$$PATH:$(TOOL_PATH_SUFFIX)"; \
	nixie_tmpdir=""; \
	for candidate in "$${XDG_RUNTIME_DIR:-}" "$${TMPDIR:-}" \
		"/run/user/$$(id -u)" "$${HOME:-}" /tmp /var/tmp /usr/tmp .; do \
		[ -n "$$candidate" ] || continue; \
		[ -d "$$candidate" ] && [ -w "$$candidate" ] && [ -x "$$candidate" ] || continue; \
		probe="$$(mktemp -d "$$candidate/nixie.XXXXXX" 2>/dev/null)" || continue; \
		rmdir "$$probe" || continue; \
		nixie_tmpdir="$$candidate"; \
		break; \
	done; \
	if [ -z "$$nixie_tmpdir" ]; then \
		echo "nixie: no usable temporary directory is available" >&2; \
		exit 1; \
	fi; \
	TMPDIR="$$nixie_tmpdir" $(NIXIE) --renderer merman

typecheck:
	RUSTFLAGS="-C prefer-dynamic -Z force-unstable-if-unmarked $(RUST_FLAGS) $(DEV_STANDARD_FLAGS)" $(CARGO) check $(CARGO_LOCKED) $(CARGO_FLAGS)

# The shared rust-prover-tools package owns Kani and Verus acquisition and the
# Verus run. CI installs through the shared install-prover-tools action; these
# targets are the local equivalent. The revision is read from one file.
override PROVER_TOOLS_REF := $(strip $(shell awk '/^ref:/ { print $$2; exit }' tools/rust-prover-tools/REF))
PROVER_TOOLS ?= $(UV) tool run --python 3.14 \
	--from git+https://github.com/leynos/rust-prover-tools@$(PROVER_TOOLS_REF) prover-tools
export PROVER_TOOLS

# The tool's prebuilt Kani covers Linux x86_64 only, so any other host builds it;
# Verus ships a release per host, each digest in tools/verus/SHA256SUMS. Windows
# has no pinned Verus digest and is not supported by these targets.
HOST_KERNEL := $(shell uname -s)
HOST_MACHINE := $(shell uname -m)
KANI_INSTALL_FLAGS ?= $(if $(and $(filter Linux,$(HOST_KERNEL)),$(filter x86_64,$(HOST_MACHINE))),,--compile)
VERUS_TARGET ?= $(strip $(if $(filter Darwin,$(HOST_KERNEL)),$(if $(filter arm64,$(HOST_MACHINE)),arm64-macos,x86-macos),$(if $(and $(filter Linux,$(HOST_KERNEL)),$(filter x86_64,$(HOST_MACHINE))),x86-linux)))

install-kani: ## Install the pinned Kani release (front-end in CARGO_HOME/bin, bundle in KANI_HOME)
	$(PROVER_TOOLS) kani install --repo-root . $(KANI_INSTALL_FLAGS)

install-verus: ## Install the pinned Verus release under .verus/<version>
	@test -n "$(VERUS_TARGET)" || { \
		echo "install-verus: no Verus release for $(HOST_KERNEL) $(HOST_MACHINE); set VERUS_TARGET to override" >&2; \
		exit 1; \
	}
	$(PROVER_TOOLS) verus install --repo-root . --target $(VERUS_TARGET)

# `make test` runs `whitaker_lint_core` without `dylint-driver`, because the
# feature links compiler-private crates. This target runs that crate's gated
# tests on demand, which is where the compiler-bound helpers are exercised.
test-lint-core-gated: ## Run the `dylint-driver`-gated whitaker_lint_core tests
	RUSTFLAGS="$(RUST_FLAGS) $(DEV_STANDARD_FLAGS)" $(CARGO) test $(CARGO_LOCKED) \
		-p whitaker_lint_core --features dylint-driver --lib

verus: ## Run the pinned Verus proof sidecar
	./scripts/run-verus.sh
	# The combined run above cannot attribute a summary to one proof file, so
	# repeat the small brain_type group alone to enforce its pinned count.
	VERUS_EXPECTED_VERIFIED=$(BRAIN_TYPE_VERIFIED_COUNT) ./scripts/run-verus.sh brain-type

verus-clone-detector: ## Run clone-detector Verus proofs
	./scripts/run-verus.sh clone-detector

verus-string-literals: ## Run pure string-literal Verus proof
	./scripts/run-verus.sh string-literals

verus-async-trait: ## Run async-trait family Verus proofs and the mirror tripwire
	./scripts/check-verus-async-trait-mirror.sh
	./scripts/run-verus.sh async-trait

verus-brain-type: ## Run the brain_type gate Verus proof against its pinned count
	VERUS_EXPECTED_VERIFIED=$(BRAIN_TYPE_VERIFIED_COUNT) ./scripts/run-verus.sh brain-type

verus-node-origin: ## Run the node-origin provenance Verus proof
	./scripts/run-verus.sh verus/node_origin.rs

verus-paragraph: ## Run the paragraph I/O Verus proof
	./scripts/run-verus.sh paragraph

# The rewrite spike's edit-plan kernel. Its model is independent of the spike's
# Rust types, so the proof transfers to the production kernel when 14.2.1 lifts
# it.
verus-rewrite-edit-plan: ## Run the rewrite edit-plan Verus proof
	./scripts/run-verus.sh rewrite-edit-plan

kani: ## Run practical Kani sidecar harnesses
	./scripts/run-kani.sh

kani-clone-detector: ## Run clone-detector Kani harnesses
	./scripts/run-kani.sh clone-detector

kani-string-literals: ## Run pure string-literal Kani harnesses
	./scripts/run-kani.sh string-literals

install-smoke: ## Install whitaker-installer and verify basic functionality
	set -eu; \
	TMP_DIR=$$(mktemp -d); \
	trap 'rm -rf "$$TMP_DIR"' 0 INT TERM HUP; \
	$(CARGO) install --path installer --root "$$TMP_DIR" --locked; \
	export PATH="$$TMP_DIR/bin:$$PATH"; \
	SYSROOT=$$(rustc --print sysroot); \
	HOST_TRIPLE=$$(rustc -vV | awk -F ': ' '/host:/ {print $$2}'); \
	RUSTLIB_DIR="$$SYSROOT/lib/rustlib/$$HOST_TRIPLE/lib"; \
	export LD_LIBRARY_PATH="$$RUSTLIB_DIR:$${LD_LIBRARY_PATH:-}"; \
	command -v whitaker-installer >/dev/null; \
	whitaker-installer --help >/dev/null; \
	whitaker-installer --version >/dev/null

installer-msrv-check: ## Install whitaker-installer with its declared MSRV
	set -eu; \
	$(SCRATCH_ROOT_CHECK); \
	TMP_DIR="$(INSTALLER_MSRV_DIR)"; \
	rm -rf -- "$$TMP_DIR"; \
	mkdir -p "$$TMP_DIR"; \
	trap 'rm -rf -- "$$TMP_DIR"' EXIT INT TERM HUP; \
	CARGO="$(CARGO)" INSTALLER_MSRV_SCRATCH="$$TMP_DIR" python3 scripts/check_installer_msrv.py

release-installer-dry-run: ## Build and package the host-platform release archives
	set -eu; \
	[ -n "$(CARGO)" ] || { echo "Install cargo to run release-installer-dry-run"; exit 1; }; \
	for tool in awk jq mktemp rustc uv; do \
		command -v "$$tool" >/dev/null || { echo "Install $$tool to run release-installer-dry-run"; exit 1; }; \
	done; \
	TMP_DIR=$$(mktemp -d); \
	trap 'rm -rf "$$TMP_DIR"' 0 INT TERM HUP; \
	if [ -n "$(RELEASE_DIST_DIR)" ]; then \
		DIST_DIR="$(RELEASE_DIST_DIR)"; \
		if [ -d "$$DIST_DIR" ] && [ -n "$$(ls -A "$$DIST_DIR")" ]; then \
			echo "RELEASE_DIST_DIR must be empty or absent: $$DIST_DIR"; \
			exit 1; \
		fi; \
	else \
		DIST_DIR="$$TMP_DIR/dist"; \
	fi; \
	mkdir -p "$$DIST_DIR"; \
	HOST_TRIPLE=$$(rustc -vV | awk -F ': ' '/host:/ {print $$2}'); \
	VERSION=$$($(CARGO) metadata $(CARGO_LOCKED) --no-deps --format-version 1 | jq -r '.packages[] | select(.name == "whitaker") | .version'); \
	if [ -z "$$VERSION" ]; then \
		echo "Failed to extract the workspace version from Cargo metadata"; \
		exit 1; \
	fi; \
	case "$$VERSION" in \
		*+*) \
			echo "Release version $$VERSION contains SemVer build metadata ('+'), which cargo binstall strips"; \
			exit 1; \
			;; \
	esac; \
	$(CARGO) build $(CARGO_LOCKED) $(BUILD_JOBS) -p whitaker-installer --release --target "$$HOST_TRIPLE"; \
	$(CARGO) build $(CARGO_LOCKED) $(BUILD_JOBS) -p whitaker --release --target "$$HOST_TRIPLE"; \
	$(CARGO) build $(CARGO_LOCKED) $(BUILD_JOBS) --release -p whitaker-installer --features release-tools --bin whitaker-package-installer --target "$$HOST_TRIPLE"; \
	case "$$HOST_TRIPLE" in \
		*windows*) \
			INSTALLER_BIN="target/$$HOST_TRIPLE/release/whitaker-installer.exe"; \
			CLI_BIN="target/$$HOST_TRIPLE/release/whitaker.exe"; \
			PACKAGER="./target/$$HOST_TRIPLE/release/whitaker-package-installer.exe"; \
			EXT="zip"; \
			BIN_SUFFIX=".exe"; \
			;; \
		*) \
			INSTALLER_BIN="target/$$HOST_TRIPLE/release/whitaker-installer"; \
			CLI_BIN="target/$$HOST_TRIPLE/release/whitaker"; \
			PACKAGER="./target/$$HOST_TRIPLE/release/whitaker-package-installer"; \
			EXT="tgz"; \
			BIN_SUFFIX=""; \
			;; \
	esac; \
	for package in whitaker-installer whitaker; do \
		if [ "$$package" = whitaker ]; then \
			binary="$$CLI_BIN"; \
			ARCHIVE_GLOB="$$DIST_DIR/whitaker-$$HOST_TRIPLE-v$$VERSION.$$EXT"; \
		else \
			binary="$$INSTALLER_BIN"; \
			ARCHIVE_GLOB="$$DIST_DIR/whitaker-installer-$$HOST_TRIPLE-v$$VERSION.$$EXT"; \
		fi; \
		"$$PACKAGER" \
			--package "$$package" \
			--crate-version "$$VERSION" \
			--target "$$HOST_TRIPLE" \
			--binary-path "$$binary" \
			--output-dir "$$DIST_DIR"; \
		if [ ! -f "$$ARCHIVE_GLOB" ]; then \
			echo "Expected $$package archive at $$ARCHIVE_GLOB"; \
			exit 1; \
		fi; \
	done; \
	scripts/generate_checksums.py "$$DIST_DIR"; \
	scripts/release_assets.py check-archive \
		"$$DIST_DIR/whitaker-installer-$$HOST_TRIPLE-v$$VERSION.$$EXT" \
		--member "whitaker-installer-$$HOST_TRIPLE-v$$VERSION/whitaker-installer$$BIN_SUFFIX"; \
	scripts/release_assets.py check-archive \
		"$$DIST_DIR/whitaker-$$HOST_TRIPLE-v$$VERSION.$$EXT" \
		--member "whitaker-$$HOST_TRIPLE-v$$VERSION/whitaker$$BIN_SUFFIX"; \
	scripts/release_assets.py check-complete "$$DIST_DIR" \
		--version "$$VERSION" --host-target "$$HOST_TRIPLE"; \
	"$$CLI_BIN" --version

# The Rust suite is executed once per pull request, by the coverage lane.
# This target therefore builds and validates the packages without re-running
# it; see "One gate per executed test set" in the developers' guide.
publish-check: clippy-snapshot ## Build and validate packages before publishing
	set -eu; \
	export PATH="$$PATH:$(TOOL_PATH_SUFFIX)"; \
	PINNED_TOOLCHAIN=$$(awk -F '\"' '/^channel/ {print $$2}' rust-toolchain.toml); \
	TOOLCHAIN="$$PINNED_TOOLCHAIN"; \
	ORIG_DIR="$(CURDIR)"; \
	rustup component add --toolchain "$$TOOLCHAIN" rust-src rustc-dev llvm-tools-preview; \
	RUSTFLAGS="$(RUST_FLAGS)" $(CARGO) build $(CARGO_LOCKED) --workspace --all-features $(BUILD_JOBS); \
	$(SCRATCH_ROOT_CHECK); \
	TMP_DIR="$(PUBLISH_CHECK_DIR)"; \
	rm -rf -- "$$TMP_DIR"; \
	mkdir -p "$$TMP_DIR"; \
	trap 'rm -rf "$$TMP_DIR"' 0 INT TERM HUP; \
	DYLINT_TOOLS_DIR="$(DYLINT_TOOLS_DIR)"; \
	mkdir -p "$$DYLINT_TOOLS_DIR/bin"; \
	export PATH="$$DYLINT_TOOLS_DIR/bin:$$PATH"; \
	scripts/install-dylint-tools.sh "$$DYLINT_TOOLS_DIR" "$(CARGO_DYLINT_VERSION)" "$(DYLINT_LINK_VERSION)" "$(CARGO)" "$(DYLINT_TOOLS_TOOLCHAIN)"; \
	TARGET_DIR="$$TMP_DIR/target"; \
	git clone "$(WHITAKER_REPO)" "$$TMP_DIR/whitaker-src"; \
	cd "$$TMP_DIR/whitaker-src" || exit 1; \
	{ \
		CLONE_HEAD=$$(git rev-parse HEAD); \
		TARGET_REV=$${GIT_TAG:-$${WHITAKER_REV:-$$CLONE_HEAD}}; \
		git checkout "$$TARGET_REV"; \
		for lint in $(LINT_CRATES); do \
			CARGO_TARGET_DIR="$$TARGET_DIR" RUSTFLAGS="$(RUST_FLAGS)" WHITAKER_SUITE_REVISION="$$(git rev-parse --short HEAD)" $(CARGO) +$$TOOLCHAIN build $(CARGO_LOCKED) --release --features dylint-driver -p $$lint; \
			mkdir -p "$$TARGET_DIR/dylint/libraries/$$TOOLCHAIN/release"; \
			cp "$$TARGET_DIR/release/lib$$lint.so" "$$TARGET_DIR/dylint/libraries/$$TOOLCHAIN/release/lib$$lint@$$TOOLCHAIN.so"; \
		done; \
		DYLINT_LIBRARY_PATH="$$TARGET_DIR/dylint/libraries/$$TOOLCHAIN/release" CARGO_TARGET_DIR="$$TARGET_DIR" $(CARGO) +$$TOOLCHAIN dylint list --no-metadata --no-build; \
	}; \
	cd "$$ORIG_DIR"; \
	for crate in $(PUBLISH_PACKAGES); do \
		if [ "$$crate" = whitaker-installer ]; then \
			CARGO="$(CARGO)" INSTALLER_MSRV_SCRATCH="$$TMP_DIR/installer-msrv" python3 scripts/check_installer_msrv.py; \
		else \
			$(CARGO) package $(CARGO_LOCKED) -p $$crate --allow-dirty; \
		fi; \
	done

# The release publishes all three crates in lockstep, so a packaging failure in
# any of them must surface on a pull request rather than at a tag. A verified
# multi-package `cargo package` resolves the siblings through a local staging
# registry and verifies every named crate, which is the same check `cargo
# publish` runs at release time (D-11).
package-root-cli: ## Verify the three publishable crates package together
	$(CARGO) package $(CARGO_LOCKED) -p whitaker-common -p whitaker-installer -p whitaker

package-lints: ## Build lint crates and package as .tar.zst archives
	set -eu; \
	TOOLCHAIN=$$(awk -F '"' '/^channel/ {print $$2}' rust-toolchain.toml); \
	HOST_TRIPLE=$$(rustc -vV | awk -F ': ' '/host:/ {print $$2}'); \
	SHA=$$(git rev-parse --short HEAD); \
	DIST_DIR="$(CURDIR)/dist"; \
	mkdir -p "$$DIST_DIR"; \
	for lint in $(LINT_CRATES); do \
		RUSTFLAGS="$(RUST_FLAGS)" WHITAKER_SUITE_REVISION="$$SHA" $(CARGO) +$$TOOLCHAIN build --release --features dylint-driver -p $$lint; \
	done; \
	$(CARGO) run -p whitaker-installer --features release-tools --bin whitaker-package-lints -- \
		--git-sha "$$SHA" \
		--toolchain "$$TOOLCHAIN" \
		--target "$$HOST_TRIPLE" \
		--output-dir "$$DIST_DIR" \
		--release-dir target/release

clippy-snapshot: ## Install the pinned Clippy snapshot that Dylint driver builds read
	@# Reuses a generation that verifies; otherwise installs CLIPPY_SNAPSHOT_BUNDLE
	@# or the published asset. There is no fallback to public Clippy.
	@set -eu; \
	[ -n "$(CLIPPY_SNAPSHOT_COMMIT)" ] || { \
		echo "could not read the snapshot commit from $(CLIPPY_SNAPSHOT_MANIFEST)" >&2; \
		exit 1; \
	}; \
	generation=$$($(CLIPPY_SNAPSHOT_TOOL) install --root "$(call native_path,$(CLIPPY_SNAPSHOT_ROOT))" \
		$(if $(CLIPPY_SNAPSHOT_BUNDLE),--bundle "$(call native_path,$(CLIPPY_SNAPSHOT_BUNDLE))")); \
	echo "Clippy snapshot: $$generation"; \
	[ -f "$(DYLINT_CLIPPY_REPO)/whitaker-clippy-snapshot.json" ] || { \
		echo "DYLINT_CLIPPY_REPO=$(DYLINT_CLIPPY_REPO) is not the installed snapshot" >&2; \
		exit 1; \
	}; \
	mkdir -p "$(DYLINT_DRIVER_PATH)"

clippy-snapshot-bundle: ## Build the Clippy snapshot bundle from upstream into CLIPPY_SNAPSHOT_DIST
	@# The only local target that reads public Clippy. Pass
	@# CLIPPY_SNAPSHOT_SOURCE to bundle from a local mirror instead.
	$(CLIPPY_SNAPSHOT_TOOL) build --output-dir "$(CLIPPY_SNAPSHOT_DIST)" \
		$(if $(CLIPPY_SNAPSHOT_SOURCE),--source "$(CLIPPY_SNAPSHOT_SOURCE)")

dylint-env: ## Print the Dylint bootstrap variables as NAME=value lines
	@# `$(info)` writes straight to stdout, so a path holding a quote, a space,
	@# or a semicolon reaches the reader as data. Pasting the value into a shell
	@# command instead would let the shell re-parse it.
	$(info DYLINT_CLIPPY_REPO=$(DYLINT_CLIPPY_REPO))
	$(info DYLINT_DRIVER_PATH=$(DYLINT_DRIVER_PATH))
	@:

dylint-tools: ## Install the pinned cargo-dylint and dylint-link into DYLINT_TOOLS_DIR
	@# Reuses a cached install whose version marker matches, so it is cheap to
	@# call before any step that must not reach github.com.
	@# The script probes `cargo-dylint` through PATH, so the tools root must lead
	@# it; otherwise a cached install is invisible and is downloaded again.
	@mkdir -p "$(DYLINT_TOOLS_DIR)/bin"
	@PATH="$(DYLINT_TOOLS_DIR)/bin:$$PATH" scripts/install-dylint-tools.sh "$(DYLINT_TOOLS_DIR)" "$(CARGO_DYLINT_VERSION)" "$(DYLINT_LINK_VERSION)" "$(CARGO)" "$(DYLINT_TOOLS_TOOLCHAIN)"

dylint-smoke: clippy-snapshot dylint-tools ## Build the Dylint driver cold, then reuse it warm, against real lints
	@# Serial and ignored-tests-only: the integration tests run `cargo dylint`
	@# on fixtures with the real `no_std_fs_operations` library and assert its
	@# named diagnostics. Running this before `make test` gives the parallel UI
	@# tests a warm driver. The cold run empties the driver slot, so any
	@# DYLINT_DRIVER_PATH but the exact keyed slot is refused: an exported
	@# shared driver root must survive.
	@# The driver build is preparation and runs online; the exclusion tests
	@# force Dylint offline, so the smoke runs then prove the prepared driver is
	@# reused without a rebuild. `fetch` cannot stand in for the warm-up: it
	@# runs before this target empties the slot.
	@set -eu; \
	export PATH="$(DYLINT_TOOLS_DIR)/bin:$$PATH"; \
	keyed="$(call native_path,$(DYLINT_DRIVER_ROOT))/dylint-$(CARGO_DYLINT_VERSION)/clippy-$(CLIPPY_SNAPSHOT_COMMIT)"; \
	[ "$(DYLINT_DRIVER_PATH)" = "$$keyed" ] || { \
		echo "refusing to empty DYLINT_DRIVER_PATH=$(DYLINT_DRIVER_PATH); dylint-smoke owns only $$keyed" >&2; \
		exit 1; \
	}; \
	rm -rf -- "$$keyed"; \
	mkdir -p "$(DYLINT_DRIVER_PATH)"; \
	smoke() { \
		RUSTFLAGS="$(RUST_FLAGS)" $(CARGO) test $(CARGO_LOCKED) -p no_std_fs_operations \
			--test integration_exclusion -- --ignored --test-threads=1; \
	}; \
	digest() { \
		driver=$$(find "$(DYLINT_DRIVER_PATH)" -type f -name dylint-driver | head -n 1); \
		[ -n "$$driver" ] || { echo "no Dylint driver was built under $(DYLINT_DRIVER_PATH)" >&2; exit 1; }; \
		{ sha256sum "$$driver" 2>/dev/null || shasum -a 256 "$$driver"; }; \
	}; \
	echo "Cold run: building the driver online into empty $(DYLINT_DRIVER_PATH)"; \
	$(WARM_DRIVER); \
	cold=$$(digest); \
	echo "Warm run: reusing $$cold offline"; \
	smoke; \
	[ "$$(digest)" = "$$cold" ] || { echo "the offline run rebuilt the Dylint driver" >&2; exit 1; }; \
	echo "Second offline run: reusing $$cold"; \
	smoke; \
	[ "$$(digest)" = "$$cold" ] || { echo "the second offline run rebuilt the Dylint driver" >&2; exit 1; }; \
	echo "Dylint driver built once and reused: $$cold"

help: ## Show available targets
	@grep -E '^[a-zA-Z_-]+:.*?##' $(MAKEFILE_LIST) | \
	awk 'BEGIN {FS=":"; printf "Available targets:\n"} {printf "  %-20s %s\n", $$1, $$2}'
