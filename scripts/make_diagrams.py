"""Draws the diagrams that explain the BVH and the tiles on the poster.

    python3 scripts/make_diagrams.py

The BVH diagrams are worked out with the same steps as src/bvh.rs, in 2D instead
of 3D. The tile diagram needs images/desert_1m_bvh.png.
"""

from pathlib import Path

import matplotlib

matplotlib.use("Agg")
import matplotlib.pyplot as plt
from matplotlib.patches import Polygon, Rectangle
from PIL import Image

INK = "#191919"
GRAY = "#666666"
LIGHT = "#c9c9c9"
BLUE, ORANGE, GREEN, RED = "#257de0", "#f47230", "#008a17", "#ec4647"
SIZE = 25

TRIANGLES = [
    [(0.5, 0.7), (1.5, 0.5), (1.1, 1.5)],
    [(1.8, 1.5), (2.8, 1.3), (2.2, 2.3)],
    [(0.6, 3.6), (1.6, 3.3), (1.2, 4.4)],
    [(2.0, 4.2), (3.0, 4.0), (2.4, 5.1)],
    [(5.2, 0.9), (6.2, 0.6), (5.8, 1.7)],
    [(6.8, 1.6), (7.8, 1.4), (7.2, 2.5)],
    [(5.4, 3.5), (6.4, 3.2), (6.0, 4.3)],
    [(7.0, 4.1), (8.0, 3.9), (7.4, 5.0)],
]
RAY_START, RAY_END = (3.4, 6.5), (9.2, 3.1)


def bounds(triangles):
    points = [p for t in triangles for p in t]
    xs, ys = zip(*points)
    return (min(xs), min(ys)), (max(xs), max(ys))


def split(triangles):
    """Median split: halves the list along the axis with the widest centers."""
    boxes = [bounds([t]) for t in triangles]
    centers = [((lo[0] + hi[0]) / 2, (lo[1] + hi[1]) / 2) for lo, hi in boxes]
    spread = [max(c[a] for c in centers) - min(c[a] for c in centers) for a in (0, 1)]
    axis = 0 if spread[0] >= spread[1] else 1
    order = sorted(range(len(triangles)), key=lambda i: centers[i][axis])
    middle = len(triangles) // 2
    return [triangles[i] for i in order[:middle]], [triangles[i] for i in order[middle:]]


def slab_times(low, high, start, direction):
    """(entry, exit) distance for each axis."""
    times = []
    for axis in (0, 1):
        t = sorted((side[axis] - start[axis]) / direction[axis] for side in (low, high))
        times.append(tuple(t))
    return times


def ray_hits(box, start, end):
    direction = (end[0] - start[0], end[1] - start[1])
    (x_in, x_out), (y_in, y_out) = slab_times(*box, start, direction)
    return max(x_in, y_in, 0) <= min(x_out, y_out)


def arrow(axes, start, end, color):
    axes.annotate(
        "", end, start, zorder=5,
        arrowprops=dict(arrowstyle="-|>,head_width=0.45,head_length=0.8", color=color, lw=3.2, shrinkA=0, shrinkB=0),
    )


def bvh_diagram(path):
    figure, (scene, tree) = plt.subplots(1, 2, figsize=(14, 6.6), width_ratios=[1.12, 1])
    figure.subplots_adjust(left=0.01, right=0.99, top=0.98, bottom=0.02, wspace=0.03)

    left, right = split(TRIANGLES)
    groups = {"A": TRIANGLES, "B": left, "C": right}
    groups["D"], groups["E"] = split(left)
    groups["F"], groups["G"] = split(right)
    parent = {"B": "A", "C": "A", "D": "B", "E": "B", "F": "C", "G": "C"}

    # A box is only tested when the ray hits the box around it.
    tested, hit = set(), set()
    for name, triangles in groups.items():
        if name == "A" or parent[name] in hit:
            tested.add(name)
            if ray_hits(bounds(triangles), RAY_START, RAY_END):
                hit.add(name)

    for name, triangles in groups.items():
        (x0, y0), (x1, y1) = bounds(triangles)
        pad = {"A": 0.34, "B": 0.17, "C": 0.17}.get(name, 0)
        color = BLUE if name in hit else LIGHT
        scene.add_patch(
            Rectangle((x0 - pad, y0 - pad), x1 - x0 + 2 * pad, y1 - y0 + 2 * pad,
                      fill=False, edgecolor=color, linewidth=3, zorder=2)
        )
        corner = (x0 + 0.09, y1 - 0.1, "top")
        if name == "A":
            corner = (x0 - pad, y1 + pad + 0.08, "bottom")
        elif name in "BC":
            corner = (x0, 2.85, "center")  # in the space between its two halves
        scene.text(corner[0], corner[1], name, fontsize=SIZE, fontweight="bold",
                   color=INK if name in hit else GRAY, va=corner[2], zorder=6)
        if name in "DEFG":
            for t in triangles:
                scene.add_patch(Polygon(t, facecolor=ORANGE if name in hit else LIGHT, zorder=3))
    arrow(scene, RAY_START, RAY_END, INK)
    scene.text(RAY_START[0] + 0.75, RAY_START[1], "ray", fontsize=SIZE, color=INK, va="center")
    scene.set_xlim(-0.1, 9.5)
    scene.set_ylim(0, 6.8)

    places = {"A": (4, 5.2), "B": (2, 3.3), "C": (6, 3.3), "D": (1, 1.4), "E": (3, 1.4), "F": (5, 1.4), "G": (7, 1.4)}
    for name, up in parent.items():
        tree.plot(*zip(places[name], places[up]), color=BLUE if name in hit else LIGHT, linewidth=3, zorder=1)
    for name, (x, y) in places.items():
        color = BLUE if name in hit else LIGHT
        tree.add_patch(Rectangle((x - 0.5, y - 0.42), 1, 0.84, facecolor="white", edgecolor=color, linewidth=3, zorder=2))
        tree.text(x, y, name, fontsize=SIZE + 3, fontweight="bold", ha="center", va="center",
                  color=INK if name in hit else GRAY, zorder=3)
        if name in "DEFG":
            tree.text(x, y - 0.62, "test its\ntriangles" if name in hit else "skipped", fontsize=SIZE - 3,
                      ha="center", va="top", color=INK if name in hit else GRAY, linespacing=1.15)
    tree.set_xlim(0.2, 7.8)
    tree.set_ylim(-0.3, 6.2)
    for axes in (scene, tree):
        axes.axis("off")
    figure.savefig(path, dpi=200, facecolor="white")
    plt.close(figure)
    print(f"wrote {path}: ray hits {sorted(hit)} of the tested {sorted(tested)}")


def slab_diagram(path):
    figure, all_axes = plt.subplots(1, 2, figsize=(14, 6.4))
    figure.subplots_adjust(left=0.01, right=0.99, top=0.9, bottom=0.01, wspace=0.04)
    low, high = (3.0, 2.0), (6.6, 4.4)
    rays = [("Hit", (0.2, 1.0), (9.0, 5.4)), ("Miss", (0.2, 1.0), (4.0, 6.5))]
    for axes, (title, start, end) in zip(all_axes, rays):
        # The two slabs overlap in the box.
        axes.add_patch(Rectangle((low[0], 0), high[0] - low[0], 6.7, facecolor=BLUE, alpha=0.13))
        axes.add_patch(Rectangle((0, low[1]), 9.4, high[1] - low[1], facecolor=ORANGE, alpha=0.15))
        axes.add_patch(Rectangle(low, high[0] - low[0], high[1] - low[1], fill=False, edgecolor=INK, linewidth=3))
        axes.text(low[0] + 0.12, 0.12, "x slab", fontsize=SIZE, color=GRAY)
        axes.text(9.3, low[1] + 0.12, "y slab", fontsize=SIZE, color=GRAY, ha="right")
        arrow(axes, start, end, INK)

        direction = (end[0] - start[0], end[1] - start[1])
        times = slab_times(low, high, start, direction)
        last_in, first_out = max(t[0] for t in times), min(t[1] for t in times)
        at = lambda t: (start[0] + t * direction[0], start[1] + t * direction[1])
        shifts = {
            "Hit": [(-0.15, 0.22, "right"), (0.2, -0.55, "left")],
            "Miss": [(0.3, -0.15, "left"), (-0.3, -0.15, "right")],
        }
        for t, label, color, (dx, dy, align) in [
            (last_in, "last entry", GREEN, shifts[title][0]),
            (first_out, "first exit", RED, shifts[title][1]),
        ]:
            x, y = at(t)
            axes.plot(x, y, "o", color=color, markersize=17, markeredgecolor="white", markeredgewidth=2, zorder=7)
            axes.text(x + dx, y + dy, label, fontsize=SIZE, fontweight="bold", color=INK, ha=align, zorder=8)
        assert (last_in <= first_out) == (title == "Hit")
        why = "enters both, then leaves" if title == "Hit" else "leaves one too soon"
        axes.set_title(f"{title}: {why}", fontsize=SIZE, color=INK, fontweight="bold", loc="left")
        axes.set_xlim(0, 9.4)
        axes.set_ylim(0, 6.7)
        axes.axis("off")
    figure.savefig(path, dpi=200, facecolor="white")
    plt.close(figure)
    print(f"wrote {path}")


def tile_diagram(image, path):
    """Part of the image with its 16x16 pixel tiles drawn on top."""
    tile, left, top, columns, rows = 16, 0, 0, 24, 10
    width, height = columns * tile, rows * tile
    part = Image.open(image).convert("RGB").crop((left, top, left + width, top + height))
    figure = plt.figure(figsize=(14, 14 * height / width))
    axes = figure.add_axes([0, 0, 1, 1])
    axes.imshow(part, extent=(0, columns, rows, 0), interpolation="nearest")
    for x in range(1, columns):
        axes.axvline(x, color="white", linewidth=1, alpha=0.7)
    for y in range(1, rows):
        axes.axhline(y, color="white", linewidth=1, alpha=0.7)
    for x, y, label in [(17, 2, "quick tile"), (6, 5, "slow tile")]:
        axes.add_patch(Rectangle((x, y), 1, 1, fill=False, edgecolor=ORANGE, linewidth=6))
        axes.text(x + 1.25, y + 0.5, label, fontsize=SIZE, fontweight="bold", color=INK, va="center",
                  bbox=dict(facecolor="white", edgecolor="none", boxstyle="square,pad=0.2"))
    axes.axis("off")
    figure.savefig(path, dpi=200)
    plt.close(figure)
    print(f"wrote {path}")


if __name__ == "__main__":
    plt.rcParams["font.family"] = ["Arial", "DejaVu Sans"]
    project = Path(__file__).resolve().parent.parent
    out = project / "figures"
    out.mkdir(exist_ok=True)
    bvh_diagram(out / "bvh.png")
    slab_diagram(out / "slab_test.png")
    tile_diagram(project / "images/desert_1m_bvh.png", out / "tiles.png")
