"""Draws the figures for the write-up from the renderer's CSV files and images.

    python3 scripts/make_figures.py results/ryzen_5950x "AMD Ryzen 9 5950X" --cores 16

The charts and a table of the main numbers go in figures/<name of the folder>.
The heatmap and bug figures do not depend on the computer and go in figures.
Needs: pip install matplotlib pillow
"""

import argparse
import csv
import math
from pathlib import Path

import matplotlib

matplotlib.use("Agg")
import matplotlib.pyplot as plt
from matplotlib.colors import LinearSegmentedColormap
from matplotlib.patches import Circle
from matplotlib.ticker import FixedLocator, FuncFormatter, NullLocator
from PIL import Image

INK = "#191919"
GRAY = "#666666"
GRID = "#e4e4e4"
BLUE, ORANGE, AQUA, YELLOW = "#257de0", "#f47230", "#00b894", "#f2a600"

SCENES = ["1k", "100k", "1m"]
SCENE_NAMES = {"1k": "1,000", "100k": "100,000", "1m": "1,000,000"}
SCENE_COLORS = {"1k": BLUE, "100k": ORANGE, "1m": AQUA}

# The four versions of the renderer as (has a BVH, has tiles and threads).
VERSIONS = {
    (False, False): ("Original", BLUE),
    (False, True): ("Threads only", ORANGE),
    (True, False): ("BVH only", AQUA),
    (True, True): ("BVH + threads", YELLOW),
}

# The same colors as HEAT in src/heatmap.rs.
HEAT = LinearSegmentedColormap.from_list(
    "heat",
    [
        tuple(c / 255 for c in color)
        for color in [
            (0, 0, 4), (31, 12, 72), (85, 15, 109), (136, 34, 106), (186, 54, 85),
            (227, 89, 51), (249, 140, 10), (249, 201, 50), (252, 255, 164),
        ]
    ],
)


def read_csv(path):
    """Reads one benchmark. Returns an empty list if it has not been run."""
    if not path.exists():
        print(f"skipped: {path} does not exist")
        return []
    with open(path) as file:
        rows = list(csv.DictReader(file))
    for row in rows:
        for key in ("triangles", "max_leaf", "threads", "width", "height", "computer_threads"):
            row[key] = int(row[key]) if row[key] else None
        for key in ("build_ms", "render_ms"):
            row[key] = float(row[key]) if row[key] else None
        row["version"] = (row["bvh"] == "true", row["tiles"] == "true")
        # A render with a wrong pixel would make its time meaningless.
        assert row["different_pixels"] == "0", f"{path} has a wrong image: {row}"
    return rows


def time_text(ms):
    if ms >= 100_000:
        return f"{ms / 60_000:.1f} min"
    if ms >= 1000:
        return f"{ms / 1000:.1f} s"
    return f"{ms:.0f} ms" if ms >= 10 else f"{ms:.1f} ms"


def speedup_text(ratio):
    return f"{ratio:,.0f}x" if ratio >= 10 else f"{ratio:.1f}x"


def new_chart(title, subtitle):
    figure, axes = plt.subplots(figsize=(7, 4.9), dpi=280)
    figure.subplots_adjust(left=0.11, right=0.95, top=0.8, bottom=0.145)
    figure.text(0.03, 0.94, title, fontsize=17, fontweight="bold", color=INK)
    figure.text(0.03, 0.885, subtitle, fontsize=11.5, color=GRAY)
    axes.spines[["top", "right", "left"]].set_visible(False)
    axes.spines["bottom"].set_color("#bbbbbb")
    axes.grid(axis="y", color=GRID, linewidth=0.8)
    axes.set_axisbelow(True)
    axes.tick_params(colors=GRAY, labelsize=12, length=0, pad=6)
    return figure, axes


def draw_line(axes, xs, ys, color, name):
    axes.plot(
        xs, ys, color=color, label=name, linewidth=2.2, marker="o", markersize=8.5,
        markeredgecolor="white", markeredgewidth=1.5, zorder=3, clip_on=False,
    )


def powers_of_two_axis(axes, values, label):
    axes.set_xscale("log", base=2)
    axes.xaxis.set_major_locator(FixedLocator(values))
    axes.xaxis.set_minor_locator(NullLocator())
    axes.xaxis.set_major_formatter(FuncFormatter(lambda x, _: f"{x:g}"))
    axes.set_xlabel(label, fontsize=12.5, color=INK)


def save(figure, path):
    figure.savefig(path, facecolor="white")
    plt.close(figure)
    print(f"wrote {path}")


def conditions(rows, computer):
    return f"{computer}, {rows[0]['width']}x{rows[0]['height']}, 1 ray per pixel"


def leaf_chart(rows, computer, out):
    figure, axes = new_chart(
        "Render time by BVH leaf size", f"{conditions(rows, computer)}, 1 thread"
    )
    for scene in SCENES:
        points = [(r["max_leaf"], r["render_ms"]) for r in rows if r["scene"] == scene]
        if points:
            draw_line(axes, *zip(*points), SCENE_COLORS[scene], f"{SCENE_NAMES[scene]} triangles")
    powers_of_two_axis(axes, sorted({r["max_leaf"] for r in rows}), "Most triangles in a leaf")
    axes.set_ylim(bottom=0)
    axes.yaxis.set_major_formatter(FuncFormatter(lambda y, _: f"{y:,.0f}"))
    axes.set_ylabel("Render time (ms)", fontsize=12.5, color=INK)
    axes.legend(frameon=False, fontsize=12, labelcolor=INK, loc="lower right")
    figure.subplots_adjust(left=0.135)
    save(figure, out / "leaf_size.png")


def thread_chart(rows, computer, cores, out):
    figure, axes = new_chart(
        "Speedup by number of threads",
        f"{conditions(rows, computer)}, BVH with leaf size {rows[0]['max_leaf']}",
    )
    threads = sorted({r["threads"] for r in rows})
    highest = 1
    for scene in SCENES:
        mine = [r for r in rows if r["scene"] == scene]
        if mine:
            one_thread = next(r["render_ms"] for r in mine if r["threads"] == 1)
            speedups = [one_thread / r["render_ms"] for r in mine]
            highest = max(highest, *speedups)
            name = f"{SCENE_NAMES[scene]} triangles"
            draw_line(axes, [r["threads"] for r in mine], speedups, SCENE_COLORS[scene], name)

    # The best possible result is n times faster with n threads. It stops at
    # the number of threads the processor can really run at the same time.
    most = min(threads[-1], rows[0]["computer_threads"])
    ideal = [most ** (i / 100) for i in range(101)]
    axes.plot(ideal, ideal, color=GRAY, linewidth=1.5, dashes=(5, 3.5), zorder=2, label="Ideal")
    if cores:
        axes.axvline(cores, color="#bbbbbb", linewidth=1, zorder=1)
        axes.text(cores * 0.96, 0.02 * highest, f"{cores} cores", ha="right", fontsize=11.5, color=GRAY)
    powers_of_two_axis(axes, threads, "Threads")
    axes.set_ylim(0, max(highest * 1.12, min(most, highest * 1.5)))
    axes.yaxis.set_major_formatter(FuncFormatter(lambda y, _: f"{y:g}x"))
    axes.set_ylabel("Times faster than 1 thread", fontsize=12.5, color=INK)
    axes.legend(frameon=False, fontsize=12, labelcolor=INK, loc="upper left")
    save(figure, out / "threads.png")


def version_chart(rows, computer, out):
    figure, axes = new_chart(
        "Render time of the four versions",
        f"{conditions(rows, computer)}, up to {max(r['threads'] for r in rows)} threads, log scale",
    )
    for version, (name, color) in VERSIONS.items():
        mine = [r for r in rows if r["version"] == version]
        if not mine:
            continue
        draw_line(axes, [r["triangles"] for r in mine], [r["render_ms"] for r in mine], color, name)
        last = mine[-1]
        axes.annotate(
            f"{name}\n{time_text(last['render_ms'])}", (last["triangles"], last["render_ms"]),
            xytext=(12, 0), textcoords="offset points", va="center", fontsize=12, color=INK,
            linespacing=1.25,
        )
    axes.set_xscale("log")
    axes.set_yscale("log")
    axes.xaxis.set_major_locator(FixedLocator([r["triangles"] for r in rows]))
    axes.xaxis.set_minor_locator(NullLocator())
    axes.yaxis.set_minor_locator(NullLocator())
    axes.xaxis.set_major_formatter(FuncFormatter(lambda x, _: f"{x:,.0f}"))
    axes.yaxis.set_major_formatter(
        FuncFormatter(lambda y, _: f"{y / 1000:,g} s" if y >= 1000 else f"{y:g} ms")
    )
    axes.set_xlabel("Triangles in the scene", fontsize=12.5, color=INK)
    figure.subplots_adjust(left=0.13, right=0.765)
    save(figure, out / "versions.png")


def version_table(rows, computer, out):
    """Writes the numbers behind version_chart, for the README and poster."""
    lines = [
        f"{conditions(rows, computer)}, up to {max(r['threads'] for r in rows)} threads.",
        "Each time is the median of the runs. In brackets: times faster than the original.",
        "",
        "| Triangles | " + " | ".join(name for name, _ in VERSIONS.values()) + " |",
        "|---:" * (len(VERSIONS) + 1) + "|",
    ]
    for scene in SCENES:
        times = {r["version"]: r["render_ms"] for r in rows if r["scene"] == scene}
        if not times:
            continue
        original = times.get((False, False))
        cells = [SCENE_NAMES[scene]]
        for version in VERSIONS:
            if version not in times:
                cells.append("not run")
            elif version == (False, False) or original is None:
                cells.append(time_text(times[version]))
            else:
                faster = speedup_text(original / times[version])
                cells.append(f"{time_text(times[version])} ({faster})")
        lines.append("| " + " | ".join(cells) + " |")
    path = out / "versions.md"
    path.write_text("\n".join(lines) + "\n")
    print(f"wrote {path}")


def heatmap_figure(csv_path, images, out):
    """Puts the heatmaps next to each other with a scale for their colors."""
    if not csv_path.exists():
        print(f"skipped: {csv_path} does not exist")
        return
    with open(csv_path) as file:
        rows = {row["scene"]: row for row in csv.DictReader(file)}
    row = rows["1m"]
    triangles = int(row["triangles"])
    tests = float(row["bvh_box_tests_average"]) + float(row["bvh_triangle_tests_average"])

    figure = plt.figure(figsize=(12, 6.2), dpi=200)
    panels = [
        ("heatmap_1m_linear.png", "Without the BVH", f"{triangles:,} tests for every pixel"),
        ("heatmap_1m_bvh.png", "With the BVH", f"{tests:.0f} tests for the average pixel"),
    ]
    for i, (name, title, subtitle) in enumerate(panels):
        left = 0.02 + 0.497 * i
        axes = figure.add_axes([left, 0.19, 0.463, 0.672])
        axes.imshow(Image.open(images / name))
        axes.axis("off")
        figure.text(left, 0.94, title, fontsize=22, fontweight="bold", color=INK)
        figure.text(left, 0.88, subtitle, fontsize=18, color=GRAY)

    # log_film colors a pixel by ln(tests) / ln(triangles).
    scale = figure.add_axes([0.02, 0.135, 0.96, 0.033])
    scale.imshow([[i / 511 for i in range(512)]], aspect="auto", cmap=HEAT, extent=(0, 1, 0, 1))
    ticks = [10**n for n in range(7) if 10**n <= triangles]
    scale.set_xticks([math.log(t) / math.log(triangles) for t in ticks])
    scale.set_xticklabels([f"{t:,}" for t in ticks], fontsize=17, color=GRAY)
    scale.get_xticklabels()[0].set_ha("left")
    scale.get_xticklabels()[-1].set_ha("right")
    scale.set_yticks([])
    scale.spines[:].set_visible(False)
    scale.tick_params(length=0)
    figure.text(
        0.02, 0.015, "Box and triangle tests for one camera ray (log scale)", fontsize=17, color=INK
    )
    save(figure, out / "heatmap.png")


def cracks_figure(images, out):
    """Circles the wrong pixels and enlarges them before and after the fix."""
    before = Image.open(images / "cracks_before.png").convert("RGB")
    after = Image.open(images / "cracks_after.png").convert("RGB")
    pixels = [(416, 571), (910, 446)]
    size = 11  # pixels on each side of the wrong one

    figure = plt.figure(figsize=(12, 5.0), dpi=200)
    main = figure.add_axes([0.015, 0.02, 0.4933, 0.888])
    main.imshow(before)
    main.axis("off")
    figure.text(0.015, 0.935, "Rays slip between triangles", fontsize=21, fontweight="bold", color=INK)
    for i, (x, y) in enumerate(pixels):
        main.add_patch(Circle((x, y), 22, fill=False, edgecolor="white", linewidth=2.5))
        main.text(x, y - 32, "AB"[i], color="white", fontsize=19, fontweight="bold", ha="center")
        for j, (image, title) in enumerate([(before, "Before"), (after, "After")]):
            axes = figure.add_axes([0.53 + 0.234 * j, 0.478 - 0.458 * i, 0.2, 0.43], anchor="NW")
            axes.imshow(image.crop((x - size, y - size, x + size, y + size)), interpolation="nearest")
            axes.axis("off")
            axes.text(0.7, 2.6, "AB"[i], color="white", fontsize=19, fontweight="bold")
            if i == 0:
                figure.text(0.53 + 0.234 * j, 0.935, title, fontsize=21, fontweight="bold", color=INK)
    save(figure, out / "cracks.png")


def main():
    parser = argparse.ArgumentParser(description=__doc__.split("\n")[0])
    parser.add_argument("results", type=Path, help="folder with the benchmark CSV files")
    parser.add_argument("computer", help="name of the processor the benchmarks ran on")
    parser.add_argument("--cores", type=int, help="mark this many cores on the thread chart")
    options = parser.parse_args()

    project = Path(__file__).resolve().parent.parent
    figures = project / "figures"
    out = figures / options.results.name
    out.mkdir(parents=True, exist_ok=True)
    plt.rcParams["font.family"] = ["Arial", "DejaVu Sans"]

    if rows := read_csv(options.results / "leaf.csv"):
        leaf_chart(rows, options.computer, out)
    if rows := read_csv(options.results / "threads.csv"):
        thread_chart(rows, options.computer, options.cores, out)
    if rows := read_csv(options.results / "combos.csv"):
        version_chart(rows, options.computer, out)
        version_table(rows, options.computer, out)
    heatmap_figure(project / "results" / "heatmap.csv", project / "images", figures)
    cracks_figure(project / "images", figures)


if __name__ == "__main__":
    main()
