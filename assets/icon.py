"""Genera el icono de Vektor: `python assets/icon.py`. Solo usa la biblioteca estándar.

Una V de trazo con sus nodos, como un trazado vectorial, dentro de las esquinas de un encuadre.
"""
import math
import struct
import zlib
from pathlib import Path

OUT = Path(__file__).parent
SIZES = [16, 20, 24, 32, 40, 48, 64, 128, 256]


def segment(px, py, a, b):
    (ax, ay), (bx, by) = a, b
    dx, dy = bx - ax, by - ay
    t = max(0.0, min(1.0, ((px - ax) * dx + (py - ay) * dy) / (dx * dx + dy * dy)))
    return math.hypot(px - ax - t * dx, py - ay - t * dy)


def rounded(px, py, x0, y0, x1, y1, r):
    qx = abs(px - (x0 + x1) / 2) - (x1 - x0) / 2 + r
    qy = abs(py - (y0 + y1) / 2) - (y1 - y0) / 2 + r
    return math.hypot(max(qx, 0), max(qy, 0)) + min(max(qx, qy), 0) - r


def mix(a, b, t):
    return tuple(x + (y - x) * t for x, y in zip(a, b))


def render(n):
    """Píxeles RGBA de n×n, en un lienzo de 0 a 1, con bordes suavizados por distancia."""
    small = n <= 24
    stroke = 0.085 if small else 0.062
    top, left, right = (0.27, 0.24, 0.76) if small else (0.31, 0.29, 0.71)
    tip = (0.5, 0.76 if small else 0.71)
    a, b = (left, top), (right, top)
    out = bytearray()
    for j in range(n):
        for i in range(n):
            x, y = (i + 0.5) / n, (j + 0.5) / n
            cover = lambda d: max(0.0, min(1.0, 0.5 - d * n))
            color = mix((30, 34, 46), (14, 16, 23), y)
            alpha = cover(rounded(x, y, 0.02, 0.02, 0.98, 0.98, 0.22))

            def paint(rgb, c):
                nonlocal color
                color = mix(color, rgb, c)

            if not small:
                # Esquinas del encuadre de captura.
                u, v = min(x, 1 - x), min(y, 1 - y)
                d = min(segment(u, v, (0.14, 0.17), (0.14, 0.25)), segment(u, v, (0.17, 0.14), (0.25, 0.14)))
                d = min(d, abs(math.hypot(u - 0.17, v - 0.17) - 0.03) if u < 0.17 and v < 0.17 else 1)
                paint((104, 116, 145), cover(d - 0.013))
            blue = mix((64, 156, 255), (10, 110, 255), y)
            cyan = mix((94, 234, 212), (34, 190, 240), y)
            paint(cyan, cover(segment(x, y, b, tip) - stroke))
            paint(blue, cover(segment(x, y, a, tip) - stroke))
            if n >= 40:
                for cx, cy in (a, b, tip):
                    paint((255, 255, 255), cover(rounded(x, y, cx - 0.062, cy - 0.062, cx + 0.062, cy + 0.062, 0.018)))
                    paint((18, 21, 30), cover(rounded(x, y, cx - 0.03, cy - 0.03, cx + 0.03, cy + 0.03, 0.008)))
            out += bytes(round(c) for c in color) + bytes([round(alpha * 255)])
    return bytes(out)


def png(n, rgba):
    chunk = lambda kind, data: struct.pack(">I", len(data)) + kind + data + struct.pack(">I", zlib.crc32(kind + data))
    rows = b"".join(b"\0" + rgba[y * n * 4:(y + 1) * n * 4] for y in range(n))
    return (b"\x89PNG\r\n\x1a\n" + chunk(b"IHDR", struct.pack(">IIBBBBB", n, n, 8, 6, 0, 0, 0))
            + chunk(b"IDAT", zlib.compress(rows, 9)) + chunk(b"IEND", b""))


def dib(n, rgba):
    """Mapa de bits de icono: BGRA de abajo arriba y una máscara vacía."""
    head = struct.pack("<IiiHHIIiiII", 40, n, n * 2, 1, 32, 0, 0, 0, 0, 0, 0)
    rows = []
    for y in reversed(range(n)):
        row = bytearray(rgba[y * n * 4:(y + 1) * n * 4])
        row[0::4], row[2::4] = row[2::4], row[0::4]
        rows.append(bytes(row))
    return head + b"".join(rows) + bytes((n + 31) // 32 * 4 * n)


images = {n: render(n) for n in SIZES}
blobs = [png(n, images[n]) if n == 256 else dib(n, images[n]) for n in SIZES]
offset = 6 + 16 * len(SIZES)
ico = struct.pack("<HHH", 0, 1, len(SIZES))
for n, blob in zip(SIZES, blobs):
    ico += struct.pack("<BBBBHHII", n % 256, n % 256, 0, 0, 1, 32, len(blob), offset)
    offset += len(blob)
(OUT / "vektor.ico").write_bytes(ico + b"".join(blobs))
for n in (16, 24, 32, 256):
    (OUT / f"vektor-{n}.png").write_bytes(png(n, images[n]))
