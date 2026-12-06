"""Cosmetic catalog and protocol constants.

Capes are listed in the response but intentionally empty: the wire format and
storage slots exist so the server does not need a breaking change when cape
rendering lands in the mod.
"""

from __future__ import annotations

API_VERSION = "1.0.0"
SERVER_VERSION = "1.0.0"
SUPPORTED_LOADERS = {"fabric", "quilt"}

BADGES = [
    {
        "id": "vanta",
        "name": "Vanta",
        "description": "Plays through the Vanta client.",
        "color": "#8b5cf6",
        "assignable": True,
    },
    {
        "id": "beta",
        "name": "Beta",
        "description": "Took part in the Vanta beta.",
        "color": "#f59e0b",
        "assignable": True,
    },
    {
        "id": "staff",
        "name": "Staff",
        "description": "Vanta team member.",
        "color": "#22c55e",
        "assignable": False,
    },
    {
        "id": "developer",
        "name": "Developer",
        "description": "Contributed code to Vanta.",
        "color": "#38bdf8",
        "assignable": False,
    },
]

BRANDINGS = [
    {"id": "none", "name": "None", "description": "No extra branding."},
    {"id": "pixel", "name": "Pixel", "description": "Pixel-art name plate."},
    {"id": "minimal", "name": "Minimal", "description": "Plain name with the badge colour."},
]

CAPES: list[dict] = []

ASSIGNABLE_BADGES = {b["id"] for b in BADGES if b["assignable"]}
BRANDING_IDS = {b["id"] for b in BRANDINGS}
