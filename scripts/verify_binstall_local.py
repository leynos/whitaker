#!/usr/bin/env -S uv run --script
# /// script
# requires-python = ">=3.13"
# dependencies = []
# ///
r"""Prove `cargo binstall` installs Whitaker from the packaged archives.

Before a release exists there is no GitHub asset to install, so binstall's
resolution cannot be proved against the real tables. This script closes that
gap on a pull request: it takes the archives the real packager produced, serves
them from a local HTTPS server under the release's URL shape, synthesizes each
manifest from the real one with only the origin rewritten, and runs the real
``cargo binstall`` with the compile and quick-install strategies disabled. It
then asserts every request path the server logged, that at least one returned
200, and that the installed binary is byte-identical to the packaged member.

The check runs once per target named with ``--target``, defaulting to all five.
A pull-request job packages only the host target, so it passes ``--target`` for
that triple; the Windows ``.zip`` override and ``.exe`` member are covered by
the naming property test and by the three-OS ``verify-binstall-cli`` job after
release. Passing ``--version`` more than once runs the same check for each
version, so a pre-release version such as ``0.4.0-rc.1`` proves that a ``-``
pre-release survives binstall's rendering. Build metadata (``+build``) is not
part of a version's precedence and binstall strips it, so it is not tested.

The script uses the standard library only, except that ``openssl`` (present on
every CI runner) makes the throwaway certificate. It binds only ``127.0.0.1``
on an ephemeral port and removes its certificate, key, and install root on
exit, including on failure.

Examples
--------
::

    scripts/verify_binstall_local.py --dist dist \\
        --root-manifest Cargo.toml --installer-manifest installer/Cargo.toml

    # Prove the check can fail, by corrupting bin-dir in the synthesized table.
    scripts/verify_binstall_local.py --dist dist \\
        --root-manifest Cargo.toml --installer-manifest installer/Cargo.toml \\
        --negative-control
"""

from __future__ import annotations

import argparse
import http.server
import shutil
import ssl
import subprocess  # noqa: S404 - cargo binstall is the tool under test.
import sys
import tarfile
import tempfile
import threading
import tomllib
import typing as typ
import zipfile
from dataclasses import dataclass, field
from hashlib import sha256
from pathlib import Path

if typ.TYPE_CHECKING:  # pragma: no cover - typing only
    from collections.abc import Sequence

#: The two release executables, in release order.
PACKAGES: typ.Final[tuple[str, ...]] = ("whitaker-installer", "whitaker")

#: The targets the check resolves, matching the release matrix.
TARGETS: typ.Final[tuple[str, ...]] = (
    "x86_64-unknown-linux-gnu",
    "aarch64-unknown-linux-gnu",
    "x86_64-apple-darwin",
    "aarch64-apple-darwin",
    "x86_64-pc-windows-msvc",
)

#: The one target whose member carries ``.exe`` and whose archive is a ``.zip``.
WINDOWS_TARGET: typ.Final[str] = "x86_64-pc-windows-msvc"

#: The release origin the real manifests name, and the local origin shape that
#: replaces it in the synthesized manifests.
REAL_ORIGIN: typ.Final[str] = "https://github.com/leynos/whitaker/releases/download/"
LOCAL_ORIGIN_TEMPLATE: typ.Final[str] = "https://127.0.0.1:{port}/"

#: binstall's exit code when every strategy it may use is disabled and none
#: applies; the negative control requires a non-zero outcome.
DISABLED_STRATEGY_EXIT: typ.Final[int] = 94

#: The stanza every synthesized manifest carries in place of the real one's.
SYNTHETIC_DESCRIPTION: typ.Final[str] = "synthesized for the local binstall check"

#: The hash buffer size; large enough to keep syscalls low without loading an
#: archive into memory.
READ_BUFFER_SIZE: typ.Final[int] = 64 * 1024


class VerificationError(Exception):
    """A local binstall check could not establish what it set out to."""


def archive_extension(target: str) -> str:
    """Return the archive extension a target uses.

    Parameters
    ----------
    target
        A target triple from :data:`TARGETS`.

    Returns
    -------
    str
        ``"zip"`` for the Windows target and ``"tgz"`` for every other target.

    Examples
    --------
    >>> archive_extension("x86_64-pc-windows-msvc")
    'zip'
    """
    return "zip" if target == WINDOWS_TARGET else "tgz"


def archive_name(package: str, target: str, version: str) -> str:
    """Return the archive filename for one package, target, and version.

    Parameters
    ----------
    package
        A package name from :data:`PACKAGES`.
    target
        A target triple from :data:`TARGETS`.
    version
        The release version, without a leading ``v``.

    Returns
    -------
    str
        The archive filename the packager writes.

    Examples
    --------
    >>> archive_name("whitaker", "x86_64-unknown-linux-gnu", "0.4.0")
    'whitaker-x86_64-unknown-linux-gnu-v0.4.0.tgz'
    """
    return f"{package}-{target}-v{version}.{archive_extension(target)}"


def member_name(package: str, target: str, version: str) -> str:
    """Return the single archive member the packager writes.

    Parameters
    ----------
    package
        A package name from :data:`PACKAGES`.
    target
        A target triple from :data:`TARGETS`.
    version
        The release version, without a leading ``v``.

    Returns
    -------
    str
        The member path inside the archive.

    Examples
    --------
    >>> member_name("whitaker", "x86_64-pc-windows-msvc", "0.4.0")
    'whitaker-x86_64-pc-windows-msvc-v0.4.0/whitaker.exe'
    """
    suffix = ".exe" if target == WINDOWS_TARGET else ""
    return f"{package}-{target}-v{version}/{package}{suffix}"


def required_files(version: str, targets: Sequence[str]) -> dict[str, list[str]]:
    """Return the archive and sidecar names the check needs for ``version``.

    Parameters
    ----------
    version
        The release version, without a leading ``v``.
    targets
        The targets the check resolves.

    Returns
    -------
    dict[str, list[str]]
        Each package mapped to its archive and sidecar names.
    """
    required: dict[str, list[str]] = {}
    for package in PACKAGES:
        names: list[str] = []
        for target in targets:
            archive = archive_name(package, target, version)
            names.extend([archive, f"{archive}.sha256"])
        required[package] = names
    return required


def verify_dist(dist: Path, version: str, targets: Sequence[str]) -> None:
    """Assert ``dist`` holds exactly the archives and sidecars the check needs.

    Parameters
    ----------
    dist
        The directory holding the release artefacts.
    version
        The version those artefacts were built for.
    targets
        The targets the check resolves.

    Raises
    ------
    VerificationError
        If any expected file is absent.
    """
    missing = sorted(
        name
        for names in required_files(version, targets).values()
        for name in names
        if not (dist / name).is_file()
    )
    if missing:
        raise VerificationError(f"{dist} is missing {missing} for version {version}")


def read_binstall_table(manifest: Path) -> dict[str, typ.Any]:
    """Return the ``[package.metadata.binstall]`` table of a manifest.

    Parameters
    ----------
    manifest
        A ``Cargo.toml`` carrying binstall metadata.

    Returns
    -------
    dict[str, Any]
        The binstall table, verbatim.

    Raises
    ------
    VerificationError
        If the manifest carries no binstall table.
    """
    document = tomllib.loads(manifest.read_text(encoding="utf-8"))
    table = document.get("package", {}).get("metadata", {}).get("binstall")
    if not isinstance(table, dict):
        raise VerificationError(f"{manifest} has no [package.metadata.binstall] table")
    return table


def rewrite_origin(table: dict[str, typ.Any], port: int) -> dict[str, typ.Any]:
    """Return ``table`` with the GitHub origin replaced by the local server.

    Only the origin changes: the path shape, the placeholders, and the
    per-target overrides stay verbatim, so binstall renders exactly the names
    the real table produces.

    Parameters
    ----------
    table
        A binstall table read from a real manifest.
    port
        The local HTTPS server's port.

    Returns
    -------
    dict[str, Any]
        A copy whose ``pkg-url`` values point at ``127.0.0.1``.

    Raises
    ------
    VerificationError
        If a ``pkg-url`` does not start with the real origin.
    """
    local = LOCAL_ORIGIN_TEMPLATE.format(port=port)

    def rewrite(value: str) -> str:
        """Replace the GitHub origin in one URL with the local origin."""
        if not value.startswith(REAL_ORIGIN):
            raise VerificationError(f"{value!r} does not start with {REAL_ORIGIN!r}")
        return local + value[len(REAL_ORIGIN) :]

    rewritten = dict(table)
    if "pkg-url" in rewritten:
        rewritten["pkg-url"] = rewrite(rewritten["pkg-url"])
    overrides = {
        key: {**override, "pkg-url": rewrite(override["pkg-url"])}
        if "pkg-url" in override
        else override
        for key, override in (rewritten.get("overrides") or {}).items()
    }
    if overrides:
        rewritten["overrides"] = overrides
    return rewritten


def corrupt_bin_dir(table: dict[str, typ.Any]) -> dict[str, typ.Any]:
    """Return ``table`` with a ``bin-dir`` that names a missing path.

    Parameters
    ----------
    table
        A binstall table, already origin-rewritten.

    Returns
    -------
    dict[str, Any]
        A copy whose ``bin-dir`` points under a directory the archive lacks.
    """
    return {**table, "bin-dir": "absent-dir/{bin}{binary-ext}"}


def synthesize_manifest(
    source: Path, version: str, table: dict[str, typ.Any], destination: Path
) -> None:
    """Write a manifest carrying ``source``'s identity and ``table``.

    The real ``[package]`` name and ``autobins``, every ``[[bin]]`` entry
    (with its ``required-features``), and ``[features]`` are copied, so
    binstall resolves the same binaries it would for the published crate. Only
    the binstall table's origin differs.

    Parameters
    ----------
    source
        The real manifest, whose identity is copied.
    version
        The release version to embed; a member manifest inherits it from the
        workspace, so it is supplied rather than derived.
    table
        The origin-rewritten binstall table to embed.
    destination
        Where to write the synthesized manifest.
    """
    document = tomllib.loads(source.read_text(encoding="utf-8"))
    package = document["package"]
    lines = [
        "[package]",
        f'name = "{package["name"]}"',
        f'version = "{version}"',
        'edition = "2024"',
        f'description = "{SYNTHETIC_DESCRIPTION}"',
    ]
    if package.get("autobins") is False:
        lines.append("autobins = false")
    for binary in document.get("bin", []):
        lines.extend(
            ["", "[[bin]]", f'name = "{binary["name"]}"', f'path = "{binary["path"]}"']
        )
        if "required-features" in binary:
            lines.append(
                f"required-features = {_toml_list(binary['required-features'])}"
            )
    if features := document.get("features"):
        lines.extend(["", "[features]"])
        lines.extend(
            f"{name} = {_toml_list(members)}" for name, members in features.items()
        )
    lines.extend(["", "[package.metadata.binstall]"])
    lines.extend(_render_table(table, prefix="package.metadata.binstall."))
    destination.write_text("\n".join(lines) + "\n", encoding="utf-8")


def _toml_list(values: Sequence[str]) -> str:
    """Render a list of strings as a TOML inline array."""
    return "[" + ", ".join(f'"{value}"' for value in values) + "]"


def _render_table(table: dict[str, typ.Any], prefix: str = "") -> list[str]:
    """Render a binstall table as TOML lines, recursing into overrides."""
    lines: list[str] = []
    for key, value in table.items():
        if isinstance(value, dict):
            lines.append(f"[{prefix}{key}]")
            lines.extend(_render_table(value, prefix=f"{prefix}{key}."))
        else:
            lines.append(f'{key} = "{value}"')
    return lines


@dataclass
class RequestLog:
    """Every request the local server received, and its status code."""

    entries: list[tuple[str, int]] = field(default_factory=list)

    def record(self, request_path: str, status: int) -> None:
        """Append one request to the log."""
        self.entries.append((request_path, status))

    def paths(self) -> list[str]:
        """Return the request paths in arrival order."""
        return [path for path, _ in self.entries]

    def succeeded(self) -> bool:
        """Return whether any request returned 200."""
        return any(status == 200 for _, status in self.entries)


def make_handler(
    directory: Path, log: RequestLog
) -> type[http.server.SimpleHTTPRequestHandler]:
    """Return a request handler serving ``directory`` and logging each path.

    Parameters
    ----------
    directory
        The server's root, holding one ``v<version>/`` folder per version.
    log
        The log the handler appends to.

    Returns
    -------
    type[SimpleHTTPRequestHandler]
        A handler class bound to ``directory`` and ``log``.
    """

    class LoggingHandler(http.server.SimpleHTTPRequestHandler):
        """Serve the release tree and record each request's outcome."""

        def __init__(self, *args: object, **kwargs: object) -> None:
            """Bind the handler to the served directory."""
            super().__init__(*args, directory=str(directory), **kwargs)  # type: ignore[arg-type]

        def log_message(self, format: str, *args: object) -> None:
            """Silence the per-request line; the log records what matters."""
            return None

        def do_GET(self) -> None:  # noqa: N802 - the stdlib method name.
            """Serve a GET, tolerating the probe binstall aborts."""
            status = self._status()
            try:
                super().do_GET()
            # Two clauses rather than one tuple: `ruff format` 0.17.6 rewrites
            # a bare `except (A, B):` to the invalid `except A, B:`. binstall
            # aborts its probe GET after the headers, so a broken pipe here is
            # expected and must not fail the run.
            except BrokenPipeError:
                return
            except ConnectionResetError:
                return
            finally:
                log.record(self.path, status)

        def _status(self) -> int:
            """Return the status the requested path would be served with."""
            relative = self.path.split("?", 1)[0].lstrip("/")
            return 200 if (directory / relative).is_file() else 404

    return LoggingHandler


def make_certificate(directory: Path) -> tuple[Path, Path]:
    """Create a throwaway certificate and key for ``127.0.0.1``.

    Parameters
    ----------
    directory
        Where to write ``cert.pem`` and ``key.pem``.

    Returns
    -------
    tuple[Path, Path]
        The certificate and key paths.

    Raises
    ------
    VerificationError
        If ``openssl`` is unavailable or fails.
    """
    cert = directory / "cert.pem"
    key = directory / "key.pem"
    if shutil.which("openssl") is None:
        raise VerificationError("openssl is required to make the throwaway certificate")
    completed = subprocess.run(  # noqa: S603 - a fixed argument vector.
        [
            "openssl",
            "req",
            "-x509",
            "-newkey",
            "rsa:2048",
            "-nodes",
            "-keyout",
            str(key),
            "-out",
            str(cert),
            "-days",
            "1",
            "-subj",
            "/CN=127.0.0.1",
            "-addext",
            "subjectAltName=IP:127.0.0.1",
            "-addext",
            "basicConstraints=critical,CA:FALSE",
        ],
        check=False,
        capture_output=True,
    )
    if completed.returncode != 0:
        raise VerificationError(
            f"openssl failed: {completed.stderr.decode(errors='replace')}"
        )
    return cert, key


class LocalServer:
    """A threaded HTTPS server bound to ``127.0.0.1`` on an ephemeral port."""

    def __init__(self, directory: Path, cert: Path, key: Path) -> None:
        """Bind a TLS-wrapped server to ``127.0.0.1`` on an ephemeral port."""
        self.log = RequestLog()
        self._server = http.server.ThreadingHTTPServer(
            ("127.0.0.1", 0), make_handler(directory, self.log)
        )
        context = ssl.SSLContext(ssl.PROTOCOL_TLS_SERVER)
        context.load_cert_chain(certfile=cert, keyfile=key)
        self._server.socket = context.wrap_socket(self._server.socket, server_side=True)
        self._thread = threading.Thread(target=self._server.serve_forever, daemon=True)

    @property
    def port(self) -> int:
        """Return the port the server bound."""
        return int(self._server.server_address[1])

    def __enter__(self) -> LocalServer:
        """Start serving for the duration of a ``with`` block."""
        self._thread.start()
        return self

    def __exit__(self, *exc: object) -> None:
        """Stop serving when the ``with`` block exits, even on failure."""
        self._server.shutdown()
        self._server.server_close()
        self._thread.join(timeout=10)


def publish_dist(
    source: Path, version: str, targets: Sequence[str], served: Path
) -> None:
    """Copy one version's archives into a ``v<version>/`` folder to serve.

    Parameters
    ----------
    source
        The directory the packager wrote.
    version
        The version to serve.
    targets
        The targets whose archives to copy; only these are served.
    served
        The server's root directory.
    """
    target_dir = served / f"v{version}"
    target_dir.mkdir(parents=True, exist_ok=True)
    for names in required_files(version, targets).values():
        for name in names:
            shutil.copy2(source / name, target_dir / name)


@dataclass(frozen=True)
class InstallCase:
    """One package, version, and target to install, and where its files live."""

    package: str
    version: str
    target: str
    manifest: Path
    root: Path
    cert: Path


def binstall_command(case: InstallCase, binstall: Sequence[str]) -> list[str]:
    """Return the ``cargo binstall`` argument vector for one case.

    Parameters
    ----------
    case
        The package, version, target, and paths to install.
    binstall
        The command prefix that runs binstall.

    Returns
    -------
    list[str]
        The full argument vector, with compile and quick-install disabled.
    """
    return [
        *binstall,
        "--no-confirm",
        "--no-track",
        "--disable-strategies",
        "compile,quick-install",
        "--root-certificates",
        str(case.cert),
        "--manifest-path",
        str(case.manifest),
        "--root",
        str(case.root),
        "--install-path",
        str(case.root / "bin"),
        "--targets",
        case.target,
        f"{case.package}@{case.version}",
    ]


def installed_binary(root: Path, package: str, target: str) -> Path:
    """Return the path binstall installs the binary to."""
    suffix = ".exe" if target == WINDOWS_TARGET else ""
    return root / "bin" / f"{package}{suffix}"


def file_digest(path: Path) -> str:
    """Return the SHA-256 digest of a file."""
    hasher = sha256()
    with path.open("rb") as handle:
        while chunk := handle.read(READ_BUFFER_SIZE):
            hasher.update(chunk)
    return hasher.hexdigest()


def extract_member(archive: Path, member: str, destination: Path) -> Path:
    """Extract one member of an archive to ``destination``.

    Parameters
    ----------
    archive
        A ``.tgz`` or ``.zip`` archive.
    member
        The member path to extract.
    destination
        Where to write the extracted member.

    Returns
    -------
    Path
        ``destination``.

    Raises
    ------
    VerificationError
        If the member is absent.
    """
    if archive.suffix == ".zip":
        with zipfile.ZipFile(archive) as handle, handle.open(member) as source:
            destination.write_bytes(source.read())
        return destination
    with tarfile.open(archive, "r:gz") as handle:
        extracted = handle.extractfile(member)
        if extracted is None:
            raise VerificationError(f"{archive.name} has no member {member!r}")
        with extracted:
            destination.write_bytes(extracted.read())
    return destination


def assert_requests(log: RequestLog, version: str, targets: Sequence[str]) -> None:
    """Assert every request was for an expected archive and one succeeded.

    Parameters
    ----------
    log
        The server's request log.
    version
        The version served.
    targets
        The targets the check resolves.

    Raises
    ------
    VerificationError
        If a request path is unexpected or none returned 200.
    """
    allowed = {
        f"/v{version}/{archive_name(package, target, version)}"
        for package in PACKAGES
        for target in targets
    }
    unexpected = sorted({path for path in log.paths() if path not in allowed})
    if unexpected:
        raise VerificationError(f"unexpected request paths: {unexpected}")
    if not log.succeeded():
        raise VerificationError("no request returned 200")


@dataclass(frozen=True)
class RunContext:
    """The shared state every case in one run uses."""

    dist: Path
    work: Path
    cert: Path
    binstall: Sequence[str]
    negative_control: bool


@dataclass(frozen=True)
class CaseTargets:
    """The package, version, target, and real manifest one case installs from."""

    package: str
    version: str
    target: str
    source_manifest: Path


def run_case(context: RunContext, server: LocalServer, selected: CaseTargets) -> None:
    """Run one binstall case against the running local server.

    Parameters
    ----------
    context
        The archives, scratch directory, certificate, and run options.
    server
        The running local server.
    selected
        The package, version, target, and manifest to install from.
    """
    table = rewrite_origin(read_binstall_table(selected.source_manifest), server.port)
    if context.negative_control:
        table = corrupt_bin_dir(table)
    case = InstallCase(
        package=selected.package,
        version=selected.version,
        target=selected.target,
        # Each version needs its own manifest and install root: binstall
        # refuses to overwrite an existing binary (os error 17), so two
        # versions sharing one root would collide.
        manifest=context.work
        / f"{selected.package}-{selected.target}-{selected.version}.Cargo.toml",
        root=context.work
        / f"root-{selected.package}-{selected.target}-{selected.version}",
        cert=context.cert,
    )
    synthesize_manifest(
        selected.source_manifest, selected.version, table, case.manifest
    )

    before = len(server.log.entries)
    completed = subprocess.run(  # noqa: S603 - a fixed argument vector.
        binstall_command(case, context.binstall),
        check=False,
        capture_output=True,
    )
    case_log = RequestLog(entries=server.log.entries[before:])

    if context.negative_control:
        _check_negative_control(case_log, completed)
    else:
        _check_positive_case(context, selected, case, case_log, completed)


def _check_negative_control(
    case_log: RequestLog, completed: subprocess.CompletedProcess[bytes]
) -> None:
    """Require a fetched archive and a non-zero exit from the negative control.

    Parameters
    ----------
    case_log
        The requests this case made.
    completed
        The finished ``cargo binstall`` process.

    Raises
    ------
    VerificationError
        If nothing was fetched or the install unexpectedly succeeded.
    """
    if not case_log.succeeded():
        raise VerificationError("the negative control fetched nothing")
    if completed.returncode == 0:
        raise VerificationError("the negative control installed successfully")


def _check_positive_case(
    context: RunContext,
    selected: CaseTargets,
    case: InstallCase,
    case_log: RequestLog,
    completed: subprocess.CompletedProcess[bytes],
) -> None:
    """Require a successful install whose bytes match the packaged member.

    Parameters
    ----------
    context
        The archives, scratch directory, certificate, and run options.
    selected
        The package, version, target, and manifest the case installed from.
    case
        The rendered install case, holding the install root.
    case_log
        The requests this case made.
    completed
        The finished ``cargo binstall`` process.

    Raises
    ------
    VerificationError
        If the install failed, a request path was unexpected, or the installed
        bytes differ from the packaged member.
    """
    package, version, target = selected.package, selected.version, selected.target
    if completed.returncode != 0:
        # binstall logs to standard output, so both streams go in the message.
        detail = (completed.stdout + completed.stderr).decode(errors="replace")
        raise VerificationError(
            f"binstall failed for {package}@{version} {target} "
            f"(exit {completed.returncode}): {detail}"
        )
    assert_requests(case_log, version, (target,))
    installed = installed_binary(case.root, package, target)
    reference = extract_member(
        context.dist / archive_name(package, target, version),
        member_name(package, target, version),
        context.work / f"reference-{package}-{target}.bin",
    )
    if file_digest(installed) != file_digest(reference):
        raise VerificationError(
            f"{package}@{version} {target}: installed bytes differ from "
            "the packaged member"
        )


@dataclass(frozen=True)
class VerifyRequest:
    """Everything one verification run needs beyond the archive directory."""

    manifests: dict[str, Path]
    versions: Sequence[str]
    targets: Sequence[str]
    binstall: Sequence[str]
    negative_control: bool


def verify(dist: Path, request: VerifyRequest) -> None:
    """Run every package, target, and version against the local server.

    Parameters
    ----------
    dist
        The directory holding the packaged archives.
    request
        The manifests, versions, targets, binstall command, and whether this
        is the negative control.
    """
    manifests = request.manifests
    versions = request.versions
    targets = request.targets
    binstall = request.binstall
    negative_control = request.negative_control
    for version in versions:
        verify_dist(dist, version, targets)

    work_root = Path(tempfile.mkdtemp(prefix="verify-binstall-local-"))
    try:
        cert, key = make_certificate(work_root)
        served = work_root / "served"
        for version in versions:
            publish_dist(dist, version, targets, served)
        context = RunContext(
            dist=dist,
            work=work_root,
            cert=cert,
            binstall=binstall,
            negative_control=negative_control,
        )
        with LocalServer(served, cert, key) as server:
            for version in versions:
                for package in PACKAGES:
                    for target in targets:
                        run_case(
                            context,
                            server,
                            CaseTargets(
                                package=package,
                                version=version,
                                target=target,
                                source_manifest=manifests[package],
                            ),
                        )
    finally:
        shutil.rmtree(work_root, ignore_errors=True)


def manifest_version(manifest: Path) -> str:
    """Return a manifest's package version, inherited or literal.

    Parameters
    ----------
    manifest
        A workspace root ``Cargo.toml`` (which declares the version literally)
        or a member manifest that inherits ``[workspace.package].version``.

    Returns
    -------
    str
        The package's version.

    Raises
    ------
    VerificationError
        If the manifest declares no usable version.
    """
    document = tomllib.loads(manifest.read_text(encoding="utf-8"))
    version = document.get("package", {}).get("version")
    if isinstance(version, str):
        return version
    inherited = document.get("workspace", {}).get("package", {}).get("version")
    if isinstance(inherited, str):
        return inherited
    raise VerificationError(f"{manifest} declares no version")


def build_parser() -> argparse.ArgumentParser:
    """Return the command-line parser for the local binstall check."""
    parser = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    parser.add_argument("--dist", type=Path, required=True)
    parser.add_argument("--root-manifest", type=Path, required=True)
    parser.add_argument("--installer-manifest", type=Path, required=True)
    parser.add_argument(
        "--version",
        action="append",
        dest="versions",
        metavar="VERSION",
        help="a version to check; repeat for several (default: the manifest version)",
    )
    parser.add_argument(
        "--target",
        action="append",
        dest="targets",
        metavar="TRIPLE",
        help="a target to resolve; repeat for several (default: all five)",
    )
    parser.add_argument(
        "--binstall",
        default="cargo binstall",
        help="the command that runs binstall (default: 'cargo binstall')",
    )
    parser.add_argument(
        "--negative-control",
        action="store_true",
        help="corrupt bin-dir and require binstall to fail after a fetch",
    )
    return parser


def main(argv: list[str] | None = None) -> int:
    """Run the local binstall check and return its exit code.

    Parameters
    ----------
    argv
        The arguments to parse, defaulting to ``sys.argv[1:]``.

    Returns
    -------
    int
        ``0`` on success, ``1`` when the check reveals a defect, ``2`` on a
        usage error.
    """
    args = build_parser().parse_args(argv)
    manifests = {
        "whitaker": args.root_manifest,
        "whitaker-installer": args.installer_manifest,
    }
    versions = args.versions or [manifest_version(args.root_manifest)]
    targets = tuple(args.targets) if args.targets else TARGETS
    try:
        verify(
            args.dist,
            VerifyRequest(
                manifests=manifests,
                versions=versions,
                targets=targets,
                binstall=tuple(args.binstall.split()),
                negative_control=args.negative_control,
            ),
        )
    except VerificationError as error:
        print(f"verify_binstall_local: {error}", file=sys.stderr)
        return 1
    outcome = "negative control passed" if args.negative_control else "installed"
    print(f"verify_binstall_local: {outcome} for {', '.join(PACKAGES)} at {versions}")
    return 0


if __name__ == "__main__":
    sys.exit(main())
