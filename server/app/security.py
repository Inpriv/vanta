"""Signed tokens, input validation and the in-process rate limiter."""

from __future__ import annotations

import base64
import hashlib
import hmac
import json
import re
import threading
import time
from collections import deque
from typing import Any

USERNAME_RE = re.compile(r"^[A-Za-z0-9_]{1,16}$")
UUID_RE = re.compile(r"^[0-9a-f]{32}$")

MODELS = {"classic", "slim"}


def normalize_uuid(value: str) -> str:
    raw = value.replace("-", "").strip().lower()
    if not UUID_RE.fullmatch(raw):
        raise ValueError("invalid uuid")
    return raw


def normalize_username(value: str) -> str:
    name = value.strip()
    if not USERNAME_RE.fullmatch(name):
        raise ValueError("invalid username")
    return name


def _b64(data: bytes) -> str:
    return base64.urlsafe_b64encode(data).rstrip(b"=").decode("ascii")


def _unb64(data: str) -> bytes:
    padding = "=" * (-len(data) % 4)
    return base64.urlsafe_b64decode(data + padding)


def issue_token(secret: str, uuid: str, kind: str, ttl_days: int) -> str:
    now = int(time.time())
    payload = {"sub": uuid, "kind": kind, "iat": now, "exp": now + ttl_days * 86400}
    body = _b64(json.dumps(payload, separators=(",", ":")).encode())
    mac = hmac.new(secret.encode(), body.encode(), hashlib.sha256).digest()
    return f"v1.{body}.{_b64(mac)}"


def verify_token(secret: str, token: str) -> dict[str, Any] | None:
    parts = token.split(".")
    if len(parts) != 3 or parts[0] != "v1":
        return None
    body = parts[1]
    expected = _b64(hmac.new(secret.encode(), body.encode(), hashlib.sha256).digest())
    if not hmac.compare_digest(expected, parts[2]):
        return None
    try:
        payload = json.loads(_unb64(body))
    except (ValueError, json.JSONDecodeError):
        return None
    if not isinstance(payload, dict) or payload.get("exp", 0) < time.time():
        return None
    return payload


def token_fingerprint(token: str) -> str:
    return hashlib.sha256(token.encode()).hexdigest()[:16]


class RateLimiter:
    """Sliding window per key. Bounded so a single host cannot grow it forever."""

    def __init__(self, limit: int, window: float = 60.0, max_keys: int = 10_000) -> None:
        self.limit = limit
        self.window = window
        self.max_keys = max_keys
        self._hits: dict[str, deque[float]] = {}
        self._lock = threading.Lock()

    def allow(self, key: str, cost: int = 1) -> bool:
        now = time.monotonic()
        with self._lock:
            bucket = self._hits.get(key)
            if bucket is None:
                if len(self._hits) >= self.max_keys:
                    self._evict(now)
                    if len(self._hits) >= self.max_keys:
                        return False
                bucket = deque()
                self._hits[key] = bucket
            while bucket and now - bucket[0] > self.window:
                bucket.popleft()
            if len(bucket) + cost > self.limit:
                return False
            bucket.extend([now] * cost)
            return True

    def _evict(self, now: float) -> None:
        stale = [k for k, v in self._hits.items() if not v or now - v[-1] > self.window]
        for key in stale:
            del self._hits[key]
