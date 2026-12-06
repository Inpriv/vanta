"""Backend tests. Run with: docker compose exec api pytest -q."""

from __future__ import annotations

import struct
import sqlite3
import zlib
from pathlib import Path

import pytest
from fastapi.testclient import TestClient

from app.config import Settings
from app.main import create_app


def png(width: int = 64, height: int = 64, colour: int = 6) -> bytes:
    def chunk(kind: bytes, payload: bytes) -> bytes:
        return struct.pack(">I", len(payload)) + kind + payload + struct.pack(">I", zlib.crc32(kind + payload) & 0xFFFFFFFF)

    channels = 4 if colour == 6 else 3
    raw = b"".join(b"\x00" + bytes([80, 90, 160, 255][:channels]) * width for _ in range(height))
    ihdr = struct.pack(">IIBBBBB", width, height, 8, colour, 0, 0, 0)
    return b"\x89PNG\r\n\x1a\n" + chunk(b"IHDR", ihdr) + chunk(b"IDAT", zlib.compress(raw)) + chunk(b"IEND", b"")


@pytest.fixture()
def settings(tmp_path: Path) -> Settings:
    return Settings(
        data_dir=tmp_path,
        db_path=tmp_path / "vanta.db",
        secret="test-secret-that-is-definitely-long-enough",
        public_url="https://api.test",
        admin_token="admin-test",
        max_skin_bytes=512 * 1024,
        token_ttl_days=30,
        rate_limit_per_minute=10_000,
        mods_dir=tmp_path / "mods",
        skins_dir=tmp_path / "skins",
        log_level="warning",
    )


@pytest.fixture()
def client(settings: Settings):
    with TestClient(create_app(settings)) as c:
        yield c


def auth(client: TestClient, uuid: str = "a" * 32, name: str = "Steve") -> str:
    res = client.post("/api/v1/auth/device", json={"uuid": uuid, "username": name})
    assert res.status_code == 200, res.text
    return res.json()["token"]


def test_health(client: TestClient):
    res = client.get("/health")
    assert res.status_code == 200
    assert res.json()["status"] == "ok"


def test_health_cors_for_site(client: TestClient):
    res = client.get("/health", headers={"Origin": "https://getvanta.xyz"})
    assert res.headers["access-control-allow-origin"] == "https://getvanta.xyz"

    preflight = client.options(
        "/health",
        headers={"Origin": "https://getvanta.xyz", "Access-Control-Request-Method": "GET"},
    )
    assert preflight.headers["access-control-allow-origin"] == "https://getvanta.xyz"

    # Other origins must not get the header, so browsers block the read.
    denied = client.get("/health", headers={"Origin": "https://evil.example"})
    assert "access-control-allow-origin" not in denied.headers


def test_device_profile_roundtrip(client: TestClient):
    token = auth(client)
    headers = {"authorization": f"Bearer {token}"}
    res = client.put(
        f"/api/v1/profile/{'a' * 32}",
        headers=headers,
        json={"username": "Steve", "model": "slim", "badge": "beta", "client_version": "0.2.0", "mc_version": "26.3", "loader": "fabric"},
    )
    assert res.status_code == 200, res.text
    body = res.json()
    assert body["model"] == "slim"
    assert body["badge"] == "beta"

    res = client.get(f"/api/v1/profile/{'a' * 32}")
    assert res.status_code == 200
    assert res.json()["client_version"] == "0.2.0"


def test_profile_write_requires_the_right_token(client: TestClient):
    token = auth(client, "a" * 32)
    res = client.put(
        f"/api/v1/profile/{'b' * 32}",
        headers={"authorization": f"Bearer {token}"},
        json={"username": "Steve"},
    )
    assert res.status_code == 403


def test_unknown_badge_is_rejected(client: TestClient):
    token = auth(client)
    res = client.put(
        f"/api/v1/profile/{'a' * 32}",
        headers={"authorization": f"Bearer {token}"},
        json={"username": "Steve", "badge": "staff"},
    )
    assert res.status_code == 422


def test_skin_upload_download_delete(client: TestClient):
    token = auth(client)
    headers = {"authorization": f"Bearer {token}"}
    data = png()
    res = client.post(
        "/api/v1/skins/upload",
        headers=headers,
        data={"uuid": "a" * 32, "model": "slim"},
        files={"file": ("skin.png", data, "image/png")},
    )
    assert res.status_code == 200, res.text
    assert res.json()["model"] == "slim"

    res = client.get(f"/api/v1/skins/{'a' * 32}")
    assert res.status_code == 200
    assert res.content == data
    etag = res.headers["etag"]

    res = client.get(f"/api/v1/skins/{'a' * 32}", headers={"if-none-match": etag})
    assert res.status_code == 304

    res = client.delete(f"/api/v1/skins/{'a' * 32}", headers=headers)
    assert res.status_code == 200
    assert client.get(f"/api/v1/skins/{'a' * 32}").status_code == 404


def test_invalid_pngs_are_rejected(client: TestClient):
    token = auth(client)
    headers = {"authorization": f"Bearer {token}"}
    corrupt = bytearray(png())
    corrupt[40] ^= 0xFF
    for payload, name in [
        (b"not a png", "fake.png"),
        (png(32, 32), "small.png"),
        (png(64, 64, colour=0), "grey.png"),
        (bytes(corrupt), "corrupt.png"),
    ]:
        res = client.post(
            "/api/v1/skins/upload",
            headers=headers,
            data={"uuid": "a" * 32},
            files={"file": (name, payload, "image/png")},
        )
        assert res.status_code == 422, (name, res.text)


def test_oversized_skin_is_rejected(client: TestClient, settings: Settings):
    token = auth(client)
    res = client.post(
        "/api/v1/skins/upload",
        headers={"authorization": f"Bearer {token}"},
        data={"uuid": "a" * 32},
        files={"file": ("big.png", png() + b"\x00" * settings.max_skin_bytes, "image/png")},
    )
    assert res.status_code == 422


def test_device_token_cannot_rename_verified_profile(client: TestClient, settings: Settings):
    uuid = "e" * 32
    auth(client, uuid, "Original")
    with sqlite3.connect(settings.db_path) as conn:
        conn.execute("UPDATE profiles SET verified = 1 WHERE uuid = ?", (uuid,))
        conn.commit()
    auth(client, uuid, "Replacement")
    res = client.get(f"/api/v1/profile/{uuid}")
    assert res.status_code == 200
    assert res.json()["username"] == "Original"


def test_client_presence(client: TestClient):
    res = client.post(
        "/api/v1/clients/heartbeat",
        json={"uuid": "c" * 32, "username": "Alex", "client_version": "0.2.0", "mc_version": "26.3", "loader": "fabric"},
    )
    assert res.status_code == 200
    res = client.get(f"/api/v1/clients?uuids={'c' * 32},dddd")
    assert res.status_code == 200
    assert [c["uuid"] for c in res.json()["clients"]] == ["c" * 32]


def test_mod_publish_and_latest(client: TestClient, settings: Settings):
    jar = b"PK\x03\x04" + b"vanta" * 100
    res = client.post(
        "/api/v1/admin/mods",
        headers={"x-vanta-admin": "admin-test"},
        data={"mc_version": "26.3", "loader": "fabric", "version": "1.0.0", "notes": "first"},
        files={"file": ("vanta-client-1.0.0.jar", jar, "application/java-archive")},
    )
    assert res.status_code == 200, res.text
    res = client.get("/api/v1/mod/latest?mc=26.3&loader=fabric")
    assert res.status_code == 200
    body = res.json()
    assert body["version"] == "1.0.0"
    assert body["url"].endswith("vanta-client-1.0.0.jar")

    res = client.get("/api/v1/mod/download/vanta-client-1.0.0.jar")
    assert res.status_code == 200 and res.content == jar


def test_admin_requires_token(client: TestClient):
    res = client.post(
        "/api/v1/admin/mods",
        data={"mc_version": "26.3", "loader": "fabric", "version": "1.0.0"},
        files={"file": ("x.jar", b"PK\x03\x04", "application/java-archive")},
    )
    assert res.status_code == 403


def test_rate_limit(settings: Settings):
    limited = Settings(**{**settings.__dict__, "rate_limit_per_minute": 3})
    with TestClient(create_app(limited)) as client:
        codes = [
            client.post("/api/v1/auth/device", json={"uuid": "a" * 32, "username": "Steve"}).status_code
            for _ in range(5)
        ]
    assert codes[:3] == [200, 200, 200]
    assert 429 in codes
