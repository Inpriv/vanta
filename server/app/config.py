"""Runtime configuration, read once from the environment."""

from __future__ import annotations

import os
from dataclasses import dataclass
from pathlib import Path


@dataclass(frozen=True)
class Settings:
    data_dir: Path
    db_path: Path
    secret: str
    public_url: str
    admin_token: str
    max_skin_bytes: int
    token_ttl_days: int
    rate_limit_per_minute: int
    mods_dir: Path
    skins_dir: Path
    log_level: str


def _int(name: str, default: int) -> int:
    raw = os.environ.get(name, "")
    try:
        return int(raw)
    except ValueError:
        return default


def load() -> Settings:
    data_dir = Path(os.environ.get("VANTA_DATA_DIR", "/app/data"))
    secret = os.environ.get("VANTA_SECRET", "")
    if len(secret) < 32:
        raise RuntimeError("VANTA_SECRET must be set to at least 32 characters")
    return Settings(
        data_dir=data_dir,
        db_path=Path(os.environ.get("VANTA_DB", str(data_dir / "vanta.db"))),
        secret=secret,
        public_url=os.environ.get("VANTA_PUBLIC_URL", "https://api.getvanta.xyz").rstrip("/"),
        admin_token=os.environ.get("VANTA_ADMIN_TOKEN", ""),
        max_skin_bytes=_int("VANTA_MAX_SKIN_BYTES", 512 * 1024),
        token_ttl_days=_int("VANTA_TOKEN_TTL_DAYS", 30),
        rate_limit_per_minute=_int("VANTA_RATE_LIMIT", 240),
        mods_dir=data_dir / "mods",
        skins_dir=data_dir / "skins",
        log_level=os.environ.get("VANTA_LOG_LEVEL", "info"),
    )
