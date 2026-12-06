"""Vanta cosmetics backend.

The service only depends on FastAPI, httpx and the Python standard library. It
keeps SQLite files and PNG skins under VANTA_DATA_DIR, which is a Docker volume
in production.
"""

from __future__ import annotations

import hashlib
import hmac
import json
import logging
import os
import re
import time
import uuid as uuidlib
from contextlib import asynccontextmanager
from datetime import datetime, timedelta, timezone
from pathlib import Path
from typing import Any

import httpx
from fastapi import Depends, FastAPI, File, Form, HTTPException, Request, Response, UploadFile
from fastapi.middleware.cors import CORSMiddleware
from fastapi.responses import JSONResponse
from pydantic import BaseModel, Field

from . import catalog, db
from .config import Settings
from .config import load as load_settings
from .png import InvalidSkin, validate_skin
from .security import (
    MODELS,
    RateLimiter,
    issue_token,
    normalize_username,
    normalize_uuid,
    token_fingerprint,
    verify_token,
)

LOG = logging.getLogger("vanta.api")
MOD_FILE_RE = re.compile(r"^[A-Za-z0-9][A-Za-z0-9._+-]{0,127}$")
MOJANG_PROFILE_URL = "https://api.minecraftservices.com/minecraft/profile"


def utcnow() -> str:
    return datetime.now(timezone.utc).replace(microsecond=0).isoformat()


class _JsonFormatter(logging.Formatter):
    def format(self, record: logging.LogRecord) -> str:
        payload = {
            "ts": datetime.now(timezone.utc).isoformat(timespec="milliseconds"),
            "level": record.levelname,
            "logger": record.name,
            "message": record.getMessage(),
        }
        for key in ("method", "path", "status", "ms", "ip"):
            value = getattr(record, key, None)
            if value is not None:
                payload[key] = value
        if record.exc_info:
            payload["error"] = self.formatException(record.exc_info)
        return json.dumps(payload, separators=(",", ":"))


def _configure_logging(level: str) -> None:
    handler = logging.StreamHandler()
    handler.setFormatter(_JsonFormatter())
    root = logging.getLogger()
    root.handlers[:] = [handler]
    root.setLevel(level.upper())
    for name in ("uvicorn", "uvicorn.error", "uvicorn.access"):
        logging.getLogger(name).handlers[:] = [handler]
        logging.getLogger(name).propagate = False
    logging.getLogger("uvicorn.access").setLevel(logging.WARNING)


class ProfileUpdate(BaseModel):
    username: str
    client_version: str | None = None
    mc_version: str | None = None
    loader: str | None = None
    model: str = "classic"
    badge: str | None = None
    branding: str | None = None


class DeviceAuth(BaseModel):
    uuid: str
    username: str


class MinecraftAuth(BaseModel):
    access_token: str = Field(min_length=8, max_length=4096)


class Heartbeat(BaseModel):
    uuid: str
    username: str
    client_version: str | None = None
    mc_version: str | None = None
    loader: str | None = None


def _require_admin(request: Request) -> None:
    settings: Settings = request.app.state.settings
    token = request.headers.get("x-vanta-admin", "")
    if not settings.admin_token or not hmac.compare_digest(token, settings.admin_token):
        raise HTTPException(status_code=403, detail="admin token required")


def _auth(request: Request) -> dict[str, Any]:
    settings: Settings = request.app.state.settings
    header = request.headers.get("authorization", "")
    if not header.lower().startswith("bearer "):
        raise HTTPException(status_code=401, detail="bearer token required")
    payload = verify_token(settings.secret, header[7:].strip())
    if payload is None:
        raise HTTPException(status_code=401, detail="invalid or expired token")
    return payload


def _owned_uuid(payload: dict[str, Any], requested: str) -> str:
    uuid = normalize_uuid(requested)
    if payload.get("sub") != uuid:
        raise HTTPException(status_code=403, detail="token does not belong to this player")
    return uuid


def _public_url(request: Request) -> str:
    return str(request.base_url).rstrip("/")


def _profile(conn, uuid: str) -> dict[str, Any] | None:
    row = conn.execute("SELECT * FROM profiles WHERE uuid = ?", (uuid,)).fetchone()
    return dict(row) if row else None


def _skin_meta(conn, uuid: str, public_url: str) -> dict[str, Any] | None:
    row = conn.execute("SELECT * FROM skins WHERE uuid = ?", (uuid,)).fetchone()
    if not row:
        return None
    return {
        "url": f"{public_url}/api/v1/skins/{uuid}?v={row['sha256'][:12]}",
        "sha256": row["sha256"],
        "width": row["width"],
        "height": row["height"],
        "model": row["model"],
        "updated_at": row["updated_at"],
    }


def _profile_json(conn, row: dict[str, Any], public_url: str) -> dict[str, Any]:
    return {
        "uuid": row["uuid"],
        "username": row["username"],
        "client_version": row["client_version"],
        "mc_version": row["mc_version"],
        "loader": row["loader"],
        "model": row["model"],
        "badge": row["badge"],
        "branding": row["branding"],
        "verified": bool(row["verified"]),
        "skin": _skin_meta(conn, row["uuid"], public_url),
        "updated_at": row["updated_at"],
    }


def _upsert_profile(conn, uuid: str, username: str, verified: bool) -> None:
    now = utcnow()
    conn.execute(
        """INSERT INTO profiles (uuid, username, verified, created_at, updated_at)
           VALUES (?, ?, ?, ?, ?)
           ON CONFLICT(uuid) DO UPDATE SET username = CASE
             WHEN profiles.verified = 0 OR excluded.verified = 1 THEN excluded.username
             ELSE profiles.username END,
             verified = MAX(profiles.verified, excluded.verified), updated_at = excluded.updated_at""",
        (uuid, username, int(verified), now, now),
    )


def _skin_path(settings: Settings, uuid: str) -> Path:
    return settings.skins_dir / f"{uuid}.png"


def _latest_mod(conn, mc_version: str, loader: str, public_url: str) -> dict[str, Any] | None:
    row = conn.execute(
        """SELECT * FROM mod_versions WHERE mc_version = ? AND loader = ?
           ORDER BY id DESC LIMIT 1""",
        (mc_version, loader),
    ).fetchone()
    if not row:
        return None
    return {
        "version": row["version"],
        "mc_version": row["mc_version"],
        "loader": row["loader"],
        "filename": row["filename"],
        "sha256": row["sha256"],
        "size": row["size"],
        "notes": row["notes"],
        "url": f"{public_url}/api/v1/mod/download/{row['filename']}",
        "published_at": row["created_at"],
    }


def create_app(settings: Settings | None = None) -> FastAPI:
    if settings is None:
        settings = load_settings()
    _configure_logging(settings.log_level)

    @asynccontextmanager
    async def lifespan(app: FastAPI):
        settings.data_dir.mkdir(parents=True, exist_ok=True)
        settings.skins_dir.mkdir(parents=True, exist_ok=True)
        settings.mods_dir.mkdir(parents=True, exist_ok=True)
        db.init(settings.db_path)
        app.state.settings = settings
        app.state.limiter = RateLimiter(settings.rate_limit_per_minute)
        app.state.read_limiter = RateLimiter(settings.rate_limit_per_minute * 5)
        app.state.started = time.time()
        LOG.info("vanta api ready", extra={"path": str(settings.data_dir)})
        yield

    app = FastAPI(title="Vanta API", version=catalog.SERVER_VERSION, docs_url=None, redoc_url=None, lifespan=lifespan)

    # The static site (getvanta.xyz) shows live API health from the browser.
    # Launchers are native apps and ignore CORS; only the site origin (and
    # localhost for site development) may read responses from a browser.
    app.add_middleware(
        CORSMiddleware,
        allow_origins=["https://getvanta.xyz"],
        allow_origin_regex=r"^https?://(localhost|127\.0\.0\.1)(:\d+)?$",
        allow_methods=["GET"],
        allow_headers=[],
        max_age=3600,
    )

    @app.middleware("http")
    async def request_log(request: Request, call_next):
        start = time.perf_counter()
        ip = request.headers.get("x-forwarded-for", "").split(",")[0].strip()
        if not ip:
            ip = request.client.host if request.client else "unknown"
        limiter = request.app.state.read_limiter if request.method in ("GET", "HEAD") else request.app.state.limiter
        if not limiter.allow(ip):
            return JSONResponse({"detail": "rate limit exceeded"}, status_code=429)
        response = await call_next(request)
        ms = round((time.perf_counter() - start) * 1000, 1)
        response.headers["x-content-type-options"] = "nosniff"
        response.headers["referrer-policy"] = "no-referrer"
        LOG.info(
            "request",
            extra={"method": request.method, "path": request.url.path, "status": response.status_code, "ms": ms, "ip": ip},
        )
        return response

    @app.exception_handler(ValueError)
    async def value_error(_: Request, exc: ValueError):
        return JSONResponse({"detail": str(exc)}, status_code=422)

    @app.get("/health")
    def health(request: Request):
        try:
            with db.session(settings.db_path) as conn:
                conn.execute("SELECT 1").fetchone()
        except Exception as exc:  # pragma: no cover - only on a broken volume
            LOG.error("health check failed", exc_info=exc)
            raise HTTPException(status_code=503, detail="database unavailable") from exc
        return {
            "status": "ok",
            "version": catalog.SERVER_VERSION,
            "api": catalog.API_VERSION,
            "uptime_seconds": int(time.time() - request.app.state.started),
        }

    @app.get("/api/v1/client/version")
    def client_version():
        return {
            "api": catalog.API_VERSION,
            "server": catalog.SERVER_VERSION,
            "minecraft": ["26.3"],
            "loaders": sorted(catalog.SUPPORTED_LOADERS),
        }

    @app.get("/api/v1/cosmetics")
    def cosmetics():
        return {"badges": catalog.BADGES, "brandings": catalog.BRANDINGS, "capes": catalog.CAPES}

    @app.post("/api/v1/auth/device")
    def auth_device(body: DeviceAuth, request: Request):
        uuid = normalize_uuid(body.uuid)
        username = normalize_username(body.username)
        with db.session(settings.db_path) as conn:
            _upsert_profile(conn, uuid, username, verified=False)
        token = issue_token(settings.secret, uuid, "device", settings.token_ttl_days)
        LOG.info("device token issued", extra={"path": token_fingerprint(token)})
        return {"token": token, "uuid": uuid, "verified": False, "expires_in": settings.token_ttl_days * 86400}

    @app.post("/api/v1/auth/minecraft")
    async def auth_minecraft(body: MinecraftAuth):
        try:
            async with httpx.AsyncClient(timeout=15) as client:
                res = await client.get(
                    MOJANG_PROFILE_URL,
                    headers={"Authorization": f"Bearer {body.access_token}", "Accept": "application/json"},
                )
        except httpx.HTTPError as exc:
            raise HTTPException(status_code=502, detail="could not reach Mojang") from exc
        if res.status_code != 200:
            raise HTTPException(status_code=401, detail="Minecraft token was rejected")
        try:
            profile = res.json()
            uuid = normalize_uuid(profile["id"])
            username = normalize_username(profile["name"])
        except (KeyError, ValueError) as exc:
            raise HTTPException(status_code=502, detail="unexpected Mojang response") from exc
        with db.session(settings.db_path) as conn:
            _upsert_profile(conn, uuid, username, verified=True)
        token = issue_token(settings.secret, uuid, "minecraft", settings.token_ttl_days)
        return {"token": token, "uuid": uuid, "username": username, "verified": True, "expires_in": settings.token_ttl_days * 86400}

    @app.get("/api/v1/profile/{uuid}")
    def get_profile(uuid: str, request: Request):
        uuid = normalize_uuid(uuid)
        with db.session(settings.db_path) as conn:
            row = _profile(conn, uuid)
            if not row:
                raise HTTPException(status_code=404, detail="profile not found")
            return _profile_json(conn, row, _public_url(request))

    @app.put("/api/v1/profile/{uuid}")
    def put_profile(uuid: str, body: ProfileUpdate, request: Request, payload: dict[str, Any] = Depends(_auth)):
        uuid = _owned_uuid(payload, uuid)
        username = normalize_username(body.username)
        if body.model not in MODELS:
            raise ValueError("model must be classic or slim")
        if body.badge is not None and body.badge not in catalog.ASSIGNABLE_BADGES:
            raise ValueError("unknown badge")
        if body.branding is not None and body.branding not in catalog.BRANDING_IDS:
            raise ValueError("unknown branding")
        for field, limit in (("client_version", 32), ("mc_version", 32), ("loader", 16)):
            value = getattr(body, field)
            if value is not None and len(value) > limit:
                raise ValueError(f"{field} is too long")
        with db.session(settings.db_path) as conn:
            _upsert_profile(conn, uuid, username, verified=payload.get("kind") == "minecraft")
            conn.execute(
                """UPDATE profiles SET client_version = ?, mc_version = ?, loader = ?,
                   model = ?, badge = ?, branding = ?, updated_at = ? WHERE uuid = ?""",
                (
                    body.client_version,
                    body.mc_version,
                    body.loader,
                    body.model,
                    body.badge,
                    body.branding,
                    utcnow(),
                    uuid,
                ),
            )
            row = _profile(conn, uuid)
            return _profile_json(conn, row, _public_url(request))

    @app.post("/api/v1/skins/upload")
    async def upload_skin(
        request: Request,
        uuid: str = Form(...),
        model: str = Form("classic"),
        file: UploadFile = File(...),
        payload: dict[str, Any] = Depends(_auth),
    ):
        uuid = _owned_uuid(payload, uuid)
        if model not in MODELS:
            raise ValueError("model must be classic or slim")
        data = await file.read(settings.max_skin_bytes + 1)
        width, height = validate_skin(data, settings.max_skin_bytes)
        digest = hashlib.sha256(data).hexdigest()
        with db.session(settings.db_path) as conn:
            if not _profile(conn, uuid):
                raise HTTPException(status_code=404, detail="profile not found")
            target = _skin_path(settings, uuid)
            tmp = target.with_suffix(".png.part")
            tmp.write_bytes(data)
            os.replace(tmp, target)
            conn.execute(
                """INSERT INTO skins (uuid, sha256, width, height, size, model, updated_at)
                   VALUES (?, ?, ?, ?, ?, ?, ?)
                   ON CONFLICT(uuid) DO UPDATE SET sha256 = excluded.sha256, width = excluded.width,
                     height = excluded.height, size = excluded.size, model = excluded.model,
                     updated_at = excluded.updated_at""",
                (uuid, digest, width, height, len(data), model, utcnow()),
            )
            conn.execute("UPDATE profiles SET model = ?, updated_at = ? WHERE uuid = ?", (model, utcnow(), uuid))
            return {
                "uuid": uuid,
                "sha256": digest,
                "width": width,
                "height": height,
                "model": model,
                **_skin_meta(conn, uuid, _public_url(request)),
            }

    @app.get("/api/v1/skins/{uuid}")
    def get_skin(uuid: str, request: Request):
        uuid = normalize_uuid(uuid)
        with db.session(settings.db_path) as conn:
            row = conn.execute("SELECT sha256 FROM skins WHERE uuid = ?", (uuid,)).fetchone()
        if not row:
            raise HTTPException(status_code=404, detail="skin not found")
        etag = f'"{row["sha256"]}"'
        if request.headers.get("if-none-match") == etag:
            return Response(status_code=304, headers={"etag": etag})
        path = _skin_path(settings, uuid)
        if not path.is_file():
            raise HTTPException(status_code=404, detail="skin not found")
        return Response(
            content=path.read_bytes(),
            media_type="image/png",
            headers={"etag": etag, "cache-control": "public, max-age=300", "x-content-type-options": "nosniff"},
        )

    @app.delete("/api/v1/skins/{uuid}")
    def delete_skin(uuid: str, payload: dict[str, Any] = Depends(_auth)):
        uuid = _owned_uuid(payload, uuid)
        with db.session(settings.db_path) as conn:
            conn.execute("DELETE FROM skins WHERE uuid = ?", (uuid,))
        _skin_path(settings, uuid).unlink(missing_ok=True)
        return {"deleted": True}

    @app.post("/api/v1/clients/heartbeat")
    def heartbeat(body: Heartbeat):
        uuid = normalize_uuid(body.uuid)
        username = normalize_username(body.username)
        now = utcnow()
        with db.session(settings.db_path) as conn:
            conn.execute(
                """INSERT INTO clients (uuid, username, client_version, mc_version, loader, first_seen, last_seen)
                   VALUES (?, ?, ?, ?, ?, ?, ?)
                   ON CONFLICT(uuid) DO UPDATE SET username = excluded.username,
                     client_version = excluded.client_version, mc_version = excluded.mc_version,
                     loader = excluded.loader, last_seen = excluded.last_seen""",
                (uuid, username, body.client_version, body.mc_version, body.loader, now, now),
            )
            cutoff = (datetime.now(timezone.utc) - timedelta(days=30)).replace(microsecond=0).isoformat()
            conn.execute("DELETE FROM clients WHERE last_seen < ?", (cutoff,))
            row = _profile(conn, uuid)
        return {"ok": True, "badge": row["badge"] if row else None}

    @app.get("/api/v1/clients")
    def clients(uuids: str = ""):
        wanted = []
        for raw in uuids.split(",")[:100]:
            raw = raw.strip()
            if not raw:
                continue
            try:
                wanted.append(normalize_uuid(raw))
            except ValueError:
                continue
        if not wanted:
            return {"clients": []}
        marks = ",".join("?" * len(wanted))
        with db.session(settings.db_path) as conn:
            rows = conn.execute(
                f"""SELECT c.uuid, c.username, c.client_version, c.last_seen, p.badge, p.model, p.verified
                    FROM clients c LEFT JOIN profiles p ON p.uuid = c.uuid
                    WHERE c.uuid IN ({marks})""",
                wanted,
            ).fetchall()
        return {"clients": [dict(r) for r in rows]}

    @app.get("/api/v1/mod/latest")
    def mod_latest(request: Request, mc: str, loader: str = "fabric"):
        loader = loader.lower()
        if loader not in catalog.SUPPORTED_LOADERS:
            raise HTTPException(status_code=400, detail="unsupported loader")
        with db.session(settings.db_path) as conn:
            mod = _latest_mod(conn, mc, loader, _public_url(request))
        if not mod:
            raise HTTPException(status_code=404, detail="no build for this version")
        return mod

    @app.get("/api/v1/mod/download/{filename}")
    def mod_download(filename: str):
        if not MOD_FILE_RE.fullmatch(filename):
            raise HTTPException(status_code=404, detail="not found")
        path = settings.mods_dir / filename
        if not path.is_file():
            raise HTTPException(status_code=404, detail="not found")
        return Response(content=path.read_bytes(), media_type="application/java-archive", headers={"x-content-type-options": "nosniff"})

    @app.post("/api/v1/admin/mods")
    async def publish_mod(
        request: Request,
        mc_version: str = Form(...),
        loader: str = Form(...),
        version: str = Form(...),
        notes: str = Form(""),
        file: UploadFile = File(...),
        _: None = Depends(_require_admin),
    ):
        if loader not in catalog.SUPPORTED_LOADERS:
            raise ValueError("unsupported loader")
        filename = Path(file.filename or "").name
        if not MOD_FILE_RE.fullmatch(filename) or not filename.endswith(".jar"):
            raise ValueError("invalid jar filename")
        data = await file.read(16 * 1024 * 1024 + 1)
        if len(data) > 16 * 1024 * 1024:
            raise ValueError("jar is too large")
        if len(data) < 4 or data[:2] != b"PK":
            raise ValueError("not a jar file")
        (settings.mods_dir / filename).write_bytes(data)
        digest = hashlib.sha256(data).hexdigest()
        with db.session(settings.db_path) as conn:
            conn.execute(
                """INSERT INTO mod_versions (mc_version, loader, version, filename, sha256, size, notes, created_at)
                   VALUES (?, ?, ?, ?, ?, ?, ?, ?)
                   ON CONFLICT(filename) DO UPDATE SET mc_version = excluded.mc_version,
                     loader = excluded.loader, version = excluded.version, sha256 = excluded.sha256,
                     size = excluded.size, notes = excluded.notes, created_at = excluded.created_at""",
                (mc_version, loader, version, filename, digest, len(data), notes, utcnow()),
            )
            old = conn.execute(
                "SELECT filename FROM mod_versions WHERE mc_version = ? AND loader = ? AND filename != ?",
                (mc_version, loader, filename),
            ).fetchall()
            conn.execute(
                "DELETE FROM mod_versions WHERE mc_version = ? AND loader = ? AND filename != ?",
                (mc_version, loader, filename),
            )
        for row in old:
            (settings.mods_dir / row["filename"]).unlink(missing_ok=True)
        LOG.info("mod published", extra={"path": filename})
        return {"filename": filename, "sha256": digest, "size": len(data)}

    return app


app = create_app()
