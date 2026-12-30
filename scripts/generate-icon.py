"""Generate multi-size Windows app.ico and raw 64x64 RGBA window icon for PulseClicker."""
import math
import struct
import zlib
from pathlib import Path


def _point_in_poly(x, y, poly):
    inside = False
    n = len(poly)
    for i in range(n):
        x1, y1 = poly[i]
        x2, y2 = poly[(i + 1) % n]
        if (y1 > y) != (y2 > y):
            x_int = x1 + (y - y1) * (x2 - x1) / (y2 - y1)
            if x < x_int:
                inside = not inside
    return inside


def _dist_seg(px, py, x1, y1, x2, y2):
    dx, dy = x2 - x1, y2 - y1
    l2 = dx * dx + dy * dy
    if l2 == 0:
        return math.hypot(px - x1, py - y1)
    t = max(0.0, min(1.0, ((px - x1) * dx + (py - y1) * dy) / l2))
    return math.hypot(px - (x1 + t * dx), py - (y1 + t * dy))


def _dist_poly_edge(px, py, poly):
    return min(
        _dist_seg(
            px,
            py,
            poly[i][0],
            poly[i][1],
            poly[(i + 1) % len(poly)][0],
            poly[(i + 1) % len(poly)][1],
        )
        for i in range(len(poly))
    )


def _rounded_rect_sdf(x, y, half, radius):
    qx = abs(x - 0.5) - (half - radius)
    qy = abs(y - 0.5) - (half - radius)
    return math.hypot(max(qx, 0.0), max(qy, 0.0)) + min(max(qx, qy), 0.0) - radius


def render_rgba(size):
    cursor = [
        (0.30, 0.20),
        (0.30, 0.74),
        (0.44, 0.61),
        (0.55, 0.82),
        (0.64, 0.78),
        (0.53, 0.57),
        (0.71, 0.56),
    ]
    tip_x, tip_y = 0.30, 0.20
    ss = 4 if size <= 64 else 2
    inv_ss2 = 1.0 / (ss * ss)
    pixels = bytearray(size * size * 4)

    for py in range(size):
        for px in range(size):
            r_acc = g_acc = b_acc = a_acc = 0.0
            for sy in range(ss):
                y = (py + (sy + 0.5) / ss) / size
                for sx in range(ss):
                    x = (px + (sx + 0.5) / ss) / size
                    sdf = _rounded_rect_sdf(x, y, 0.46, 0.19)
                    if sdf > 0.0:
                        continue
                    t = max(0.0, min(1.0, (y - 0.04) / 0.92))
                    r = 91.0 + (59.0 - 91.0) * t
                    g = 124.0 + (85.0 - 124.0) * t
                    b = 250.0 + (230.0 - 250.0) * t

                    d_tip = math.hypot(x - tip_x, y - tip_y)
                    ang = math.atan2(y - tip_y, x - tip_x)
                    if ang < -0.15 or ang > 2.35:
                        for ring_r, alpha_ring in ((0.125, 0.55), (0.205, 0.30)):
                            if abs(d_tip - ring_r) < 0.018:
                                r = r * (1 - alpha_ring) + 255.0 * alpha_ring
                                g = g * (1 - alpha_ring) + 255.0 * alpha_ring
                                b = b * (1 - alpha_ring) + 255.0 * alpha_ring

                    if _point_in_poly(x - 0.018, y - 0.025, cursor):
                        r *= 0.65
                        g *= 0.65
                        b *= 0.72

                    if _point_in_poly(x, y, cursor):
                        r, g, b = 255.0, 255.0, 255.0
                    elif _dist_poly_edge(x, y, cursor) < 0.012:
                        r, g, b = 34.0, 52.0, 148.0

                    r_acc += r
                    g_acc += g
                    b_acc += b
                    a_acc += 255.0

            idx = (py * size + px) * 4
            if a_acc > 0:
                scale = 255.0 / a_acc
                pixels[idx] = min(255, int(r_acc * scale + 0.5))
                pixels[idx + 1] = min(255, int(g_acc * scale + 0.5))
                pixels[idx + 2] = min(255, int(b_acc * scale + 0.5))
                pixels[idx + 3] = min(255, int(a_acc * inv_ss2 + 0.5))
    return bytes(pixels)


def encode_bmp_ico_entry(size, rgba):
    header = struct.pack(
        "<IIIHHIIIIII",
        40,
        size,
        size * 2,
        1,
        32,
        0,
        size * size * 4,
        0,
        0,
        0,
        0,
    )
    xor_rows = bytearray()
    for y in range(size - 1, -1, -1):
        row_start = y * size * 4
        for x in range(size):
            i = row_start + x * 4
            xor_rows.extend((rgba[i + 2], rgba[i + 1], rgba[i], rgba[i + 3]))
    and_stride = ((size + 31) // 32) * 4
    return header + bytes(xor_rows) + bytes(and_stride * size)


def encode_png(size, rgba):
    def chunk(tag, data):
        return (
            struct.pack(">I", len(data))
            + tag
            + data
            + struct.pack(">I", zlib.crc32(tag + data) & 0xFFFFFFFF)
        )

    raw = bytearray()
    for y in range(size):
        raw.append(0)
        raw.extend(rgba[y * size * 4 : (y + 1) * size * 4])
    ihdr = struct.pack(">IIBBBBB", size, size, 8, 6, 0, 0, 0)
    return (
        b"\x89PNG\r\n\x1a\n"
        + chunk(b"IHDR", ihdr)
        + chunk(b"IDAT", zlib.compress(bytes(raw), 9))
        + chunk(b"IEND", b"")
    )


def main():
    assets = Path(__file__).resolve().parent.parent / "assets"
    assets.mkdir(parents=True, exist_ok=True)
    sizes = [16, 24, 32, 48, 64, 256]
    entries = []
    rgba_64 = None
    for sz in sizes:
        rgba = render_rgba(sz)
        if sz == 64:
            rgba_64 = rgba
        data = encode_png(sz, rgba) if sz == 256 else encode_bmp_ico_entry(sz, rgba)
        entries.append((sz, data))

    out = bytearray(struct.pack("<HHH", 0, 1, len(entries)))
    offset = 6 + 16 * len(entries)
    for sz, data in entries:
        w = 0 if sz >= 256 else sz
        h = 0 if sz >= 256 else sz
        out.extend(struct.pack("<BBBBHHII", w, h, 0, 0, 1, 32, len(data), offset))
        offset += len(data)
    for _, data in entries:
        out.extend(data)

    ico_path = assets / "app.ico"
    rgba_path = assets / "app_icon_64.rgba"
    ico_path.write_bytes(out)
    rgba_path.write_bytes(rgba_64)
    print(f"Wrote {ico_path} ({ico_path.stat().st_size} bytes)")
    print(f"Wrote {rgba_path} ({rgba_path.stat().st_size} bytes)")


if __name__ == "__main__":
    main()
