#!/usr/bin/env python3
"""Generate Connekt4 PWA PNG icons using pure Python 3 stdlib with 4x supersampled AA."""

import math
import os
import struct
import zlib

# Normalized 4x4 legal Connect 4 position with rising diagonal Red win:
# Row 0 (top) to Row 3 (bottom), Col 0 (left) to Col 3 (right)
# 'R' = Crimson Red, 'W' = Winning Crimson Red (with crisp highlight ring),
# 'Y' = Sunburst Yellow, None = empty recessed socket.
BOARD_GRID = [
    [None, None, None, "W"],
    [None, None, "W", "Y"],
    [None, "W", "Y", "Y"],
    ["W", "Y", "Y", "R"],
]

# Palette matching web/styles.css
COBALT_TOP = (0x24, 0x5A, 0xE3)       # #245AE3
COBALT_MID = (0x1B, 0x4F, 0xD8)       # #1B4FD8
COBALT_BOT = (0x12, 0x39, 0xA6)       # #1239A6
COBALT_RIM = (0x3D, 0x73, 0xF5)       # crisp top edge highlight
COBALT_SHADOW = (0x0D, 0x2B, 0x82)    # deep rim shadow

EMPTY_TOP = (0x0B, 0x22, 0x66)        # recessed empty hole top shadow
EMPTY_BOT = (0x16, 0x3B, 0x9C)        # recessed empty hole bottom

RED_TOP = (0xFF, 0x5A, 0x52)          # #FF5A52 specular top
RED_MID = (0xE5, 0x39, 0x35)          # #E53935 Crimson Red
RED_BOT = (0xB7, 0x1C, 0x1C)          # #B71C1C recessed shadow
RED_INNER = (0xCC, 0x27, 0x23)        # inner recessed ring face

YEL_TOP = (0xFF, 0xD5, 0x4F)          # specular top
YEL_MID = (0xF5, 0xB8, 0x00)          # #F5B800 Sunburst Yellow
YEL_BOT = (0xC4, 0x8B, 0x00)          # #C48B00 deep amber
YEL_INNER = (0xE0, 0xA3, 0x00)        # inner recessed ring face

WIN_GLOW = (0xFF, 0xFA, 0xD6)         # crisp warm-white diagonal highlight ring


def clamp(v, lo=0.0, hi=1.0):
    return lo if v < lo else (hi if v > hi else v)


def lerp(a, b, t):
    return a + (b - a) * t


def lerp_rgb(c1, c2, t):
    t = clamp(t)
    return (
        lerp(c1[0], c2[0], t),
        lerp(c1[1], c2[1], t),
        lerp(c1[2], c2[2], t),
    )


def blend_over(dst, src_rgb, alpha):
    a = clamp(alpha)
    return (
        dst[0] * (1.0 - a) + src_rgb[0] * a,
        dst[1] * (1.0 - a) + src_rgb[1] * a,
        dst[2] * (1.0 - a) + src_rgb[2] * a,
    )


def rounded_rect_sdf(x, y, cx, cy, half_w, half_h, radius):
    dx = abs(x - cx) - (half_w - radius)
    dy = abs(y - cy) - (half_h - radius)
    ox = dx if dx > 0.0 else 0.0
    oy = dy if dy > 0.0 else 0.0
    outside = math.hypot(ox, oy)
    inside = min(max(dx, dy), 0.0)
    return outside + inside - radius


def render_icon(size, *, full_bleed=False, grid_scale=0.72, corner_radius_ratio=0.22):
    """Render an RGBA pixel buffer (bytes) of size x size with 4x supersampled AA."""
    aa = 4
    sub_offsets = [(i + 0.5) / aa for i in range(aa)]
    px_step = 1.0 / size

    # Grid geometry centered at (0.5, 0.5)
    grid_span = grid_scale
    cell_step = grid_span / 4.0
    grid_left = 0.5 - grid_span * 0.5
    grid_top = 0.5 - grid_span * 0.5
    hole_r = cell_step * 0.395
    puck_r = hole_r * 0.96

    # Tile geometry for rounded icon
    tile_half = 0.475
    tile_radius = corner_radius_ratio * (tile_half * 2.0)

    # Precompute circle centers for the 16 grid cells
    cells = []
    for r in range(4):
        cy = grid_top + (r + 0.5) * cell_step
        for c in range(4):
            cx = grid_left + (c + 0.5) * cell_step
            cells.append((cx, cy, BOARD_GRID[r][c]))

    def sample_point(u, v):
        # Diagonal highlight coordinate (top-left -> bottom-right gradient)
        grad_t = clamp(0.15 * u + 0.85 * v)
        if grad_t < 0.5:
            board_rgb = lerp_rgb(COBALT_TOP, COBALT_MID, grad_t * 2.0)
        else:
            board_rgb = lerp_rgb(COBALT_MID, COBALT_BOT, (grad_t - 0.5) * 2.0)

        # Subtle diagonal sheen across board
        diag_dist = abs((u - 0.25) * 0.65 + (v - 0.25) * 0.65)
        sheen = max(0.0, 1.0 - diag_dist * 2.4) * 0.07
        board_rgb = blend_over(board_rgb, (255.0, 255.0, 255.0), sheen)

        if not full_bleed:
            d_tile = rounded_rect_sdf(u, v, 0.5, 0.5, tile_half, tile_half, tile_radius)
            if d_tile > 0.0:
                return (0.0, 0.0, 0.0, 0.0)
            # Smooth continuous inner bevel: bright top rim fading smoothly to deep bottom shadow
            rim_width = 0.022
            if d_tile > -rim_width:
                edge_t = 1.0 - (-d_tile / rim_width)
                rim_pos = clamp((v - 0.08) / 0.84)
                rim_rgb = lerp_rgb(COBALT_RIM, COBALT_SHADOW, rim_pos)
                rim_alpha = (0.34 + 0.14 * rim_pos) * (edge_t ** 1.3)
                board_rgb = blend_over(board_rgb, rim_rgb, rim_alpha)

        # Check if inside any grid hole/puck
        rgb = board_rgb
        for cx, cy, kind in cells:
            dx = u - cx
            dy = v - cy
            dist = math.hypot(dx, dy)
            if dist <= hole_r:
                # Socket bevel / shadow around the hole perimeter
                local_y = (dy / hole_r + 1.0) * 0.5
                if kind is None:
                    # Empty socket: dark recessed cobalt with smooth directional rim
                    hole_rgb = lerp_rgb(EMPTY_TOP, EMPTY_BOT, local_y)
                    if dist > hole_r * 0.86:
                        rim_t = (dist - hole_r * 0.86) / (hole_r * 0.14)
                        dir_t = clamp((dy / hole_r) * 0.5 + 0.5)
                        bevel_rgb = lerp_rgb(COBALT_SHADOW, COBALT_RIM, dir_t)
                        hole_rgb = blend_over(hole_rgb, bevel_rgb, 0.36 * rim_t)
                    return (hole_rgb[0], hole_rgb[1], hole_rgb[2], 255.0)

                # Puck inside socket
                if dist > puck_r:
                    # Tight dark socket gap between cobalt wall and puck
                    return (EMPTY_TOP[0], EMPTY_TOP[1], EMPTY_TOP[2], 255.0)

                is_win = kind == "W"
                is_red = kind in ("R", "W")
                if is_red:
                    c_top, c_mid, c_bot, c_inner = RED_TOP, RED_MID, RED_BOT, RED_INNER
                else:
                    c_top, c_mid, c_bot, c_inner = YEL_TOP, YEL_MID, YEL_BOT, YEL_INNER

                r_norm = dist / puck_r
                shade_t = clamp(0.2 * (dx / puck_r + 1.0) * 0.5 + 0.8 * local_y)
                if shade_t < 0.45:
                    puck_rgb = lerp_rgb(c_top, c_mid, shade_t / 0.45)
                else:
                    puck_rgb = lerp_rgb(c_mid, c_bot, (shade_t - 0.45) / 0.55)

                # Tactile recessed inner dish + beveled ring
                if 0.62 <= r_norm <= 0.74:
                    # Bevel groove
                    groove_darken = 0.28 if dy > 0 else 0.14
                    puck_rgb = blend_over(puck_rgb, c_bot, groove_darken)
                    if dy < 0:
                        puck_rgb = blend_over(puck_rgb, (255.0, 255.0, 255.0), 0.16)
                elif r_norm < 0.62:
                    # Inner recessed disc face (inverted subtle light)
                    inner_t = clamp(1.0 - local_y)
                    puck_rgb = lerp_rgb(c_inner, c_mid, inner_t * 0.75)

                # Glossy specular crescent near top-left of puck
                spec_d = math.hypot((dx + puck_r * 0.26), (dy + puck_r * 0.30)) / puck_r
                if spec_d < 0.42:
                    spec_alpha = (1.0 - spec_d / 0.42) ** 2 * 0.34
                    puck_rgb = blend_over(puck_rgb, (255.0, 255.0, 255.0), spec_alpha)

                # Crisp winning diagonal highlight ring
                if is_win:
                    if 0.76 <= r_norm <= 0.97:
                        ring_strength = 1.0 - abs(r_norm - 0.865) / 0.105
                        puck_rgb = blend_over(puck_rgb, WIN_GLOW, 0.92 * clamp(ring_strength * 1.35))
                    elif r_norm > 0.97:
                        puck_rgb = blend_over(puck_rgb, WIN_GLOW, 0.55)

                return (puck_rgb[0], puck_rgb[1], puck_rgb[2], 255.0)

        return (rgb[0], rgb[1], rgb[2], 255.0)

    def needs_aa(u, v):
        # Edge detection within 2 pixels of tile boundary or any cell/puck/ring circle
        margin = px_step * 2.2
        if not full_bleed:
            d_tile = abs(rounded_rect_sdf(u, v, 0.5, 0.5, tile_half, tile_half, tile_radius))
            if d_tile < margin:
                return True
        for cx, cy, kind in cells:
            dist = math.hypot(u - cx, v - cy)
            if abs(dist - hole_r) < margin:
                return True
            if kind is not None:
                if abs(dist - puck_r) < margin:
                    return True
                if abs(dist - puck_r * 0.68) < margin * 1.4:
                    return True
                if kind == "W" and abs(dist - puck_r * 0.865) < margin * 1.6:
                    return True
        return False

    raw = bytearray()
    for py in range(size):
        raw.append(0)  # PNG filter type 0 (None)
        v_center = (py + 0.5) * px_step
        for px in range(size):
            u_center = (px + 0.5) * px_step
            if needs_aa(u_center, v_center):
                acc_r = 0.0
                acc_g = 0.0
                acc_b = 0.0
                acc_a = 0.0
                for sy in sub_offsets:
                    v = (py + sy) * px_step
                    for sx in sub_offsets:
                        u = (px + sx) * px_step
                        sr, sg, sb, sa = sample_point(u, v)
                        # Premultiplied alpha accumulation for clean edge compositing
                        a_norm = sa / 255.0
                        acc_r += sr * a_norm
                        acc_g += sg * a_norm
                        acc_b += sb * a_norm
                        acc_a += sa
                n = aa * aa
                out_a = acc_a / n
                if out_a > 0.5:
                    a_norm = out_a / 255.0
                    out_r = clamp((acc_r / n) / a_norm, 0.0, 255.0)
                    out_g = clamp((acc_g / n) / a_norm, 0.0, 255.0)
                    out_b = clamp((acc_b / n) / a_norm, 0.0, 255.0)
                else:
                    out_r = out_g = out_b = 0.0
                raw.extend((int(round(out_r)), int(round(out_g)), int(round(out_b)), int(round(out_a))))
            else:
                sr, sg, sb, sa = sample_point(u_center, v_center)
                raw.extend((int(round(sr)), int(round(sg)), int(round(sb)), int(round(sa))))

    return bytes(raw)


def make_chunk(chunk_type, data):
    chunk = chunk_type + data
    return struct.pack(">I", len(data)) + chunk + struct.pack(">I", zlib.crc32(chunk) & 0xFFFFFFFF)


def write_png(path, width, height, raw_scanlines):
    sig = b"\x89PNG\r\n\x1a\n"
    ihdr = make_chunk(b"IHDR", struct.pack(">IIBBBBB", width, height, 8, 6, 0, 0, 0))
    idat = make_chunk(b"IDAT", zlib.compress(raw_scanlines, level=9))
    iend = make_chunk(b"IEND", b"")
    os.makedirs(os.path.dirname(path), exist_ok=True)
    with open(path, "wb") as f:
        f.write(sig + ihdr + idat + iend)


def verify_png(path, expected_w, expected_h):
    with open(path, "rb") as f:
        data = f.read()
    assert data[:8] == b"\x89PNG\r\n\x1a\n", f"Invalid PNG signature in {path}"
    ihdr_len, ihdr_type = struct.unpack(">I4s", data[8:16])
    assert ihdr_type == b"IHDR" and ihdr_len == 13, f"Invalid IHDR in {path}"
    w, h, bit_depth, color_type, comp, flt, interlace = struct.unpack(">IIBBBBB", data[16:29])
    assert (w, h) == (expected_w, expected_h), f"Dimension mismatch in {path}: {(w, h)}"
    assert bit_depth == 8 and color_type == 6, f"Unexpected PNG format in {path}"
    return len(data), w, h


def main():
    repo_root = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
    icons_dir = os.path.join(repo_root, "web", "icons")

    specs = [
        ("icon-192.png", 192, False, 0.72),
        ("icon-512.png", 512, False, 0.72),
        ("apple-touch-icon.png", 180, True, 0.74),
        ("icon-maskable-512.png", 512, True, 0.56),
    ]

    for filename, size, full_bleed, grid_scale in specs:
        out_path = os.path.join(icons_dir, filename)
        scanlines = render_icon(size, full_bleed=full_bleed, grid_scale=grid_scale)
        write_png(out_path, size, size, scanlines)
        byte_len, w, h = verify_png(out_path, size, size)
        print(f"Generated {out_path} ({w}x{h}, {byte_len} bytes, full_bleed={full_bleed}, grid_scale={grid_scale})")


if __name__ == "__main__":
    main()
