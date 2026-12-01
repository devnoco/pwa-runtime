"""Draws the PWA Runtime icon and exports it as PNG, ICO and the extension's sizes.

Usage: uv run --with pillow python assets/icon/make_icons.py
"""

from pathlib import Path

from PIL import Image, ImageDraw

HERE = Path(__file__).parent
ROOT = HERE.parent.parent
CANVAS = 1024
BLUE = (49, 130, 246, 255)
WHITE = (255, 255, 255, 255)
GHOST = (255, 255, 255, 110)

ICO_SIZES = [16, 24, 32, 48, 64, 128, 256]
EXTENSION_SIZES = [16, 32, 48, 128]


def window(draw: ImageDraw.ImageDraw, x: int, y: int, fill, dots) -> None:
    w, h, r = 520, 430, 78
    draw.rounded_rectangle((x, y, x + w, y + h), radius=r, fill=fill)
    for i in range(2):
        cx, cy, dr = x + 92 + i * 78, y + 86, 26
        draw.ellipse((cx - dr, cy - dr, cx + dr, cy + dr), fill=dots)


def draw_icon() -> Image.Image:
    image = Image.new("RGBA", (CANVAS, CANVAS), (0, 0, 0, 0))
    draw = ImageDraw.Draw(image)
    draw.rounded_rectangle((0, 0, CANVAS - 1, CANVAS - 1), radius=230, fill=BLUE)

    back = Image.new("RGBA", image.size, (0, 0, 0, 0))
    window(ImageDraw.Draw(back), 330, 200, GHOST, (49, 130, 246, 0))
    image.alpha_composite(back)

    front = Image.new("RGBA", image.size, (0, 0, 0, 0))
    window(ImageDraw.Draw(front), 174, 396, WHITE, BLUE)
    image.alpha_composite(front)
    return image


def main() -> None:
    master = draw_icon()
    out = HERE / "png"
    out.mkdir(exist_ok=True)
    for size in sorted(set(ICO_SIZES + EXTENSION_SIZES + [512])):
        master.resize((size, size), Image.LANCZOS).save(out / f"icon-{size}.png")

    master.resize((256, 256), Image.LANCZOS).save(
        HERE / "pwa-runtime.ico", sizes=[(s, s) for s in ICO_SIZES]
    )

    extension = ROOT / "extension" / "icons"
    extension.mkdir(exist_ok=True)
    for size in EXTENSION_SIZES:
        master.resize((size, size), Image.LANCZOS).save(extension / f"icon-{size}.png")
    print("written:", out, HERE / "pwa-runtime.ico", extension)


if __name__ == "__main__":
    main()
