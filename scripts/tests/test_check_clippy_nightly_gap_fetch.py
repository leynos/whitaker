"""Test the nightly-gap checker's one bounded fetch and its annotations.

The fetch is the only external effect, so its time and size bounds, its
scheme allow-list, and its error messages are pinned without touching the
network. The annotations are the only output a workflow reads, so external
text must not be able to start a command of its own.

Run with ``make test-clippy-nightly-gap``.
"""

from __future__ import annotations

import http.client
import types
import urllib.error
import urllib.request

import pytest

from clippy_nightly_gap_support import (
    LIVE_TOOLCHAIN,
    Raiser,
    Recorder,
    Response,
    diagnose,
    document,
)

#: A URL that passes the scheme check but never resolves.
UNREACHABLE = "https://example.invalid/rust-toolchain.toml"


def test_a_response_at_the_size_limit_is_accepted(
    clippy_gap_checker: types.ModuleType, monkeypatch: pytest.MonkeyPatch
) -> None:
    """A file exactly at the bound is read, not treated as oversized."""
    data = b"x" * clippy_gap_checker.MAXIMUM_RESPONSE_BYTES
    response = Response(data)
    monkeypatch.setattr(urllib.request, "build_opener", Recorder(response))
    fetched = clippy_gap_checker._fetch_toolchain(UNREACHABLE)
    assert fetched == data, len(fetched)
    assert response.read_sizes == [clippy_gap_checker.MAXIMUM_RESPONSE_BYTES + 1], (
        response.read_sizes
    )


def test_a_response_above_the_size_limit_is_refused(
    clippy_gap_checker: types.ModuleType, monkeypatch: pytest.MonkeyPatch
) -> None:
    """The read is bounded, and an oversized response is an error."""
    data = b"x" * (clippy_gap_checker.MAXIMUM_RESPONSE_BYTES + 10)
    response = Response(data)
    monkeypatch.setattr(urllib.request, "build_opener", Recorder(response))
    with pytest.raises(clippy_gap_checker.NightlyGapError, match="oversized") as caught:
        clippy_gap_checker._fetch_toolchain(UNREACHABLE)
    assert str(clippy_gap_checker.MAXIMUM_RESPONSE_BYTES) in str(caught.value)


def test_the_fetch_makes_exactly_one_request(
    clippy_gap_checker: types.ModuleType, monkeypatch: pytest.MonkeyPatch
) -> None:
    """One raw request is the whole external cost of a run."""
    recorder = Recorder(Response(document()))
    monkeypatch.setattr(urllib.request, "build_opener", recorder)
    clippy_gap_checker._fetch_toolchain(UNREACHABLE)
    assert len(recorder.calls) == 1, recorder.calls
    assert recorder.calls[0][1] == clippy_gap_checker.REQUEST_TIMEOUT_SECONDS, (
        recorder.calls
    )
    assert recorder.handlers == (clippy_gap_checker._NoRedirects,), recorder.handlers


def test_a_redirect_is_refused_rather_than_followed(
    clippy_gap_checker: types.ModuleType,
) -> None:
    """An HTTPS redirect to plain HTTP must not bypass the scheme policy."""
    handler = clippy_gap_checker._NoRedirects()
    request = urllib.request.Request(UNREACHABLE)
    with pytest.raises(clippy_gap_checker.NightlyGapError, match="redirect") as caught:
        handler.http_error_302(
            request,
            None,
            302,
            "Found",
            {"Location": "http://example.com/rust-toolchain.toml"},
        )
    assert "http://example.com/rust-toolchain.toml" in str(caught.value)


@pytest.mark.parametrize(
    "error",
    [
        pytest.param(http.client.IncompleteRead(b"partial"), id="incomplete-read"),
        pytest.param(ConnectionResetError("reset"), id="connection-reset"),
    ],
)
def test_an_interrupted_read_fails_closed(
    clippy_gap_checker: types.ModuleType,
    monkeypatch: pytest.MonkeyPatch,
    error: BaseException,
) -> None:
    """A partial or reset response is an error, not a truncated pin."""
    monkeypatch.setattr(urllib.request, "build_opener", Recorder(Response(b"", error)))
    with pytest.raises(clippy_gap_checker.NightlyGapError) as caught:
        clippy_gap_checker._fetch_toolchain(UNREACHABLE)
    message = diagnose(caught.value)
    assert UNREACHABLE in message, message
    assert "re-run" in message, message


def test_a_timeout_names_the_url_and_the_remedy(
    clippy_gap_checker: types.ModuleType, monkeypatch: pytest.MonkeyPatch
) -> None:
    """A transient timeout is reported, with a re-run as the remedy."""
    monkeypatch.setattr(urllib.request, "build_opener", Raiser(TimeoutError("slow")))
    with pytest.raises(clippy_gap_checker.NightlyGapError) as caught:
        clippy_gap_checker._fetch_toolchain(UNREACHABLE)
    message = diagnose(caught.value)
    assert UNREACHABLE in message, message
    assert "timed out" in message, message
    assert "re-run" in message, message


def test_a_url_error_names_the_url_and_the_remedy(
    clippy_gap_checker: types.ModuleType, monkeypatch: pytest.MonkeyPatch
) -> None:
    """A name-resolution failure is a transient error, not a quiet pass."""
    error = urllib.error.URLError("name resolution failed")
    monkeypatch.setattr(urllib.request, "build_opener", Raiser(error))
    with pytest.raises(clippy_gap_checker.NightlyGapError) as caught:
        clippy_gap_checker._fetch_toolchain(UNREACHABLE)
    message = diagnose(caught.value)
    assert UNREACHABLE in message, message
    assert "name resolution failed" in message, message
    assert "re-run" in message, message


@pytest.mark.parametrize("status", [404, 500])
def test_an_http_error_reports_its_status(
    clippy_gap_checker: types.ModuleType,
    monkeypatch: pytest.MonkeyPatch,
    status: int,
) -> None:
    """Both a missing and a broken upstream name the status and the URL."""
    error = urllib.error.HTTPError(UNREACHABLE, status, "error", None, None)
    monkeypatch.setattr(urllib.request, "build_opener", Raiser(error))
    with pytest.raises(clippy_gap_checker.NightlyGapError) as caught:
        clippy_gap_checker._fetch_toolchain(UNREACHABLE)
    message = diagnose(caught.value)
    assert UNREACHABLE in message, message
    assert f"HTTP {status}" in message, message


@pytest.mark.parametrize(
    "url",
    [
        pytest.param("ftp://example.invalid/rust-toolchain.toml", id="ftp"),
        pytest.param("file:///etc/passwd", id="file"),
        pytest.param("http://example.com/rust-toolchain.toml", id="remote-http"),
        pytest.param("https:///rust-toolchain.toml", id="https-without-host"),
        pytest.param("not-a-url", id="not-a-url"),
    ],
)
def test_a_disallowed_url_never_reaches_the_network(
    clippy_gap_checker: types.ModuleType,
    monkeypatch: pytest.MonkeyPatch,
    url: str,
) -> None:
    """Only HTTPS or loopback HTTP may be fetched."""
    recorder = Recorder(Response(document()))
    monkeypatch.setattr(urllib.request, "build_opener", recorder)
    with pytest.raises(clippy_gap_checker.NightlyGapError, match="refusing to fetch"):
        clippy_gap_checker._fetch_toolchain(url)
    assert recorder.calls == [], recorder.calls


def test_annotation_escaping_neutralizes_workflow_commands(
    clippy_gap_checker: types.ModuleType,
) -> None:
    """A newline in external text cannot start a new command line."""
    escaped = clippy_gap_checker._escape_annotation("50%\r\n::error::injected")
    assert escaped == "50%25%0D%0A::error::injected", escaped
    assert "\n" not in escaped, escaped
    assert "\r" not in escaped, escaped


def test_annotation_escaping_does_not_double_decode(
    clippy_gap_checker: types.ModuleType,
) -> None:
    """A literal escape sequence is escaped, not taken for a newline."""
    assert clippy_gap_checker._escape_annotation("%0A") == "%250A"


def test_main_keeps_an_injected_command_on_one_line(
    clippy_gap_checker: types.ModuleType,
    monkeypatch: pytest.MonkeyPatch,
    capsys: pytest.CaptureFixture[str],
) -> None:
    """A failure message from outside is escaped before it is printed."""
    message = "upstream\n::error::injected"

    def explode(url: str) -> bytes:
        """Raise the prepared failure for any URL."""
        del url
        raise clippy_gap_checker.NightlyGapError(message)

    monkeypatch.setattr(clippy_gap_checker, "_fetch_toolchain", explode)
    status = clippy_gap_checker.main(
        toolchain=LIVE_TOOLCHAIN,
        clippy_url=UNREACHABLE,
    )
    output = capsys.readouterr().out
    assert status == 1, output
    assert "%0A::error::injected" in output, output
    assert not any(
        line.startswith("::error::injected") for line in output.splitlines()
    ), output
