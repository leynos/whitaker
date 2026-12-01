#!/usr/bin/env bash
# Verifies that the dyn-required closure kernel still matches the Verus model.
#
# `verus/async_trait_family_closure.rs` proves the closure property for a
# handwritten model of the kernel in
# `common/src/async_trait_hygiene/closure.rs`. The model cannot be verified
# against the kernel's own text, because the workspace denies
# `indexing_slicing` and the kernel therefore reads through `.get()`. This
# tripwire keeps the two in step: it hashes the kernel text between its
# `verus-mirror` markers and compares the digest with the
# `production-kernel-sha256` line in the model. Any kernel edit fails the check
# until someone revisits the model and records the new digest.
set -eu

SCRIPT_DIR=$(CDPATH='' cd -- "$(dirname -- "$0")" && pwd)
REPO_ROOT=$(CDPATH='' cd -- "${SCRIPT_DIR}/.." && pwd)
KERNEL="${REPO_ROOT}/common/src/async_trait_hygiene/closure.rs"
MODEL="${REPO_ROOT}/verus/async_trait_family_closure.rs"
PLACEHOLDER="pending-EP-M3"

digest_file() {
    if command -v sha256sum >/dev/null 2>&1; then
        sha256sum "$1" | cut -d' ' -f1
    else
        shasum -a 256 "$1" | cut -d' ' -f1
    fi
}

if [ ! -f "${KERNEL}" ]; then
    printf 'verus-mirror: closure kernel not found: %s\n' "${KERNEL}" >&2
    exit 1
fi

if [ ! -f "${MODEL}" ]; then
    printf 'verus-mirror: closure model not found: %s\n' "${MODEL}" >&2
    exit 1
fi

recorded=$(sed -n 's|^// production-kernel-sha256: \(.*\)$|\1|p' "${MODEL}")
if [ -z "${recorded}" ]; then
    printf 'verus-mirror: %s has no // production-kernel-sha256: line\n' "${MODEL}" >&2
    exit 1
fi

if [ "${recorded}" = "${PLACEHOLDER}" ]; then
    printf 'verus-mirror: %s still records the %s placeholder.\n' \
        "${MODEL}" "${PLACEHOLDER}" >&2
    printf 'Record the kernel digest once the kernel exists.\n' >&2
    exit 1
fi

markers=$(sed -n '/^[[:space:]]*\/\/ verus-mirror: begin$/,/^[[:space:]]*\/\/ verus-mirror: end$/p' "${KERNEL}")
if [ -z "${markers}" ]; then
    printf 'verus-mirror: no // verus-mirror: begin/end block in %s\n' "${KERNEL}" >&2
    exit 1
fi

actual=$(printf '%s\n' "${markers}" | digest_file /dev/stdin)
if [ "${actual}" != "${recorded}" ]; then
    printf 'verus-mirror: the closure kernel and its Verus model disagree.\n' >&2
    printf '  kernel:          %s\n' "${KERNEL}" >&2
    printf '  model:           %s\n' "${MODEL}" >&2
    printf '  recorded digest: %s\n' "${recorded}" >&2
    printf '  kernel digest:   %s\n' "${actual}" >&2
    printf 'Revisit the model and update the recorded digest, or revert the kernel.\n' >&2
    exit 1
fi

printf 'verus-mirror: closure kernel digest matches the recorded model digest\n'