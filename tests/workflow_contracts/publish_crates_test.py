"""Contract tests for ``scripts/publish_crates.py``.

A release publishes three crates in lockstep, and a partial publication must be
completable by re-running the job. These tests stand a local HTTP server in for
the crates.io API and a stub ``cargo`` on ``PATH``, then assert exactly which
packages the script publishes in each registry state, and that an ambiguous
registry answer never reaches ``cargo``.

Run via ``make test-workflow-contracts``.
"""

from __future__ import annotations

import http.server
import importlib.util
import os
import socketserver
import stat
import subprocess  # noqa: S404 - the stub cargo runs as a subprocess.
import threading
import types
import typing as typ
import urllib.error
import urllib.request
from http import HTTPStatus
from pathlib import Path as FilePath

import pytest

REPOSITORY_ROOT = FilePath(__file__).resolve().parents[2]
SCRIPT = REPOSITORY_ROOT / "scripts" / "publish_crates.py"

PACKAGES: typ.Final[tuple[str, ...]] = (
    "whitaker-common",
    "whitaker-installer",
    "whitaker",
)
VERSION: typ.Final[str] = "0.4.0"
REGISTRY_USER_AGENT: typ.Final[str] = "whitaker-release-script"


def _load_publish_crates() -> types.ModuleType:
    """Load ``scripts/publish_crates.py`` as a module without a package path."""
    spec = importlib.util.spec_from_file_location("publish_crates", SCRIPT)
    assert spec is not None and spec.loader is not None, "cannot load publish_crates"
    module = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(module)
    return module


publish_crates = _load_publish_crates()


class RegistryStub:
    """A registry API stub answering per crate and version status codes."""

    def __init__(
        self,
        answers: dict[tuple[str, str], int],
        *,
        require_user_agent: bool = True,
    ) -> None:
        """Start a stub that answers each crate version with its mapped status."""
        self.answers = answers
        self.require_user_agent = require_user_agent
        self.requested: list[str] = []
        stub = self

        class Handler(http.server.BaseHTTPRequestHandler):
            """Answer registry lookups from the stub's answer table."""

            def do_GET(self) -> None:  # noqa: N802 - the stdlib method name.
                """Answer one registry lookup."""
                stub.requested.append(self.path)
                # The header gate runs before routing, so an anonymous or
                # default-agent request is forbidden whatever crate it names.
                header = self.headers.get("User-Agent")
                if stub.require_user_agent and header != REGISTRY_USER_AGENT:
                    self.send_response(HTTPStatus.FORBIDDEN)
                    self.end_headers()
                    return
                # Path is /crates/<name>/<version>; answer that exact pair.
                parts = self.path.strip("/").split("/")
                name = parts[1] if len(parts) > 1 else ""
                version = parts[2] if len(parts) > 2 else ""
                status = stub.answers.get((name, version), HTTPStatus.NOT_FOUND)
                self.send_response(status)
                self.end_headers()

            def log_message(self, format: str, *args: object) -> None:
                """Silence the per-request line."""
                return None

        self._server = http.server.ThreadingHTTPServer(("127.0.0.1", 0), Handler)
        self._thread = threading.Thread(target=self._server.serve_forever, daemon=True)

    @property
    def url(self) -> str:
        """Return the base URL the stub is listening on."""
        return f"http://127.0.0.1:{self._server.server_address[1]}"

    def __enter__(self) -> RegistryStub:
        """Start the stub for the duration of a ``with`` block."""
        self._thread.start()
        return self

    def __exit__(self, *exc: object) -> None:
        """Stop the stub when the ``with`` block exits."""
        self._server.shutdown()
        self._server.server_close()
        self._thread.join(timeout=10)


class ClosingRegistry:
    """A registry endpoint that closes each connection without responding."""

    def __init__(self) -> None:
        """Start a TCP server that drops connected clients."""

        class Handler(socketserver.BaseRequestHandler):
            """Close the accepted connection immediately."""

            def handle(self) -> None:
                """Drop the request without writing a response."""
                self.request.close()

        self._server = socketserver.ThreadingTCPServer(("127.0.0.1", 0), Handler)
        self._thread = threading.Thread(target=self._server.serve_forever, daemon=True)

    @property
    def url(self) -> str:
        """Return the base URL the closing endpoint is listening on."""
        return f"http://127.0.0.1:{self._server.server_address[1]}"

    def __enter__(self) -> ClosingRegistry:
        """Start the endpoint for the duration of a ``with`` block."""
        self._thread.start()
        return self

    def __exit__(self, *exc: object) -> None:
        """Stop the endpoint when the ``with`` block exits."""
        self._server.shutdown()
        self._server.server_close()
        self._thread.join(timeout=10)


def _stub_cargo(tmp_path: FilePath, *, exit_code: int = 0) -> tuple[FilePath, FilePath]:
    """Write a ``cargo`` stub that logs its arguments and exits ``exit_code``."""
    bin_dir = tmp_path / "bin"
    bin_dir.mkdir()
    calls = tmp_path / "calls.log"
    cargo = bin_dir / "cargo"
    cargo.write_text(
        f'#!/usr/bin/env bash\necho "$*" >>"{calls}"\nexit {exit_code}\n',
        encoding="utf-8",
    )
    cargo.chmod(cargo.stat().st_mode | stat.S_IEXEC)
    return bin_dir, calls


def _run(
    tmp_path: FilePath,
    registry_url: str,
    *,
    extra: typ.Sequence[str] = (),
    exit_code: int = 0,
) -> subprocess.CompletedProcess[str]:
    """Run the script with the stub ``cargo`` first on ``PATH``."""
    bin_dir, _calls = _stub_cargo(tmp_path, exit_code=exit_code)
    env = {**os.environ, "PATH": f"{bin_dir}{os.pathsep}{os.environ['PATH']}"}
    command = [
        "python3",
        str(SCRIPT),
        *[item for package in PACKAGES for item in ("--package", package)],
        "--version",
        VERSION,
        "--registry-api",
        registry_url,
        *extra,
    ]
    return subprocess.run(  # noqa: S603 - a fixed argument vector.
        command, check=False, capture_output=True, text=True, env=env
    )


def _calls(tmp_path: FilePath) -> list[str]:
    """Return the stub ``cargo`` invocations, one per line."""
    log = tmp_path / "calls.log"
    return log.read_text(encoding="utf-8").splitlines() if log.is_file() else []


# ---------------------------------------------------------------------------
# Registry states
# ---------------------------------------------------------------------------


def test_nothing_published_publishes_all_three(tmp_path: FilePath) -> None:
    """When no crate is published, one cargo call names all three."""
    with RegistryStub({}) as registry:
        completed = _run(tmp_path, registry.url)
    assert completed.returncode == 0, completed.stderr
    assert _calls(tmp_path) == [
        "publish --locked -p whitaker-common -p whitaker-installer -p whitaker"
    ], "all three crates must be published together"
    assert registry.requested == [
        f"/crates/{package}/{VERSION}" for package in PACKAGES
    ], "each crate's release version must be queried at its exact path"


def test_partial_publication_publishes_only_the_remainder(tmp_path: FilePath) -> None:
    """A published crate is skipped, so a re-run completes the set."""
    with RegistryStub({("whitaker-common", VERSION): HTTPStatus.OK}) as registry:
        completed = _run(tmp_path, registry.url)
    assert completed.returncode == 0, completed.stderr
    assert _calls(tmp_path) == ["publish --locked -p whitaker-installer -p whitaker"], (
        "only the two unpublished crates must be published"
    )


def test_an_old_version_does_not_count_as_the_release_version(
    tmp_path: FilePath,
) -> None:
    """A published older version must not skip the release version."""
    with RegistryStub({("whitaker-common", "0.3.0"): HTTPStatus.OK}) as registry:
        completed = _run(tmp_path, registry.url)
    assert completed.returncode == 0, completed.stderr
    assert _calls(tmp_path) == [
        "publish --locked -p whitaker-common -p whitaker-installer -p whitaker"
    ], "an old published version must not skip the release version"


def test_all_published_calls_no_cargo(tmp_path: FilePath) -> None:
    """When every crate is published, the script exits 0 without cargo."""
    answers = {(package, VERSION): HTTPStatus.OK for package in PACKAGES}
    with RegistryStub(answers) as registry:
        completed = _run(tmp_path, registry.url)
    assert completed.returncode == 0, completed.stderr
    assert _calls(tmp_path) == [], "a fully published release must not call cargo"
    assert "already" in completed.stdout or "published" in completed.stdout, (
        "the script must report that the release is already published"
    )


# ---------------------------------------------------------------------------
# Failure modes
# ---------------------------------------------------------------------------


def test_a_server_error_fails_without_publishing(tmp_path: FilePath) -> None:
    """A 500 is not "unpublished": the script fails before calling cargo."""
    with RegistryStub(
        {("whitaker-common", VERSION): HTTPStatus.INTERNAL_SERVER_ERROR}
    ) as registry:
        completed = _run(tmp_path, registry.url)
    assert completed.returncode == 1, (
        f"a server error must fail the run, got: {completed.stdout}\n{completed.stderr}"
    )
    assert _calls(tmp_path) == [], "cargo must not run after a server error"
    assert "refusing to guess" in completed.stderr, (
        f"the diagnostic must report the ambiguous answer: {completed.stderr}"
    )


def test_a_network_error_fails_without_publishing(tmp_path: FilePath) -> None:
    """A dropped registry connection fails the run and never publishes."""
    bin_dir, calls_log = _stub_cargo(tmp_path)
    env = {**os.environ, "PATH": f"{bin_dir}{os.pathsep}{os.environ['PATH']}"}
    with ClosingRegistry() as registry:
        command = [
            "python3",
            str(SCRIPT),
            "--package",
            "whitaker",
            "--version",
            VERSION,
            "--registry-api",
            registry.url,
        ]
        completed = subprocess.run(  # noqa: S603 - a fixed argument vector.
            command, check=False, capture_output=True, text=True, env=env
        )
    assert completed.returncode == 1, (
        f"a dropped connection must fail the run, got: {completed.stdout}\n"
        f"{completed.stderr}"
    )
    assert not calls_log.exists(), "cargo must not run on a network failure"
    assert "registry request for whitaker/0.4.0 failed" in completed.stderr, (
        f"the diagnostic must name the failed registry request: {completed.stderr}"
    )


def test_a_request_without_a_user_agent_is_rejected(tmp_path: FilePath) -> None:
    """The registry rejects an anonymous request, and the script sends its own."""
    with RegistryStub({}, require_user_agent=True) as registry:
        # Prove the stub rejects an anonymous request, so a 200 below is
        # evidence that the script sent the required User-Agent.
        anonymous = urllib.request.Request(
            registry.url + "/crates/whitaker/0.4.0", headers={"User-Agent": ""}
        )
        with pytest.raises(urllib.error.HTTPError) as raised:
            urllib.request.urlopen(anonymous)  # noqa: S310
        assert raised.value.code == HTTPStatus.FORBIDDEN, (
            "the stub must reject an anonymous request"
        )

    with RegistryStub({}, require_user_agent=True) as registry:
        completed = _run(tmp_path, registry.url)
    # The script sends the exact publisher User-Agent, so its own run succeeds.
    assert completed.returncode == 0, completed.stderr


def test_cargo_failure_fails_the_run(tmp_path: FilePath) -> None:
    """A non-zero cargo exit fails the script."""
    with RegistryStub({}) as registry:
        completed = _run(tmp_path, registry.url, exit_code=1)
    assert completed.returncode == 1, (
        f"cargo failure must fail the run, got: {completed.stdout}\n{completed.stderr}"
    )
    assert "cargo publish exited 1" in completed.stderr, (
        f"the diagnostic must report cargo's exit status: {completed.stderr}"
    )


# ---------------------------------------------------------------------------
# Dry run and command shape
# ---------------------------------------------------------------------------


def test_dry_run_reports_without_calling_cargo(tmp_path: FilePath) -> None:
    """``--dry-run`` names the command it would run and calls nothing."""
    with RegistryStub({}) as registry:
        completed = _run(tmp_path, registry.url, extra=("--dry-run",))
    assert completed.returncode == 0, completed.stderr
    assert _calls(tmp_path) == [], "a dry run must not call cargo"
    assert "would run cargo publish --locked" in completed.stdout, (
        f"the dry run must print the command it would run: {completed.stdout}"
    )


def test_build_metadata_version_is_rejected_before_the_registry() -> None:
    """A '+' version is refused before any registry request or publication."""
    with RegistryStub({}) as registry:
        with pytest.raises(publish_crates.PublishError, match="build metadata"):
            publish_crates.publish(
                registry.url, PACKAGES, f"{VERSION}+b.5", dry_run=True
            )
        assert registry.requested == [], (
            "build metadata must be rejected before any registry request"
        )


def test_publish_command_matches_the_documented_shape() -> None:
    """The argument vector is ``cargo publish --locked`` plus one ``-p`` each."""
    assert publish_crates.publish_command(PACKAGES) == [
        "cargo",
        "publish",
        "--locked",
        "-p",
        "whitaker-common",
        "-p",
        "whitaker-installer",
        "-p",
        "whitaker",
    ], "the publish command must name every crate with its own -p selector"


def test_reports_whether_a_crate_is_published() -> None:
    """``is_published`` maps 200 to True and 404 to False."""
    with RegistryStub({("whitaker", VERSION): HTTPStatus.OK}) as registry:
        assert publish_crates.is_published(registry.url, "whitaker", VERSION) is True, (
            "HTTP 200 must report the crate version as published"
        )
        assert (
            publish_crates.is_published(registry.url, "whitaker", "0.9.0") is False
        ), "HTTP 404 must report the crate version as unpublished"


def test_script_is_a_uv_script_with_no_dependencies() -> None:
    """The release runs before any Python package is installed."""
    header = SCRIPT.read_text(encoding="utf-8").splitlines()[:6]
    assert header[0] == "#!/usr/bin/env -S uv run --script", (
        "the script must declare its uv run shebang"
    )
    assert any("dependencies = []" in line for line in header), (
        "the script must declare no external dependencies"
    )
