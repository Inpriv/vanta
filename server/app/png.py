"""PNG validation for player skins.

Only the container is inspected: signature, chunk framing and checksums, IHDR
geometry, bit depth and colour type. The bytes are still served back verbatim,
so no image decoder runs on untrusted input.
"""

from __future__ import annotations

import struct
import zlib

PNG_SIGNATURE = b"\x89PNG\r\n\x1a\n"
ALLOWED_SIZES = {(64, 64), (64, 32)}
ALLOWED_DEPTHS = {8}
ALLOWED_COLOURS = {2, 3, 6}


class InvalidSkin(ValueError):
    pass


def validate_skin(data: bytes, max_bytes: int) -> tuple[int, int]:
    if not data:
        raise InvalidSkin("empty file")
    if len(data) > max_bytes:
        raise InvalidSkin(f"file is larger than {max_bytes // 1024} KiB")
    if len(data) < 33 or not data.startswith(PNG_SIGNATURE):
        raise InvalidSkin("not a PNG file")

    width = height = 0
    saw_header = False
    saw_data = False
    pos = len(PNG_SIGNATURE)
    while pos + 12 <= len(data):
        length = struct.unpack(">I", data[pos : pos + 4])[0]
        kind = data[pos + 4 : pos + 8]
        if length > 32 * 1024 * 1024:
            raise InvalidSkin("PNG chunk is unreasonably large")
        end = pos + 12 + length
        if end > len(data):
            raise InvalidSkin("truncated PNG")
        payload = data[pos + 8 : pos + 8 + length]
        expected = struct.unpack(">I", data[pos + 8 + length : end])[0]
        if zlib.crc32(kind + payload) & 0xFFFFFFFF != expected:
            raise InvalidSkin(f"corrupt {kind.decode('ascii', 'replace')} chunk")
        if kind == b"IHDR":
            if saw_header or length != 13:
                raise InvalidSkin("PNG has no valid IHDR chunk")
            saw_header = True
            width, height = struct.unpack(">II", payload[:8])
            depth, colour, compression, filtering, interlace = payload[8:13]
            if (width, height) not in ALLOWED_SIZES:
                raise InvalidSkin(f"unsupported skin size {width}x{height}; expected 64x64 or 64x32")
            if depth not in ALLOWED_DEPTHS:
                raise InvalidSkin(f"unsupported bit depth {depth}")
            if colour not in ALLOWED_COLOURS:
                raise InvalidSkin("unsupported colour type; save the skin as RGBA")
            if compression != 0 or filtering != 0 or interlace not in (0, 1):
                raise InvalidSkin("unsupported PNG compression or interlacing")
        elif kind == b"IDAT":
            saw_data = True
        elif kind == b"IEND":
            if not saw_header or not saw_data:
                raise InvalidSkin("PNG has no image data")
            if end != len(data):
                raise InvalidSkin("unexpected data after PNG end")
            return width, height
        pos = end

    raise InvalidSkin("truncated PNG")
