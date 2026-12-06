"""Small operations CLI: python -m app.manage publish-mod <file> ..."""

from __future__ import annotations

import argparse
import hashlib
import shutil
from datetime import datetime, timezone
from pathlib import Path

from . import db
from .config import load as load_settings


def utcnow() -> str:
    return datetime.now(timezone.utc).replace(microsecond=0).isoformat()


def publish_mod(args: argparse.Namespace) -> None:
    settings = load_settings()
    source = Path(args.file)
    if not source.is_file() or not source.name.endswith(".jar"):
        raise SystemExit("expected a .jar file")
    settings.mods_dir.mkdir(parents=True, exist_ok=True)
    target = settings.mods_dir / source.name
    shutil.copyfile(source, target)
    digest = hashlib.sha256(target.read_bytes()).hexdigest()
    with db.session(settings.db_path) as conn:
        conn.execute(
            """INSERT INTO mod_versions (mc_version, loader, version, filename, sha256, size, notes, created_at)
               VALUES (?, ?, ?, ?, ?, ?, ?, ?)
               ON CONFLICT(filename) DO UPDATE SET mc_version = excluded.mc_version,
                 loader = excluded.loader, version = excluded.version, sha256 = excluded.sha256,
                 size = excluded.size, notes = excluded.notes, created_at = excluded.created_at""",
            (args.mc, args.loader, args.version, source.name, digest, target.stat().st_size, args.notes, utcnow()),
        )
        old = conn.execute(
            "SELECT filename FROM mod_versions WHERE mc_version = ? AND loader = ? AND filename != ?",
            (args.mc, args.loader, source.name),
        ).fetchall()
        conn.execute(
            "DELETE FROM mod_versions WHERE mc_version = ? AND loader = ? AND filename != ?",
            (args.mc, args.loader, source.name),
        )
    for row in old:
        (settings.mods_dir / row["filename"]).unlink(missing_ok=True)
    print(f"{source.name} {digest}")


def main() -> None:
    parser = argparse.ArgumentParser(prog="vanta-manage")
    sub = parser.add_subparsers(dest="command", required=True)
    mod = sub.add_parser("publish-mod")
    mod.add_argument("file")
    mod.add_argument("--mc", required=True)
    mod.add_argument("--loader", default="fabric")
    mod.add_argument("--version", required=True)
    mod.add_argument("--notes", default="")
    mod.set_defaults(run=publish_mod)
    args = parser.parse_args()
    args.run(args)


if __name__ == "__main__":
    main()
