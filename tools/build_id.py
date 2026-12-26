#!/usr/bin/env python3
"""Assign a repeatable build ID to our freshly linked, unsigned arm64 app."""
import hashlib
from pathlib import Path
import struct
import sys
import uuid


def build_id(stage):
    # The linker's LC_UUID can reflect temporary inputs removed by strip.
    # Derive a UUIDv8 from the final linked bytes before the first code signature.
    root = Path(__file__).resolve().parents[1]
    if stage.parent != root / 'target' or not stage.name.startswith('stage.'):
        raise ValueError("Expected an application staging directory")
    executable = stage / 'Milktown 2.app/Contents/MacOS/milktown2'
    if executable.resolve() != executable:
        raise ValueError("Invalid executable location")
    data = bytearray(executable.read_bytes())
    magic, cpu, _, kind, count, size, _, _ = struct.unpack_from('<8I', data)
    if (magic, cpu, kind) != (0xfeedfacf, 0x100000c, 2):
        raise ValueError("The release must be an arm64 Mach-O executable")
    identifier = None
    offset = 32
    for _ in range(count):
        cmd, length = struct.unpack_from('<II', data, offset)
        if length < 8 or offset + length > 32 + size:
            raise ValueError("Invalid load command")
        if cmd == 0x1d:
            raise ValueError("Build IDs must be set before signing")
        if cmd == 0x1b:
            if identifier is not None or length != 24:
                raise ValueError("Unexpected LC_UUID")
            identifier = offset + 8
        offset += length
    if identifier is None or offset != 32 + size:
        raise ValueError("Missing build ID")
    data[identifier:identifier + 16] = bytes(16)
    value = bytearray(hashlib.sha256(data).digest()[:16])
    value[6] = 0x80 | (value[6] & 0x0f)
    value[8] = 0x80 | (value[8] & 0x3f)
    with executable.open('r+b') as output:
        output.seek(identifier)
        output.write(value)
    print(f'Build ID {uuid.UUID(bytes=bytes(value))}')


if __name__ == '__main__':
    build_id(Path(sys.argv[1]).resolve())

