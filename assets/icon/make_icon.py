"""Draws the vaultwarden-mcp-broker icon (padlock on a teal rounded square) and writes icon.ico and icon-256.png.

Run from the repository root: python assets/icon/make_icon.py   (needs Pillow)
icon.svg is the same drawing by hand; keep them in sync when changing shapes or colours.
"""
from pathlib import Path
from PIL import Image, ImageDraw

S = 1024            # drawing size; everything below is in 256-unit coordinates
K = S / 256
TOP, BOTTOM = (0x2B, 0xC6, 0xD1), (0x0F, 0x7F, 0x8C)
WHITE, HOLE = (255, 255, 255, 255), (0x0F, 0x7F, 0x8C, 255)


def px(v):
    return round(v * K)


def box(x0, y0, x1, y1):
    return [px(x0), px(y0), px(x1), px(y1)]


def draw() -> Image.Image:
    # vertical gradient clipped to a rounded square
    grad = Image.new("RGBA", (S, S))
    gp = grad.load()
    for y in range(S):
        t = y / (S - 1)
        c = tuple(round(TOP[i] + (BOTTOM[i] - TOP[i]) * t) for i in range(3)) + (255,)
        for x in range(S):
            gp[x, y] = c
    mask = Image.new("L", (S, S), 0)
    ImageDraw.Draw(mask).rounded_rectangle(box(8, 8, 248, 248), radius=px(56), fill=255)
    img = Image.new("RGBA", (S, S), (0, 0, 0, 0))
    img.paste(grad, (0, 0), mask)

    d = ImageDraw.Draw(img)
    # shackle: ring around (128, 100), outer radius 44, inner 24
    d.ellipse(box(84, 56, 172, 144), fill=WHITE)
    d.ellipse(box(104, 76, 152, 124), fill=(0, 0, 0, 0))
    # punch the hole through the gradient background: repaint it from the gradient
    hole_mask = Image.new("L", (S, S), 0)
    ImageDraw.Draw(hole_mask).ellipse(box(104, 76, 152, 124), fill=255)
    img.paste(grad, (0, 0), hole_mask)
    # body
    d = ImageDraw.Draw(img)
    d.rounded_rectangle(box(68, 118, 188, 206), radius=px(18), fill=WHITE)
    # keyhole
    d.ellipse(box(116, 140, 140, 164), fill=HOLE)
    d.rounded_rectangle(box(122, 156, 134, 184), radius=px(5), fill=HOLE)
    return img


def main() -> None:
    out = Path(__file__).parent
    big = draw()
    sizes = [16, 20, 24, 32, 40, 48, 64, 128, 256]
    frames = [big.resize((s, s), Image.LANCZOS) for s in sizes]
    frames[-1].save(out / "icon-256.png")
    frames[-1].save(out / "icon.ico", format="ICO", sizes=[(s, s) for s in sizes], append_images=frames[:-1])
    print("written", out / "icon.ico", out / "icon-256.png")


if __name__ == "__main__":
    main()
