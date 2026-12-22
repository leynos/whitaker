"""Local HTTPS server and request log for the local binstall check.

The check must serve release archives at the same URL shape the real binstall
table names. This module supplies the throwaway certificate, the threaded TLS
server, and the request log used to assert what binstall fetched.
"""

from __future__ import annotations

import http.server
import shutil
import ssl
import subprocess  # noqa: S404 - openssl is invoked as a fixed argument vector.
import threading
from dataclasses import dataclass, field
from pathlib import Path

from verify_binstall_artefacts import VerificationError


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
            # Record before the body is served so the runner's snapshot after
            # binstall exits cannot miss the request.
            log.record(self.path, status)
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
