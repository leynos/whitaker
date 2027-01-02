#!/usr/bin/env bash
set -eu

SCRIPT_DIR=$(CDPATH='' cd -- "$(dirname -- "$0")" && pwd)
REPO_ROOT=$(CDPATH='' cd -- "${SCRIPT_DIR}/.." && pwd)
# The tool installs Verus (`make install-verus`, or the install-prover-tools
# action in CI) and runs it; this script only chooses the proof files. The
# default command is the Makefile's, for a run outside make.
PROVER_TOOLS=${PROVER_TOOLS:-"uv tool run --python 3.14 --from git+https://github.com/leynos/rust-prover-tools@$(awk '/^ref:/ { print $2; exit }' "${REPO_ROOT}/tools/rust-prover-tools/REF") prover-tools"}

proof_files_for_group() {
    case "$1" in
        decomposition)
            printf '%s\n' \
                "${REPO_ROOT}/verus/decomposition_cosine_threshold.rs" \
                "${REPO_ROOT}/verus/decomposition_vector_algebra.rs" \
                "${REPO_ROOT}/verus/decomposition_vector_algebra_refinement.rs"
            ;;
        clone-detector)
            printf '%s\n' \
                "${REPO_ROOT}/verus/clone_detector_lsh_config.rs" \
                "${REPO_ROOT}/verus/clone_detector_candidate_pair.rs" \
                "${REPO_ROOT}/verus/clone_detector_ast_features.rs" \
                "${REPO_ROOT}/verus/clone_detector_type3_cosine.rs"
            ;;
        cli)
            printf '%s\n' \
                "${REPO_ROOT}/verus/whitaker_cli_dispatch.rs" \
                "${REPO_ROOT}/verus/whitaker_check_argv.rs"
            ;;
        string-literals)
            printf '%s\n' "${REPO_ROOT}/verus/string_continuation_rewrite.rs"
            ;;
        paragraph)
            printf '%s\n' "${REPO_ROOT}/verus/paragraph_io_summary.rs"
            ;;
        brain-type)
            printf '%s\n' "${REPO_ROOT}/verus/brain_type_gate/mod.rs"
            ;;
        brain-trait)
            printf '%s\n' "${REPO_ROOT}/verus/brain_trait_gate/mod.rs"
            ;;
        async-trait)
            printf '%s\n' \
                "${REPO_ROOT}/verus/async_trait_family_closure.rs" \
                "${REPO_ROOT}/verus/async_trait_family_closure_witness.rs" \
                "${REPO_ROOT}/verus/async_trait_family_restrict.rs"
            ;;
        all)
            printf '%s\n' \
                "${REPO_ROOT}/verus/decomposition_cosine_threshold.rs" \
                "${REPO_ROOT}/verus/decomposition_vector_algebra.rs" \
                "${REPO_ROOT}/verus/decomposition_vector_algebra_refinement.rs" \
                "${REPO_ROOT}/verus/clone_detector_lsh_config.rs" \
                "${REPO_ROOT}/verus/clone_detector_candidate_pair.rs" \
                "${REPO_ROOT}/verus/clone_detector_ast_features.rs" \
                "${REPO_ROOT}/verus/clone_detector_type3_cosine.rs" \
                "${REPO_ROOT}/verus/whitaker_cli_dispatch.rs" \
                "${REPO_ROOT}/verus/whitaker_check_argv.rs" \
                "${REPO_ROOT}/verus/node_origin.rs" \
                "${REPO_ROOT}/verus/string_continuation_rewrite.rs" \
                "${REPO_ROOT}/verus/paragraph_io_summary.rs" \
                "${REPO_ROOT}/verus/async_trait_family_closure.rs" \
                "${REPO_ROOT}/verus/async_trait_family_closure_witness.rs" \
                "${REPO_ROOT}/verus/async_trait_family_restrict.rs" \
                "${REPO_ROOT}/verus/brain_type_gate/mod.rs" \
                "${REPO_ROOT}/verus/brain_trait_gate/mod.rs"
            ;;
        *)
            printf 'unknown Verus proof group: %s\n' "$1" >&2
            exit 1
            ;;
    esac
}

set_proof_files_for_group() {
    local group proof_file proof_files_output
    group=$1
    proof_files_output=$(proof_files_for_group "${group}")
    PROOF_FILES=()
    while IFS= read -r proof_file; do
        [ -n "${proof_file}" ] || continue
        PROOF_FILES+=("${proof_file}")
    done <<EOF
${proof_files_output}
EOF
}

set_proof_files_for_group all

if [ $# -gt 0 ] && [ "${1:0:1}" != "-" ]; then
    case "$1" in
        all|decomposition|clone-detector|cli|string-literals|paragraph|async-trait|brain-type|brain-trait)
            set_proof_files_for_group "$1"
            shift
            ;;
        *)
            PROOF_FILES=("$1")
            shift
            ;;
    esac
fi

# Every remaining argument is a Verus flag, forwarded to each proof. Nothing is
# installed or downloaded here: a missing Verus fails with the install hint.
# `--no-cheating` is the repository's pinned mode for every proof group that
# does not call `assume_specification`; it rejects `assume`, `admit`,
# `verifier::external_body`, and `assume_specification` in the verified crate.
extra_args=()
for flag in "$@"; do
    extra_args+=("--extra-arg=${flag}")
done
proof_args=()
for proof_file in "${PROOF_FILES[@]}"; do
    proof_args+=(--proof-file "${proof_file}")
done

run_prover() {
    # shellcheck disable=SC2086 # PROVER_TOOLS is a command line, split on purpose.
    ${PROVER_TOOLS} verus run --repo-root "${REPO_ROOT}" --no-install-missing \
        "${proof_args[@]}" ${extra_args[@]+"${extra_args[@]}"}
}

report_failure() {
    printf 'Verus proofs failed (install with make install-verus)\n' >&2
    exit 1
}

# A group may pin the exact summary it expects, because a deleted obligation
# otherwise still exits zero with one fewer verified item. The pin applies to
# one isolated invocation: a combined run emits one unattributed summary per
# proof file, so a count cannot be attributed to a particular proof.
if [ -n "${VERUS_EXPECTED_VERIFIED:-}" ]; then
    output_file=$(mktemp)
    trap 'rm -f "${output_file}"' EXIT
    if run_prover >"${output_file}" 2>&1; then
        cat "${output_file}"
        expected="verification results:: ${VERUS_EXPECTED_VERIFIED} verified, 0 errors"
        if ! grep -qF "${expected}" "${output_file}"; then
            printf 'Verus verified count changed: expected "%s"\n' "${expected}" >&2
            printf 'Update the pin in the same change as the proof obligation.\n' >&2
            exit 1
        fi
    else
        cat "${output_file}"
        report_failure
    fi
elif ! run_prover; then
    report_failure
fi
