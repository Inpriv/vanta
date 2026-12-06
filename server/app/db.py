"""SQLite storage. One connection per request, WAL, foreign keys on."""

from __future__ import annotations

import sqlite3
from contextlib import contextmanager
from pathlib import Path
from typing import Iterator

SCHEMA = """
CREATE TABLE IF NOT EXISTS profiles (
    uuid          TEXT PRIMARY KEY,
    username      TEXT NOT NULL,
    client_version TEXT,
    mc_version    TEXT,
    loader        TEXT,
    model         TEXT NOT NULL DEFAULT 'classic',
    badge         TEXT,
    branding      TEXT,
    verified      INTEGER NOT NULL DEFAULT 0,
    created_at    TEXT NOT NULL,
    updated_at    TEXT NOT NULL
);

CREATE TABLE IF NOT EXISTS skins (
    uuid       TEXT PRIMARY KEY REFERENCES profiles(uuid) ON DELETE CASCADE,
    sha256     TEXT NOT NULL,
    width      INTEGER NOT NULL,
    height     INTEGER NOT NULL,
    size       INTEGER NOT NULL,
    model      TEXT NOT NULL,
    updated_at TEXT NOT NULL
);

CREATE TABLE IF NOT EXISTS clients (
    uuid           TEXT PRIMARY KEY,
    username       TEXT NOT NULL,
    client_version TEXT,
    mc_version     TEXT,
    loader         TEXT,
    first_seen     TEXT NOT NULL,
    last_seen      TEXT NOT NULL
);

CREATE TABLE IF NOT EXISTS mod_versions (
    id         INTEGER PRIMARY KEY AUTOINCREMENT,
    mc_version TEXT NOT NULL,
    loader     TEXT NOT NULL,
    version    TEXT NOT NULL,
    filename   TEXT NOT NULL UNIQUE,
    sha256     TEXT NOT NULL,
    size       INTEGER NOT NULL,
    notes      TEXT,
    created_at TEXT NOT NULL
);

CREATE INDEX IF NOT EXISTS idx_mod_lookup ON mod_versions (mc_version, loader, id DESC);
CREATE INDEX IF NOT EXISTS idx_clients_seen ON clients (last_seen DESC);
"""


def connect(path: Path) -> sqlite3.Connection:
    path.parent.mkdir(parents=True, exist_ok=True)
    conn = sqlite3.connect(path, timeout=10, check_same_thread=False)
    conn.row_factory = sqlite3.Row
    conn.execute("PRAGMA journal_mode=WAL")
    conn.execute("PRAGMA foreign_keys=ON")
    conn.execute("PRAGMA busy_timeout=5000")
    return conn


def init(path: Path) -> None:
    with connect(path) as conn:
        conn.executescript(SCHEMA)


@contextmanager
def session(path: Path) -> Iterator[sqlite3.Connection]:
    conn = connect(path)
    try:
        yield conn
        conn.commit()
    except Exception:
        conn.rollback()
        raise
    finally:
        conn.close()
