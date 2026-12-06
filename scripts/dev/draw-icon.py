"""Draws the mark of Rustnote and writes every file that carries it.

The mark has the layout and the two colours of the PRONOTE icon, a green
square with a yellow figure at its centre, and shows a crab where that icon
shows its butterfly. The crab is defined below as paths in the 108 unit canvas
of an Android adaptive icon, so the launcher icon, its monochrome layer, the
logo of the repository and the image of the interface come from one
definition. No file of the PRONOTE application is read.

Needs Python 3 and pycairo. Run it after a change, from any directory:

    python3 scripts/dev/draw-icon.py [directory]

Writes `assets/icon.svg`, `assets/icon.png`, `ui/icons/logo.svg` and the two
drawables of the launcher icon. With a directory, it also writes previews
there: the mark under the masks of the launchers, at the size of a launcher,
and the monochrome layer as the launchers tint it.
"""

import math
import sys
from pathlib import Path

import cairo

ROOT = Path(__file__).resolve().parents[2]
DRAWABLES = ROOT / "android/app/src/main/res/drawable"

GREEN = "#009881"
YELLOW = "#FFCD05"
SIZE = 108  # the canvas of an adaptive icon, in dp
SAFE = 33  # radius of the circle a launcher keeps visible, around the centre
CORNER = 23  # radius of the rounded square of the logo


def fmt(value):
    text = f"{value:.2f}".rstrip("0").rstrip(".")
    return "0" if text in ("", "-0") else text


def place(points, centre=(0, 0), angle=0, scale=1):
    """Moves local coordinates, where y goes down, into the canvas."""
    a = math.radians(angle)
    c, s = math.cos(a), math.sin(a)
    return [(centre[0] + scale * (x * c - y * s), centre[1] + scale * (x * s + y * c))
            for x, y in points]


def mirror(points):
    return [(SIZE - x, y) for x, y in points]


def ellipse(cx, cy, rx, ry):
    """A full ellipse as four cubic curves, starting on the right and turning down."""
    k = 0.5522847498
    return [
        (cx + rx, cy),
        (cx + rx, cy + k * ry), (cx + k * rx, cy + ry), (cx, cy + ry),
        (cx - k * rx, cy + ry), (cx - rx, cy + k * ry), (cx - rx, cy),
        (cx - rx, cy - k * ry), (cx - k * rx, cy - ry), (cx, cy - ry),
        (cx + k * rx, cy - ry), (cx + rx, cy - k * ry), (cx + rx, cy),
    ]


def circle(cx, cy, r):
    return ellipse(cx, cy, r, r)


# The crab is drawn around the centre of its body, at (54, 58.2), then lifted
# onto the centre of the canvas. The right half mirrors the left.
LIFT = -2.2

BODY = ellipse(54, 58.2, 13.8, 9.8)

# A claw, where its palm is the origin and its pincer points up: the palm, the
# finger that stays and the finger that moves, with the gap between them.
CLAW = place([
    (0, 6.8),
    (-5, 6.8), (-7.6, 3.4), (-7.2, -0.8),
    (-7.1, -4.2), (-6.2, -7.8), (-4.8, -10.4),
    (-4.3, -11.5), (-3.1, -11.5), (-2.5, -10.3),
    (-2.1, -8.8), (-1.1, -6.8), (-0.2, -5.6),
    (0.7, -6.8), (1.1, -8.6), (1.5, -10.5),
    (1.9, -11.9), (3.3, -11.8), (3.9, -10.5),
    (5.6, -7.8), (7.2, -4.2), (7.2, -0.8),
    (7.6, 3.4), (5, 6.8), (0, 6.8),
], centre=(35.6, 46.6), angle=-22, scale=0.95)

EYE = (47.6, 40, 3.7)
PUPIL = (47.4, 39.8, 1.6)

# The lines with a round cap: the eyestalk, the arm and the three legs.
LINES = [
    ([(49.4, 49.8), (47.9, 41.6)], 3),
    ([(41.8, 54.5), (37.6, 49)], 5),
    ([(43.4, 58.4), (36.4, 59.8), (31.6, 64.2)], 3.3),
    ([(44.2, 62.6), (38.2, 65.6), (35.8, 70.8)], 3.3),
    ([(47.4, 65.6), (43.4, 70.6), (42.4, 76.2)], 3.3),
]


def lifted(points):
    return [(x, y + LIFT) for x, y in points]


def solid():
    """The filled shapes that carry no hole."""
    claw = lifted(CLAW)
    return [lifted(BODY), claw, mirror(claw)]


def eyes():
    eye = lifted(circle(*EYE))
    return [eye, mirror(eye)]


def pupils():
    pupil = lifted(circle(*PUPIL))
    return [pupil, mirror(pupil)]


def lines():
    """The lines as (points, width): those of the left and their reflections."""
    left = [(lifted(points), width) for points, width in LINES]
    return left + [(mirror(points), width) for points, width in left]


def strokes():
    """The lines grouped by their width, as (data, width)."""
    groups = {}
    for points, width in lines():
        groups.setdefault(width, []).append(line_data(points))
    return [(" ".join(data), width) for width, data in groups.items()]


def path_data(points):
    """The path of a closed shape, as cubic curves."""
    parts = [f"M {fmt(points[0][0])},{fmt(points[0][1])}"]
    for i in range(1, len(points), 3):
        parts.append("C " + " ".join(f"{fmt(x)},{fmt(y)}" for x, y in points[i:i + 3]))
    return " ".join(parts) + " Z"


def line_data(points):
    return "M " + " L ".join(f"{fmt(x)},{fmt(y)}" for x, y in points)


def joined(shapes):
    return " ".join(path_data(shape) for shape in shapes)


def svg():
    paths = [f'<path fill="{YELLOW}" d="{joined(solid())}" />']
    paths += [f'<path fill="none" stroke="{YELLOW}" stroke-width="{width:g}"'
              f' stroke-linecap="round" stroke-linejoin="round" d="{data}" />'
             for data, width in strokes()]
    paths.append(f'<path fill="{YELLOW}" fill-rule="evenodd" d="{joined(eyes() + pupils())}" />')
    return (
        '<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 108 108">\n'
        f'  <rect width="{SIZE}" height="{SIZE}" rx="{CORNER}" fill="{GREEN}" />\n'
        + "".join(f"  {path}\n" for path in paths)
        + "</svg>\n")


def vector(ink, comment):
    """The crab as a layer of an adaptive icon, in one colour."""
    paths = [f'    <path\n        android:fillColor="{ink}"\n'
             f'        android:pathData="{joined(solid())}" />']
    for data, width in strokes():
        paths.append(
            "    <path\n"
            f'        android:pathData="{data}"\n'
            f'        android:strokeColor="{ink}"\n'
            "        android:strokeLineCap=\"round\"\n"
            "        android:strokeLineJoin=\"round\"\n"
            f'        android:strokeWidth="{width:g}" />')
    paths.append(
        "    <path\n"
        f'        android:fillColor="{ink}"\n'
        '        android:fillType="evenOdd"\n'
        f'        android:pathData="{joined(eyes() + pupils())}" />')
    return (
        '<?xml version="1.0" encoding="utf-8"?>\n'
        f"{comment}\n"
        '<vector xmlns:android="http://schemas.android.com/apk/res/android"\n'
        '    android:height="108dp"\n'
        '    android:viewportHeight="108"\n'
        '    android:viewportWidth="108"\n'
        '    android:width="108dp">\n'
        + "\n".join(paths)
        + "\n</vector>\n")


def trace(context, data):
    """Adds a path written by this file to a cairo context."""
    tokens = data.replace(",", " ").split()
    i = 0
    while i < len(tokens):
        command, i = tokens[i], i + 1
        count = {"M": 2, "L": 2, "C": 6, "Z": 0}[command]
        values = [float(v) for v in tokens[i:i + count]]
        i += count
        if command == "M":
            context.move_to(*values)
        elif command == "L":
            context.line_to(*values)
        elif command == "C":
            context.curve_to(*values)
        else:
            context.close_path()


def colour(value):
    return tuple(int(value[i:i + 2], 16) / 255 for i in (1, 3, 5))


def paint_crab(context, scale, ink):
    """Paints the crab at `scale` pixels per unit, the canvas at the origin."""
    context.save()
    context.scale(scale, scale)
    context.set_source_rgb(*colour(ink))
    context.new_path()
    trace(context, joined(solid()))
    context.set_fill_rule(cairo.FILL_RULE_WINDING)
    context.fill()
    context.set_line_cap(cairo.LINE_CAP_ROUND)
    context.set_line_join(cairo.LINE_JOIN_ROUND)
    for points, width in lines():
        context.new_path()
        trace(context, line_data(points))
        context.set_line_width(width)
        context.stroke()
    context.new_path()
    trace(context, joined(eyes() + pupils()))
    context.set_fill_rule(cairo.FILL_RULE_EVEN_ODD)
    context.fill()
    context.restore()


def surface(size):
    image = cairo.ImageSurface(cairo.FORMAT_ARGB32, size, size)
    return image, cairo.Context(image)


def rounded_square(context, size, radius):
    context.new_path()
    for cx, cy, start in ((size - radius, radius, -math.pi / 2),
                          (size - radius, size - radius, 0),
                          (radius, size - radius, math.pi / 2),
                          (radius, radius, math.pi)):
        context.arc(cx, cy, radius, start, start + math.pi / 2)
    context.close_path()


def logo(size, path, mask=None, ink=YELLOW, background=GREEN):
    """The mark, cut by the mask of a launcher when there is one."""
    image, context = surface(size)
    context.new_path()
    if mask == "circle":
        context.arc(size / 2, size / 2, size / 2, 0, 2 * math.pi)
    else:
        radius = size * (0.2 if mask == "square" else CORNER / SIZE)
        rounded_square(context, size, radius)
    context.clip()
    context.set_source_rgb(*colour(background))
    context.paint()
    paint_crab(context, size / SIZE, ink)
    image.write_to_png(str(path))
    return image


def reach():
    """The distance of the farthest painted pixel from the centre, in units."""
    image, context = surface(SIZE * 10)
    paint_crab(context, 10, "#FFFFFF")
    data, stride = image.get_data(), image.get_stride()
    far = 0.0
    for y in range(image.get_height()):
        row = y * stride
        for x in range(image.get_width()):
            if data[row + 4 * x + 3] > 128:
                far = max(far, math.hypot((x + 0.5) / 10 - SIZE / 2, (y + 0.5) / 10 - SIZE / 2))
    return far


def previews(directory):
    directory.mkdir(parents=True, exist_ok=True)
    # The sheet shows the mark under the masks of the launchers, then at the
    # size of a launcher on screens of 3, 2, 1.5 and 1 pixel per dp, then the
    # monochrome layer as the launchers tint it.
    sheet = cairo.ImageSurface(cairo.FORMAT_ARGB32, 1180, 560)
    context = cairo.Context(sheet)
    context.set_source_rgb(0.93, 0.94, 0.96)
    context.paint()
    marks = [logo(360, directory / f"launcher-{mask or 'rounded'}.png", mask)
             for mask in ("circle", "square", None)]
    marks += [logo(size, directory / f"launcher-{size}px.png", "circle")
              for size in (144, 96, 72, 48)]
    marks.append(logo(144, directory / "monochrome.png", "circle", "#FFFFFF", "#2B3040"))
    for bottom, images in ((380, marks[:3]), (544, marks[3:])):
        x = 20
        for image in images:
            context.set_source_surface(image, x, bottom - image.get_height())
            context.paint()
            x += image.get_width() + 16
    image, context = surface(432)
    paint_crab(context, 4, YELLOW)
    image.write_to_png(str(directory / "foreground.png"))
    sheet.write_to_png(str(directory / "sheet.png"))


def main():
    arguments = sys.argv[1:]
    if len(arguments) > 1:
        raise SystemExit(__doc__)
    far = reach()
    print(f"The crab reaches {far:.1f} units from the centre. Launchers keep {SAFE}.")
    if far > SAFE:
        raise SystemExit("The crab leaves the circle that launchers keep visible.")
    files = {
        ROOT / "assets/icon.svg": svg(),
        ROOT / "ui/icons/logo.svg": svg(),
        DRAWABLES / "ic_launcher_foreground.xml": vector(
            f"#FF{YELLOW[1:]}",
            "<!-- The crab of Rustnote, yellow on the green of the launcher icon.\n"
            "     Everything sits inside the 66 dp circle that launchers keep visible. -->"),
        DRAWABLES / "ic_launcher_monochrome.xml": vector(
            "#FFFFFFFF",
            "<!-- The same crab as one colour: the pupils are holes, so the eyes survive\n"
            "     the tint of themed icons. -->"),
    }
    for path, text in files.items():
        path.write_text(text)
        print(path.relative_to(ROOT))
    logo(512, ROOT / "assets/icon.png")
    print(Path("assets/icon.png"))
    if arguments:
        previews(Path(arguments[0]))
        print(f"Previews in {arguments[0]}")


if __name__ == "__main__":
    main()
