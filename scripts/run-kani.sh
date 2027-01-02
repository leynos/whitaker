#!/usr/bin/env bash
# run-kani.sh — Run the pinned Kani bounded model checker against Whitaker's
# sidecar proof harnesses.
#
# Usage:
#   scripts/run-kani.sh
#   scripts/run-kani.sh clone-detector [HARNESS_FILTER] [EXTRA_KANI_FLAGS...]
#   scripts/run-kani.sh clone-detector-harness HARNESS
#   scripts/run-kani.sh string-literals [EXTRA_KANI_FLAGS...]
#   scripts/run-kani.sh lexical-path [HARNESS_FILTER] [EXTRA_KANI_FLAGS...]
#   scripts/run-kani.sh decomposition [HARNESS_FILTER]
#   scripts/run-kani.sh [HARNESS_FILTER]
#
# Arguments:
#   clone-detector  Run the explicit clone-detector harness list, optionally
#                   restricted to one harness name.
#   clone-detector-harness
#                   Run exactly one clone-detector harness.
#   string-literals Run bounded continuation-scanner harnesses.
#   lexical-path    Run bounded lexical-path normalization harnesses.
#   decomposition   Run the decomposition/common harnesses. Without a filter
#                   this runs only the harnesses that reach a verdict; see
#                   run_decomposition_harnesses for why the rest are excluded.
#   HARNESS_FILTER  When no group is given, treat the first positional
#                   argument as a decomposition/common harness filter.
#
# Configures
# PATH, RUSTUP_TOOLCHAIN, and the appropriate dynamic-library search path
# (DYLD_LIBRARY_PATH on macOS, LD_LIBRARY_PATH on Linux) before invoking
# cargo-kani.
set -eu

SCRIPT_DIR=$(CDPATH='' cd -- "$(dirname -- "$0")" && pwd)
REPO_ROOT=$(CDPATH='' cd -- "${SCRIPT_DIR}/.." && pwd)
# `make install-kani` (and the install-prover-tools action in CI) put the
# front-end in CARGO_HOME/bin and unpack the release under KANI_HOME. This script
# installs nothing: it fails when either is missing.
KANI_VERSION=$(tr -d '[:space:]' <"${REPO_ROOT}/tools/kani/VERSION")
KANI_INSTALL_DIR="${KANI_HOME:-${HOME}/.kani}/kani-${KANI_VERSION}"
CARGO_KANI_BIN="${CARGO_HOME:-${HOME}/.cargo}/bin/cargo-kani"
if [ ! -x "${CARGO_KANI_BIN}" ] || [ ! -d "${KANI_INSTALL_DIR}/toolchain" ]; then
    printf 'Kani %s is not installed (%s, %s); run make install-kani\n' \
        "${KANI_VERSION}" "${CARGO_KANI_BIN}" "${KANI_INSTALL_DIR}" >&2
    exit 1
fi
# The front-end is shared with other projects, so check it is the pinned
# release rather than trusting whichever one was installed last.
if ! "${CARGO_KANI_BIN}" --version 2>/dev/null | grep -Fq "${KANI_VERSION}"; then
    printf '%s is not Kani %s; run make install-kani\n' \
        "${CARGO_KANI_BIN}" "${KANI_VERSION}" >&2
    exit 1
fi
CLONE_DETECTOR_MANIFEST="${REPO_ROOT}/crates/whitaker_clones_core/Cargo.toml"
KANI_LIMITED_RUNNER="${SCRIPT_DIR}/run-kani-limited.sh"
STRING_LITERAL_MANIFEST="${REPO_ROOT}/crates/whitaker_string_literals/Cargo.toml"

# kani-compiler is dynamically linked against the toolchain's libLLVM.
# On macOS use DYLD_LIBRARY_PATH, on Linux use LD_LIBRARY_PATH.
if [ "$(uname -s)" = "Darwin" ]; then
    export DYLD_LIBRARY_PATH="${KANI_INSTALL_DIR}/toolchain/lib${DYLD_LIBRARY_PATH:+:${DYLD_LIBRARY_PATH}}"
else
    export LD_LIBRARY_PATH="${KANI_INSTALL_DIR}/toolchain/lib${LD_LIBRARY_PATH:+:${LD_LIBRARY_PATH}}"
fi
# CBMC tools (goto-cc, cbmc, goto-instrument) and the matching nightly
# toolchain (cargo, rustc) must be reachable.
export PATH="${KANI_INSTALL_DIR}/bin:${KANI_INSTALL_DIR}/toolchain/bin:${PATH}"
# Tell rustup to use the Kani-pinned toolchain.
TOOLCHAIN=$(cat "${KANI_INSTALL_DIR}/rust-toolchain-version")
export RUSTUP_TOOLCHAIN="${TOOLCHAIN}"
# goto-cc invokes the C preprocessor (gcc) via execvp.
export CC="${CC:-gcc}"

run_clone_detector_harnesses() {
    local harness_filter=""
    local found_filter=false

    if [ "$#" -gt 0 ] && [[ "$1" != -* ]]; then
        harness_filter=$1
        shift
    fi

    for harness in \
        verify_lsh_config_new_smoke \
        verify_lsh_config_new_symbolic \
        verify_lsh_config_new_overflow_product \
        verify_min_hasher_sketch_rejects_empty_input \
        verify_min_hasher_lane_minimum_for_boundary_hashes \
        verify_min_hasher_unique_hashes_sorts_and_deduplicates \
        verify_lsh_index_rejects_self_pairs \
        verify_lsh_index_canonicalizes_pair_order \
        verify_lsh_index_deduplicates_repeated_band_collisions \
        verify_lsh_index_is_insertion_order_independent \
        verify_smallest_covering_node_selects_minimal_range \
        verify_missing_cover_returns_none \
        verify_kind_id_round_trips_full_u16_domain \
        verify_kind_counts_stop_at_max_depth \
        verify_kind_id_equality_and_order_cover_small_alphabet
    do
        if [ -n "${harness_filter}" ] && [ "${harness}" != "${harness_filter}" ]; then
            continue
        fi
        found_filter=true
        # Keep the parser feature off for every clone-detector harness, including
        # verify_lsh_index_rejects_self_pairs: Kani's pinned Rust cannot satisfy
        # ra_ap_syntax's MSRV.
        "${KANI_LIMITED_RUNNER}" "${harness}" "${CARGO_KANI_BIN}" kani \
            --manifest-path "${CLONE_DETECTOR_MANIFEST}" \
            --no-default-features \
            --default-unwind 4 \
            --harness "${harness}" \
            "$@"
    done

    if [ -n "${harness_filter}" ] && [ "${found_filter}" != true ]; then
        report_omitted_threshold_harnesses "${harness_filter}"
        return $?
    fi
}

# Names the threshold-order property the clone-detector group does not attempt.
#
# No harness by this name exists in the tree, and none is planned: this branch
# exists so that asking for one by name produces an explanation instead of
# "unknown harness". It is not a proof and must not be read as coverage.
#
# The Type-3 threshold comparison multiplies two widened `u128` values. Kani
# 0.67's CBMC cannot discharge a symbolic 128-bit product at any domain size: a
# minimal probe of two 8-bit symbolic operands multiplied as `u128` also missed
# a 600 s budget while using under 400 MiB, so the cost is the bit-blast of the
# multiplier, not the value space. The property is not proved by Kani and must
# not read as though it were; it is covered by the `BigUint`-oracle property
# tests in `run1::classify` and by the Verus proofs of the threshold arithmetic.
report_omitted_threshold_harnesses() {
    local requested=$1
    case "${requested}" in
        verify_threshold_order*)
            printf 'INCONCLUSIVE: %s is not attempted by this run.\n' "${requested}"
            printf '  Symbolic u128 multiplication exceeds any CBMC budget at this\n'
            printf '  Kani version; see docs/developers-guide.md (Run 1 structure)\n'
            printf '  and crates/whitaker_clones_core/src/run1/kani.rs. This\n'
            printf '  property is unproved by Kani, not proved.\n'
            printf 'The clone-detector group has no such harness.\n'
            return 0
            ;;
    esac
    printf 'unknown clone-detector Kani harness: %s\n' "${requested}" >&2
    return 2
}

run_string_literal_harnesses() {
    for harness in verify_scanner_matches_bounded_parity_reference; do
        "${KANI_LIMITED_RUNNER}" "${harness}" "${CARGO_KANI_BIN}" kani \
            --manifest-path "${STRING_LITERAL_MANIFEST}" \
            --default-unwind 9 \
            --harness "${harness}" \
            "$@"
    done
}

run_lexical_path_harnesses() {
    local harness_filter=""
    if [ "$#" -gt 0 ] && [[ "$1" != -* ]]; then
        harness_filter=$1
        shift
    fi

    for harness_unwind in \
        verify_normalize_steps_returns_normal_form:9 \
        verify_normalize_steps_rooted:9 \
        verify_normalize_steps_idempotent:5
    do
        harness=${harness_unwind%%:*}
        unwind=${harness_unwind##*:}
        if [ -n "${harness_filter}" ] && [ "${harness}" != "${harness_filter}" ]; then
            continue
        fi
        "${KANI_LIMITED_RUNNER}" "${harness}" "${CARGO_KANI_BIN}" kani \
            --manifest-path "${REPO_ROOT}/common/Cargo.toml" \
            --default-unwind "${unwind}" \
            --harness "${harness}" \
            "$@"
    done

    if [ -n "${harness_filter}" ]; then
        case "${harness_filter}" in
            verify_normalize_steps_returns_normal_form|verify_normalize_steps_rooted|verify_normalize_steps_idempotent)
                ;;
            *)
                printf 'unknown lexical-path Kani harness: %s\n' "${harness_filter}" >&2
                return 2
                ;;
        esac
    fi
}

run_decomposition_harnesses() {
    cd "${REPO_ROOT}/common"
    if [ $# -gt 0 ]; then
        "${KANI_LIMITED_RUNNER}" "$1" "${CARGO_KANI_BIN}" kani --harness "$1"
        return
    fi
    # Only the zero-iteration harness produces a verdict. The other three enter
    # label propagation's `Vec`/iterator machinery, where CBMC spends the whole
    # budget without discharging the assertion: each was measured at a 300 s
    # timeout using 3.7-4.0 GiB of the 8 GiB cap, and the longest reached
    # 5.7 GiB before its 600 s cap. Raising the limit cannot help, because the
    # growth is unbounded, not merely slow.
    #
    # They remain runnable by name so the blocker stays reproducible, but they
    # are excluded from the group default rather than reported as a pass. A
    # timed-out proof is inconclusive; treating it as green would make this
    # lane claim coverage it does not have. See `docs/brain-trust-lints-design
    # .md` and roadmap item 6.4.6 for the open modelling work.
    local is_provable_harness=verify_propagate_labels_zero_iterations_keeps_initial_labels
    "${KANI_LIMITED_RUNNER}" "${is_provable_harness}" "${CARGO_KANI_BIN}" kani \
        --harness "${is_provable_harness}"

    report_inconclusive_harnesses
}

# Names the propagation harnesses the default run does not attempt.
#
# The default run exits 0 after the one harness that reaches a verdict, so a
# green `make kani` would otherwise read as "every propagation property is
# proved". It is not: three harnesses are excluded, and `make kani` succeeds
# without them by design. Printing them keeps that gap in the output the
# operator actually sees, next to the verdict it qualifies.
report_inconclusive_harnesses() {
    local omitted_harness
    for omitted_harness in \
        verify_propagate_labels_returns_vector_per_input \
        verify_propagate_labels_preserves_label_indices \
        verify_propagate_labels_bounded_return_for_any_max_iterations
    do
        printf 'INCONCLUSIVE: %s was not attempted by this run.\n' "${omitted_harness}"
        printf '  State explosion in label propagation'"'"'s Vec/iterator model; see\n'
        printf '  docs/brain-trust-lints-design.md (6.4.6). This property is\n'
        printf '  unproved, not proved.\n'
    done
    printf 'The default decomposition run proved 1 of 4 harnesses.\n'
    printf 'Run any omitted name as an argument to attempt it directly.\n'
}

run_expected_counterexample() {
    harness=$1
    expected_witness=$2
    expected_failure=$3
    shift 3
    output_file=$(mktemp)
    if "${CARGO_KANI_BIN}" kani \
        --manifest-path "${REPO_ROOT}/Cargo.toml" \
        --package whitaker \
        --lib \
        --harness "${harness}" \
        "$@" >"${output_file}" 2>&1; then
        cat "${output_file}"
        rm -f "${output_file}"
        printf 'Kani reachability harness unexpectedly verified: %s\n' "${harness}" >&2
        return 1
    fi
    cat "${output_file}"
    if ! grep -Fq 'VERIFICATION:- FAILED' "${output_file}" \
        || ! grep -Fq "Failed Checks: \"${expected_failure}\"" "${output_file}" \
        || ! awk -v expected="${expected_witness}" '
            /^Check [0-9]+:/ {
                if (is_witness && status == "SUCCESS" && index(description, expected) > 0) {
                    found = 1
                }
                is_witness = ($0 ~ /assertion\.1$/)
                status = ""
                description = ""
            }
            /- Status:/ && is_witness { status = $3 }
            /- Description:/ && is_witness { description = $0 }
            END {
                if (is_witness && status == "SUCCESS" && index(description, expected) > 0) {
                    found = 1
                }
                exit !found
            }
        ' "${output_file}"; then
        rm -f "${output_file}"
        printf 'Kani did not report the expected witness and named failure: %s\n' \
            "${harness}" >&2
        return 1
    fi
    rm -f "${output_file}"
}

run_whitaker_cli_harness() {
    harness=$1
    printf 'Running Whitaker CLI Kani harness: %s\n' "${harness}"
    "${CARGO_KANI_BIN}" kani \
        --manifest-path "${REPO_ROOT}/Cargo.toml" \
        --package whitaker \
        --lib \
        --harness "${harness}"
}

run_whitaker_cli_harnesses() {
    run_whitaker_cli_harness verify_classify_is_total_and_disjoint
    run_whitaker_cli_harness verify_check_does_not_change_legacy_routing
    run_whitaker_cli_harness verify_check_flow_refusal_is_honoured
    run_whitaker_cli_harness verify_check_flow_does_no_work_when_ready
    run_whitaker_cli_harness verify_check_flow_repairs_at_most_once
    run_whitaker_cli_harness verify_check_flow_runs_only_fresh_ready_preflight
    run_whitaker_cli_harness verify_check_flow_host_faults_never_repair
    run_whitaker_cli_harness verify_check_flow_failed_repair_stops_the_flow
    run_whitaker_cli_harness verify_check_flow_refuses_a_user_path_run_fault
    run_whitaker_cli_harness verify_check_exit_composition
    run_expected_counterexample \
        verify_check_is_reachable \
        'a check token must select the check subcommand' \
        'the check subcommand should have a counterexample'
    run_expected_counterexample \
        verify_subcommand_is_reachable \
        'an install token must select the install subcommand' \
        'subcommand class should have a counterexample'
    run_expected_counterexample \
        verify_forward_is_reachable \
        'a dylint flag must forward' \
        'forward class should have a counterexample'
    run_expected_counterexample \
        verify_display_is_reachable \
        'a help request must display' \
        'display class should have a counterexample'
    # The flow's reachability witnesses pin the outcomes the routing tests
    # cannot: each names the exact state the flow must be able to reach, so an
    # unreachable branch fails here rather than surviving as dead policy.
    run_expected_counterexample \
        verify_linted_after_repair_is_reachable \
        'a repaired installation must lint' \
        'linting after a repair should have a counterexample'
    run_expected_counterexample \
        verify_linted_after_a_run_failure_is_reachable \
        'a provisioning failure during the run must still lint after a repair' \
        'linting after a run-time provisioning failure should have a counterexample'
    run_expected_counterexample \
        verify_not_converged_is_reachable \
        'a repair that leaves the installation unready must not converge' \
        'a non-converging repair should have a counterexample'
    run_expected_counterexample \
        verify_refused_is_reachable \
        'a forbidden repair must be refused' \
        'a refusal should have a counterexample'
    run_expected_counterexample \
        verify_repair_failed_is_reachable \
        'a repair that ran and failed must be reported' \
        'a failed repair should have a counterexample'
    run_expected_counterexample \
        verify_run_failed_is_reachable \
        'a run that cannot start must be reported' \
        'a run failure should have a counterexample'
    run_expected_counterexample \
        verify_output_failed_is_reachable \
        'a repair whose notice could not be written must be reported' \
        'an output failure during repair should have a counterexample'
    run_expected_counterexample \
        verify_host_failed_is_reachable \
        'a host fault must fail the flow' \
        'a host failure should have a counterexample'
    run_expected_counterexample \
        verify_linted_exit_is_reachable \
        'a linted outcome must exit 0' \
        'the linted class should have a counterexample'
    run_expected_counterexample \
        verify_configuration_failed_exit_is_reachable \
        'a configuration failure must exit 3' \
        'the configuration class should have a counterexample'
    run_expected_counterexample \
        verify_refused_exit_is_reachable \
        'a refused outcome must exit 4' \
        'the refused class should have a counterexample'
    run_expected_counterexample \
        verify_repair_failed_exit_is_reachable \
        'a failed repair must exit 4' \
        'the failed repair class should have a counterexample'
    run_expected_counterexample \
        verify_not_converged_exit_is_reachable \
        'a non-converging repair must exit 4' \
        'the not-converged class should have a counterexample'
    run_expected_counterexample \
        verify_run_failed_exit_is_reachable \
        'a run that could not start must exit 5' \
        'the run failure class should have a counterexample'
    run_expected_counterexample \
        verify_host_failed_exit_is_reachable \
        'a host failure must exit 5' \
        'the host class should have a counterexample'
    run_expected_counterexample \
        verify_output_failed_exit_is_reachable \
        'an output failure must exit 5' \
        'the output class should have a counterexample'
}

if [ $# -eq 0 ]; then
    run_decomposition_harnesses
    run_clone_detector_harnesses
    run_whitaker_cli_harnesses
    run_string_literal_harnesses
    run_lexical_path_harnesses
    exit 0
fi

case "$1" in
    common|decomposition)
        shift
        run_decomposition_harnesses "$@"
        ;;
    clone-detector)
        shift
        run_clone_detector_harnesses "$@"
        ;;
    clone-detector-harness)
        shift
        if [ "$#" -ne 1 ]; then
            printf 'usage: scripts/run-kani.sh clone-detector-harness HARNESS\n' >&2
            exit 2
        fi
        run_clone_detector_harnesses "$1"
        ;;
    whitaker-cli)
        shift
        run_whitaker_cli_harnesses "$@"
        ;;
    string-literals)
        shift
        run_string_literal_harnesses "$@"
        ;;
    lexical-path)
        shift
        run_lexical_path_harnesses "$@"
        ;;
    *)
        run_decomposition_harnesses "$@"
        ;;
esac
