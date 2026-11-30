"""Fetch Clippy's toolchain file with one bounded, redirect-refusing request.

This is the checker's only external effect, and it lives in a neighbouring
module so the transport policy has one home and the executable stays within
the repository's file-size limit. The fetch refuses any scheme but HTTPS or
loopback HTTP, refuses redirects rather than following them, bounds the time
and the bytes read, and rejects a response that ends before its declared
``Content-Length``.
"""

from __future__ import annotations

import email.message
import http.client
import ipaddress
import urllib.error
import urllib.parse
import urllib.request
from typing import cast

#: Clippy's own pinned toolchain, read from the raw file on ``main``. One
#: request serves the check; the GitHub API's contents endpoint would add a
#: JSON decode for no more information.
CLIPPY_TOOLCHAIN_URL = (
    "https://raw.githubusercontent.com/rust-lang/rust-clippy/main/rust-toolchain.toml"
)

#: How long one fetch may take before the check reports a transient failure.
REQUEST_TIMEOUT_SECONDS = 10

#: The largest toolchain file that will be read. The real file is a few
#: hundred bytes; a response past this bound is refused rather than buffered.
MAXIMUM_RESPONSE_BYTES = 64 * 1024


class NightlyGapError(Exception):
    """A toolchain source did not yield a dated nightly channel."""


def _redirect_failure(arguments: tuple[object, ...]) -> str:
    """Describe a refused redirect, naming the request and any target."""
    source = (
        cast(urllib.request.Request, arguments[0]).full_url
        if arguments
        else "the requested URL"
    )
    headers = arguments[4] if len(arguments) > 4 else None
    target = (
        cast(email.message.Message, headers).get("Location")
        if headers is not None
        else None
    )
    destination = f" to {target!r}" if target is not None else ""
    return (
        f"refusing redirect from {source!r}{destination}: the toolchain file "
        "must be served directly over https or loopback http"
    )


class _NoRedirects(urllib.request.HTTPRedirectHandler):
    """Refuse every redirect so one check makes exactly one request."""

    def http_error_302(self, *arguments: object) -> None:
        """Refuse a redirect rather than following it to an unchecked URL.

        The base handler fixes this method's five-argument signature, so the
        tuple is read rather than naming parameters the override cannot
        change.
        """
        raise NightlyGapError(_redirect_failure(arguments))

    http_error_301 = http_error_302
    http_error_303 = http_error_302
    http_error_307 = http_error_302
    http_error_308 = http_error_302


def _is_loopback(host: str | None) -> bool:
    """Return whether a URL host names the local machine."""
    if host == "localhost":
        return True
    if host is None:
        return False
    try:
        return ipaddress.ip_address(host).is_loopback
    except ValueError:
        return False


def _require_allowed_url(url: str) -> None:
    """Refuse anything but HTTPS or a loopback HTTP URL."""
    try:
        parsed = urllib.parse.urlparse(url)
    except ValueError as error:
        message = f"refusing to fetch {url!r}: it is not a valid URL"
        raise NightlyGapError(message) from error
    if parsed.scheme == "https" and parsed.hostname:
        return
    if parsed.scheme == "http" and _is_loopback(parsed.hostname):
        return
    message = (
        f"refusing to fetch {url!r}: only https, or http on a loopback host, "
        "is permitted"
    )
    raise NightlyGapError(message)


def _declared_length(response: object) -> int | None:
    """Return a response's declared Content-Length when it is a number."""
    headers = getattr(response, "headers", None)
    get_header = getattr(headers, "get", None)
    raw = get_header("Content-Length") if callable(get_header) else None
    if raw is None:
        return None
    try:
        return int(raw)
    except ValueError:
        return None


def _transport_detail(error: BaseException) -> str:
    """Describe a transport failure by kind."""
    if isinstance(error, urllib.error.HTTPError):
        return f"HTTP {error.code}"
    if isinstance(error, urllib.error.URLError):
        return str(error.reason)
    if isinstance(error, TimeoutError):
        return f"timed out after {REQUEST_TIMEOUT_SECONDS} seconds"
    if isinstance(error, http.client.HTTPException):
        return f"failed while reading the response: {error!r}"
    return str(error)


def _transport_failure(url: str, error: BaseException) -> str:
    """Describe a transport failure, naming its kind and the re-run remedy."""
    return (
        f"fetching {url} failed: {_transport_detail(error)}; re-run the "
        "workflow, which is usually enough"
    )


def _bounded(data: bytes, url: str, declared: int | None) -> bytes:
    """Refuse an oversized response or one shorter than it declared."""
    if len(data) > MAXIMUM_RESPONSE_BYTES:
        message = (
            f"{url} returned more than {MAXIMUM_RESPONSE_BYTES} bytes; "
            "refusing the oversized response"
        )
        raise NightlyGapError(message)
    if declared is not None and len(data) < declared:
        message = (
            f"{url} declared {declared} bytes but returned {len(data)}; "
            "refusing the truncated response"
        )
        raise NightlyGapError(message)
    return data


def fetch_toolchain(url: str) -> bytes:
    """Fetch one toolchain file with one bounded, redirect-refusing request."""
    _require_allowed_url(url)
    request = urllib.request.Request(
        url, headers={"User-Agent": "whitaker-clippy-nightly-gap"}
    )
    opener = urllib.request.build_opener(_NoRedirects)
    try:
        with opener.open(request, timeout=REQUEST_TIMEOUT_SECONDS) as response:
            declared = _declared_length(response)
            data = response.read(MAXIMUM_RESPONSE_BYTES + 1)
    except (
        urllib.error.HTTPError,
        urllib.error.URLError,
        TimeoutError,
        http.client.HTTPException,
        OSError,
    ) as error:
        message = _transport_failure(url, error)
        raise NightlyGapError(message) from error
    return _bounded(data, url, declared)
