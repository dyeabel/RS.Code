"""RS.Code fork icon: a violet-to-teal rounded square with a white `</>` and a small amber cog.

Draws at 4x and scales down for smooth edges. Writes:
- port/AppIcon.png (512 px): the title bar's icon on Windows and Linux (app_icon.rs `logo`) and the Linux package's icon;
- port/AppIcon.ico (16 to 256 px): the Windows executable's and window's icon (build.rs);
- port/assets/icon.png (256 px): the README's.
Run: python port/tools/fork-icon.py
"""

import math
from pathlib import Path

from PIL import Image, ImageChops, ImageDraw, ImageFilter

ROOT = Path(__file__).resolve().parents[2]
S = 4096  # working canvas
INSET = S * 0.06  # margin around the tile, as app icons leave
RADIUS = S * 0.2

TOP_LEFT = (124, 58, 237)  # violet
BOTTOM_RIGHT = (20, 184, 166)  # teal
AMBER = (251, 191, 36)


def gradient(size: int) -> Image.Image:
    """A diagonal gradient from the top left to the bottom right."""
    ramp = Image.new("L", (256, 256))
    ramp.putdata([(x + y) // 2 for y in range(256) for x in range(256)])
    ramp = ramp.resize((size, size), Image.BILINEAR)
    start = Image.new("RGB", (size, size), TOP_LEFT)
    end = Image.new("RGB", (size, size), BOTTOM_RIGHT)
    return Image.composite(end, start, ramp)


def tile_mask() -> Image.Image:
    mask = Image.new("L", (S, S), 0)
    ImageDraw.Draw(mask).rounded_rectangle((INSET, INSET, S - INSET, S - INSET), RADIUS, fill=255)
    return mask


def line(draw: ImageDraw.ImageDraw, points, width: float, fill) -> None:
    """A polyline with round caps and joins."""
    draw.line(points, fill=fill, width=int(width), joint="curve")
    radius = width / 2
    for x, y in (points[0], points[-1]):
        draw.ellipse((x - radius, y - radius, x + radius, y + radius), fill=fill)


def glyph(fill) -> Image.Image:
    """The `</>` mark and the dot on a transparent canvas."""
    layer = Image.new("RGBA", (S, S), (0, 0, 0, 0))
    draw = ImageDraw.Draw(layer)
    stroke = S * 0.07
    cx, cy = S / 2, S / 2
    arm_x, arm_y = S * 0.12, S * 0.16
    left_tip = cx - S * 0.3
    right_tip = cx + S * 0.3
    # The brackets follow the slash: the left one lower, the right one higher.
    shift = S * 0.06
    left_y, right_y = cy + shift, cy - shift
    line(draw, [(left_tip + arm_x, left_y - arm_y), (left_tip, left_y), (left_tip + arm_x, left_y + arm_y)], stroke, fill)
    line(draw, [(right_tip - arm_x, right_y - arm_y), (right_tip, right_y), (right_tip - arm_x, right_y + arm_y)], stroke, fill)
    line(draw, [(cx + S * 0.045, cy - S * 0.17), (cx - S * 0.045, cy + S * 0.17)], stroke, fill)
    return layer


def render() -> Image.Image:
    mask = tile_mask()
    icon = Image.new("RGBA", (S, S), (0, 0, 0, 0))
    icon.paste(gradient(S), (0, 0), mask)

    # A soft light from the top, inside the tile only.
    shine = Image.new("L", (S, S), 0)
    ImageDraw.Draw(shine).ellipse((-S * 0.3, -S * 0.75, S * 1.3, S * 0.45), fill=46)
    shine = ImageChops.multiply(shine.filter(ImageFilter.GaussianBlur(S * 0.09)), mask)
    icon = Image.composite(Image.new("RGBA", (S, S), (255, 255, 255, 255)), icon, shine)
    icon.putalpha(mask)

    # The mark's shadow, then the mark.
    mark = glyph((255, 255, 255, 255))
    shadow_alpha = mark.getchannel("A").filter(ImageFilter.GaussianBlur(S * 0.018)).point(lambda value: value * 0.35)
    shadow = Image.new("RGBA", (S, S), (30, 10, 80, 0))
    shadow.putalpha(shadow_alpha)
    icon.alpha_composite(shadow, (0, int(S * 0.012)))
    icon.alpha_composite(mark)

    # A small cog low right, a nod to Rust (a plain gear, not the Rust logo, which is the Rust Foundation's mark).
    icon.paste(Image.new("RGBA", (S, S), AMBER + (255,)), (0, 0), cog(S * 0.775, S * 0.775, S * 0.075))
    return icon


def cog(x: float, y: float, radius: float) -> Image.Image:
    """The mask of a gear of 10 teeth around (x, y) with a hole in the middle."""
    mask = Image.new("L", (S, S), 0)
    draw = ImageDraw.Draw(mask)
    body = radius * 0.78
    draw.ellipse((x - body, y - body, x + body, y + body), fill=255)
    teeth = 10
    for index in range(teeth):
        angle = 2 * math.pi * index / teeth
        half = math.pi / teeth * 0.5
        points = []
        for distance, offset in ((body * 0.9, -half * 1.2), (radius, -half * 0.75), (radius, half * 0.75), (body * 0.9, half * 1.2)):
            points.append((x + distance * math.cos(angle + offset), y + distance * math.sin(angle + offset)))
        draw.polygon(points, fill=255)
    hole = radius * 0.34
    draw.ellipse((x - hole, y - hole, x + hole, y + hole), fill=0)
    return mask


def main() -> None:
    icon = render()
    big = icon.resize((1024, 1024), Image.LANCZOS)
    big.resize((512, 512), Image.LANCZOS).save(ROOT / "port/AppIcon.png")
    big.resize((256, 256), Image.LANCZOS).save(ROOT / "port/assets/icon.png")
    sizes = [(16, 16), (24, 24), (32, 32), (48, 48), (64, 64), (128, 128), (256, 256)]
    big.save(ROOT / "port/AppIcon.ico", sizes=sizes)


if __name__ == "__main__":
    main()
