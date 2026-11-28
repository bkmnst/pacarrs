#!/usr/bin/env python3
"""Build the app icon set from a 16x16 RGBA source PNG (stdlib only).

Usage: tools/dev/make-icons.py crates/pacman-arrangement/assets/icon
Reads icon-16.png in that directory and writes nearest-neighbour scaled
PNGs, a Windows .ico and a macOS .icns next to it.
"""
import struct, sys, zlib
from pathlib import Path

def read_png(path):
    d = path.read_bytes(); i = 8; idat = b''
    while i < len(d):
        n, t = struct.unpack('>I4s', d[i:i + 8]); c = d[i + 8:i + 8 + n]
        if t == b'IHDR': w, h, bd, ct = struct.unpack('>IIBB', c[:10])
        if t == b'IDAT': idat += c
        i += 12 + n
    assert bd == 8 and ct == 6, 'expected 8-bit RGBA'
    raw = zlib.decompress(idat); stride = w * 4; rows = []; prev = bytearray(stride); p = 0
    for _ in range(h):
        f = raw[p]; line = bytearray(raw[p + 1:p + 1 + stride]); p += 1 + stride
        for x in range(stride):
            a = line[x - 4] if x >= 4 else 0; b = prev[x]; c = prev[x - 4] if x >= 4 else 0
            if f == 1: line[x] = (line[x] + a) & 255
            elif f == 2: line[x] = (line[x] + b) & 255
            elif f == 3: line[x] = (line[x] + (a + b) // 2) & 255
            elif f == 4:
                pa, pb, pc = abs(b - c), abs(a - c), abs(a + b - 2 * c)
                line[x] = (line[x] + (a if pa <= pb and pa <= pc else b if pb <= pc else c)) & 255
        rows.append(bytes(line)); prev = line
    return w, h, rows

def png_bytes(w, h, rows):
    chunk = lambda t, c: struct.pack('>I', len(c)) + t + c + struct.pack('>I', zlib.crc32(t + c))
    raw = b''.join(b'\0' + r for r in rows)
    return (b'\x89PNG\r\n\x1a\n' + chunk(b'IHDR', struct.pack('>IIBBBBB', w, h, 8, 6, 0, 0, 0))
            + chunk(b'IDAT', zlib.compress(raw, 9)) + chunk(b'IEND', b''))

def scaled(rows, w, k):
    out = []
    for r in rows:
        line = b''.join(r[x * 4:x * 4 + 4] * k for x in range(w))
        out += [line] * k
    return out

def main(directory):
    d = Path(directory)
    w, h, rows = read_png(d / 'icon-16.png')
    assert (w, h) == (16, 16)
    sizes = {}
    for size in (16, 32, 48, 64, 128, 256, 512):
        data = png_bytes(size, size, scaled(rows, w, size // 16))
        sizes[size] = data
        if size != 16:
            (d / f'icon-{size}.png').write_bytes(data)
    # ICO with PNG-compressed entries (Windows Vista and later).
    ico_sizes = (16, 32, 48, 64, 256)
    header = struct.pack('<HHH', 0, 1, len(ico_sizes)); entries = b''; blobs = b''
    offset = 6 + 16 * len(ico_sizes)
    for s in ico_sizes:
        blob = sizes[s]
        entries += struct.pack('<BBBBHHII', s % 256, s % 256, 0, 0, 1, 32, len(blob), offset + len(blobs))
        blobs += blob
    (d / 'pacman-arrangement.ico').write_bytes(header + entries + blobs)
    # ICNS with PNG entries.
    body = b''.join(t + struct.pack('>I', 8 + len(sizes[s])) + sizes[s]
                    for t, s in ((b'icp4', 16), (b'icp5', 32), (b'icp6', 64),
                                 (b'ic07', 128), (b'ic08', 256), (b'ic09', 512)))
    (d / 'pacman-arrangement.icns').write_bytes(b'icns' + struct.pack('>I', 8 + len(body)) + body)

if __name__ == '__main__':
    main(sys.argv[1])
