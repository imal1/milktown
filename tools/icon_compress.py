#!/usr/bin/env python3
"""Recompress the PNG streams of a freshly generated icon, preserving every pixel."""
from pathlib import Path
import struct
import sys
import zlib


def chunk(tag, data):
    return struct.pack(">I", len(data)) + tag + data + struct.pack(">I", zlib.crc32(tag + data))


def compress_png(png):
    signature = b"\x89PNG\r\n\x1a\n"
    if not png.startswith(signature):
        raise ValueError("Unexpected non-PNG icon")
    out = bytearray(signature)
    data = bytearray()
    pos = len(signature)
    while pos < len(png):
        size, tag = struct.unpack_from(">I4s", png, pos)
        end = pos + size + 12
        payload = png[pos + 8:end - 4]
        if png[pos:end] != chunk(tag, payload):
            raise ValueError("Corrupt PNG chunk")
        if tag == b"IDAT":
            data.extend(payload)
        else:
            if data:
                pixels = zlib.decompress(data)
                stream = zlib.compress(pixels, level=9)
                if zlib.decompress(stream) != pixels:
                    raise ValueError("Lossless icon check failed")
                out.extend(chunk(b"IDAT", stream))
                data.clear()
            out.extend(png[pos:end])
        pos = end
    return out if len(out) < len(png) else png


def entry(name, data):
    return struct.pack(">4sI", name, len(data) + 8) + data


file = Path(sys.argv[1])
icon = file.read_bytes()
if struct.unpack_from(">4sI", icon) != (b"icns", len(icon)):
    raise ValueError("Unexpected ICNS header")
pos = 8
body = bytearray()
while pos < len(icon):
    tag, size = struct.unpack_from(">4sI", icon, pos)
    if size < 8 or pos + size > len(icon):
        raise ValueError("Invalid icon entry")
    body.extend(entry(tag, compress_png(icon[pos + 8:pos + size])))
    pos += size
file.write_bytes(entry(b"icns", body))

