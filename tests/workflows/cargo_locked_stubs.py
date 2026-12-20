"""Shell stubs that stand in for Cargo and the tools the Makefile invokes.

The lock-mode contract tests run real `make` recipes against these stubs, so a
recipe's Cargo arguments and environment can be recorded without resolving a
dependency graph or touching the network.
"""

from __future__ import annotations

from pathlib import Path


def _write_stub(directory: Path, name: str, body: str) -> Path:
    """Write an executable shell stub and return its path."""
    path = directory / name
    path.write_text(f"#!/bin/sh\n{body}\n", encoding="utf-8")
    path.chmod(0o755)
    return path


_CARGO_STUB_PREAMBLE = """echo "$@" >> "$CARGO_LOCKED_LOG"
printf '%s\t%s\t%s\t%s\t%s\t%s\n' \
    "${CARGO_NET_OFFLINE-<unset>}" "${CARGO-<unset>}" \
    "${CARGO_REAL-<unset>}" "${DYLINT_DRIVER_PATH-<unset>}" \
    "$*" "${RUSTUP_TOOLCHAIN-<unset>}" >> "$CARGO_LOCKED_ENV_LOG"
"""

_CARGO_STUB_METADATA = """metadata)
    # The two preparation queries must be distinguishable, so a test can tell
    # which output reached which destination.
    case " $* " in
    *" --no-deps "*) echo '{"packages":[]}' ;;
    *) echo '{"packages":[{"name":"whitaker-installer",'\
'"version":"0.2.5"}],"resolve":{"nodes":[]}}' ;;
    esac
    ;;
"""

_CARGO_STUB_BUILD = """build)
    build_target=""
    build_package=""
    previous=""
    for argument in "$@"; do
        if [ "$previous" = "--target" ]; then build_target="$argument"; fi
        if [ "$previous" = "-p" ] || [ "$previous" = "--package" ]; then
            build_package="$argument"
        fi
        previous="$argument"
    done
    mkdir -p "target/$build_target/release"
    : > "target/$build_target/release/whitaker-installer"
    cat > "target/$build_target/release/whitaker-package-installer" <<'EOF'
#!/bin/sh
package=''
target=''
crate_version=''
output_dir=''
previous=''
for argument in "$@"; do
    case "$previous" in
        --package) package="$argument" ;;
        --target) target="$argument" ;;
        --crate-version) crate_version="$argument" ;;
        --output-dir) output_dir="$argument" ;;
    esac
    previous="$argument"
done
case "$target" in
    *windows*) extension=zip; suffix=.exe ;;
    *) extension=tgz; suffix= ;;
esac
archive_name="$package-$target-v$crate_version.$extension"
member="$package-$target-v$crate_version/$package$suffix"
mkdir -p "$output_dir"
workdir=$(mktemp -d)
mkdir -p "$workdir/$package-$target-v$crate_version"
printf 'fake %s release binary\n' "$package" > "$workdir/$member"
if [ "$extension" = zip ]; then
    (cd "$workdir" && python3 -m zipfile -c "$output_dir/$archive_name" "$member")
else
    tar -czf "$output_dir/$archive_name" -C "$workdir" "$member"
fi
rm -rf "$workdir"
EOF
    chmod 755 "target/$build_target/release/whitaker-package-installer"
    if [ "$build_package" = whitaker ]; then
        cat > "target/$build_target/release/whitaker" <<'EOF'
#!/bin/sh
echo "whitaker 0.2.5"
EOF
        chmod 755 "target/$build_target/release/whitaker"
    fi
    ;;
"""

_CARGO_STUB_BODY = (
    _CARGO_STUB_PREAMBLE
    + 'case "$1" in\n'
    + _CARGO_STUB_METADATA
    + _CARGO_STUB_BUILD
    + "esac"
)


def _write_cargo_stub(directory: Path) -> Path:
    """Write a Cargo stand-in that records arguments and selected environment."""
    return _write_stub(directory, "cargo", _CARGO_STUB_BODY)


def _write_tool_stubs(stub_dir: Path) -> None:
    """Write stand-ins for the non-Cargo tools `test`/`publish-check` invoke."""
    _write_stub(
        stub_dir,
        "cargo-nextest",
        'echo "$@" >> "$CARGO_LOCKED_LOG"\n'
        "printf '%s\\t%s\\t%s\\t%s\\t%s\\t%s\\n' \"${CARGO_NET_OFFLINE-<unset>}\" "
        '"${CARGO-<unset>}" "${CARGO_REAL-<unset>}" '
        '"${DYLINT_DRIVER_PATH-<unset>}" "$*" "${RUSTUP_TOOLCHAIN-<unset>}" '
        '>> "$CARGO_LOCKED_ENV_LOG"',
    )
    _write_stub(stub_dir, "rustup", "exit 0")
    _write_stub(
        stub_dir,
        "git",
        # `git clone <repo> <dest>` must create <dest>; `git rev-parse` prints a
        # placeholder SHA; other subcommands (checkout, ...) are no-ops.
        'case "$1" in\n'
        '    clone) mkdir -p "$3" ;;\n'
        "    rev-parse) echo 0000000000000000000000000000000000000000 ;;\n"
        "esac",
    )


def _write_publish_check_cargo_stub(directory: Path) -> Path:
    """Cargo stand-in for `publish-check`: records args and fakes per-lint libs.

    A per-lint `cargo build ... -p <lint>` is expected to produce
    `$CARGO_TARGET_DIR/release/lib<lint>.so`, which the recipe then copies, so
    the stub materializes that file when it sees such a build.
    """
    return _write_stub(
        directory,
        "cargo",
        'echo "$@" >> "$CARGO_LOCKED_LOG"\n'
        'lint=""\n'
        'previous=""\n'
        'for argument in "$@"; do\n'
        '    if [ "$previous" = "-p" ]; then lint="$argument"; fi\n'
        '    previous="$argument"\n'
        "done\n"
        'case " $* " in\n'
        '    *" build "*)\n'
        '        if [ -n "$lint" ] && [ -n "${CARGO_TARGET_DIR:-}" ]; then\n'
        '            mkdir -p "$CARGO_TARGET_DIR/release"\n'
        '            : > "$CARGO_TARGET_DIR/release/lib$lint.so"\n'
        "        fi\n"
        "        ;;\n"
        "esac",
    )
