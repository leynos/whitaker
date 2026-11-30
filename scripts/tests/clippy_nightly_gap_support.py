"""Shared loaders and doubles for the Clippy nightly-gap checker tests.

The suite spans three modules: the pure assessment, the bounded fetch, and
the real subprocess. Keeping the module loader, the toolchain documents, the
``urlopen`` stand-ins and the loopback server here stops each test module
from restating them.

Run with ``make test-clippy-nightly-gap``.
"""

from __future__ import annotations

import collections.abc as cabc
import contextlib
import dataclasses
import http.server
import importlib.util
import subprocess
import sys
import threading
import types
from pathlib import Path

SCRIPTS = Path(__file__).resolve().parents[1]
REPOSITORY_ROOT = SCRIPTS.parent
SCRIPT = SCRIPTS / "check_clippy_nightly_gap.py"
LIVE_TOOLCHAIN = REPOSITORY_ROOT / "rust-toolchain.toml"

# The checker imports its transport module by name when run directly, where
# Python puts the script's directory first on sys.path. The tests load the
# checker by file path, so they add that directory themselves.
if str(SCRIPTS) not in sys.path:
    sys.path.insert(0, str(SCRIPTS))


def load_fetch() -> types.ModuleType:
    """Import the checker's transport module."""
    return importlib.import_module("clippy_nightly_gap_fetch")


def load_checker() -> types.ModuleType:
    """Import the checker script as a module."""
    spec = importlib.util.spec_from_file_location("check_clippy_nightly_gap", SCRIPT)
    if spec is None or spec.loader is None:
        message = "could not load the Clippy nightly-gap checker"
        raise ImportError(message)
    module = importlib.util.module_from_spec(spec)
    # Dataclass string annotations and Cyclopts resolve through sys.modules,
    # so the module must be registered before its body runs.
    sys.modules[spec.name] = module
    try:
        spec.loader.exec_module(module)
    except BaseException:
        sys.modules.pop(spec.name, None)
        raise
    return module


def document(channel: str = "nightly-2031-03-07") -> bytes:
    """Return a minimal toolchain document naming ``channel``."""
    return f'[toolchain]\nchannel = "{channel}"\n'.encode()


def diagnose(error: BaseException) -> str:
    """Return an exception's message and cause chain for a readable assertion."""
    parts = [str(error)]
    cause = error.__cause__
    while cause is not None:
        parts.append(str(cause))
        cause = cause.__cause__
    return " | ".join(parts)


class Response:
    """A minimal opener response carrying fixed bytes or a read failure."""

    def __init__(self, data: bytes, error: BaseException | None = None) -> None:
        """Store the bytes to return and any error ``read`` must raise."""
        self._data = data
        self._error = error
        self.read_sizes: list[int] = []

    def __enter__(self) -> Response:
        """Enter the response context."""
        return self

    def __exit__(self, *error: object) -> None:
        """Leave the response context."""
        del error

    def read(self, amount: int = -1) -> bytes:
        """Return at most ``amount`` bytes, or raise the prepared error."""
        self.read_sizes.append(amount)
        if self._error is not None:
            raise self._error
        return self._data if amount < 0 else self._data[:amount]


class Recorder:
    """A ``build_opener`` stand-in that records the open calls."""

    def __init__(self, response: Response) -> None:
        """Store the response to return."""
        self._response = response
        self.handlers: tuple[object, ...] = ()
        self.calls: list[tuple[object, int]] = []

    def __call__(self, *handlers: object) -> Recorder:
        """Record the handlers and return this opener."""
        self.handlers = handlers
        return self

    def open(self, request: object, *, timeout: int) -> Response:
        """Record the request and return the prepared response."""
        self.calls.append((request, timeout))
        return self._response


class Raiser:
    """A ``build_opener`` stand-in whose ``open`` raises one prepared error."""

    def __init__(self, error: BaseException) -> None:
        """Store the error to raise."""
        self._error = error

    def __call__(self, *handlers: object) -> Raiser:
        """Accept the handlers and return this opener."""
        del handlers
        return self

    def open(self, request: object, *, timeout: int) -> Response:
        """Raise the prepared error."""
        del request, timeout
        raise self._error


@dataclasses.dataclass(frozen=True)
class Reply:
    """What the loopback server sends for one request."""

    status: int = 200
    headers: cabc.Mapping[str, str] | None = None
    declared_length: int | None = None


@contextlib.contextmanager
def serve(
    body: bytes,
    reply: Reply | None = None,
    requests: list[str] | None = None,
) -> cabc.Iterator[str]:
    """Serve one toolchain document on loopback and yield its URL."""
    response = reply or Reply()

    class Handler(http.server.BaseHTTPRequestHandler):
        """Answer every GET with the prepared body and reply."""

        def do_GET(self) -> None:
            """Write the prepared response."""
            if requests is not None:
                requests.append(self.path)
            self.send_response(response.status)
            for name, value in (response.headers or {}).items():
                self.send_header(name, value)
            length = (
                response.declared_length
                if response.declared_length is not None
                else len(body)
            )
            self.send_header("Content-Length", str(length))
            self.end_headers()
            self.wfile.write(body)

        def log_message(self, format: str, *args: object) -> None:
            """Keep the test output quiet."""
            del format, args

    server = http.server.ThreadingHTTPServer(("127.0.0.1", 0), Handler)
    thread = threading.Thread(target=server.serve_forever, daemon=True)
    thread.start()
    try:
        host, port = server.server_address[:2]
        yield f"http://{host}:{port}/rust-toolchain.toml"
    finally:
        server.shutdown()
        server.server_close()
        thread.join(timeout=5)


def write_toolchain(path: Path, channel: str) -> Path:
    """Write a minimal toolchain file naming ``channel``."""
    path.write_text(f'[toolchain]\nchannel = "{channel}"\n', encoding="utf-8")
    return path


def run_script(*arguments: str) -> subprocess.CompletedProcess[str]:
    """Run the checker as a real subprocess with the test interpreter."""
    return subprocess.run(
        [sys.executable, str(SCRIPT), *arguments],
        capture_output=True,
        text=True,
        check=False,
        timeout=60,
    )
