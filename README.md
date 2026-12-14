# Ray Tracing a Million Triangles: BVH and Multithreading

CS 116A final project (option F, rendering performance) by Tejas Manjunatha.
Instructor: Kevin M. Smith.

![A desert of 1,000,000 triangles](images/hero.png)

My course ray tracer tested every triangle in the scene for every ray. That is
fine for 1,000 triangles and hopeless for 1,000,000. This project makes it fast
in two ways and measures how much each one helps, alone and together:

1. **A bounding volume hierarchy (BVH)**: a tree of boxes around the triangles.
   A ray that misses a box skips everything inside it.
2. **Multithreading**: the image is split into 16x16 pixel tiles that are shared
   out among the processor's threads.

Neither one changes the picture. The benchmarks compare the image from every
version with the others and report any pixel that differs.

**Video:** _link to be added_ · **Poster:** [poster/poster.pdf](poster/poster.pdf)

## Build and run

You need [Rust](https://rustup.rs) 1.88 or newer. Nothing else has to be
downloaded: the scene is built by the program.

```
git clone https://github.com/Tejas-Manjunatha/CS_116_A_Final_Project
cd CS_116_A_Final_Project
cargo run --release -- 1m
```

This renders the 1,000,000 triangle scene to `images/desert_1m_bvh.png`. Always
use `--release`; a debug build is many times slower.

To see the difference, render the smallest scene the original way and the fast
way. The images are the same and only the times differ:

```
cargo run --release -- 1k --linear --single
cargo run --release -- 1k
```

| Option | Meaning |
|---|---|
| `1k`, `100k` or `1m` | Which version of the scene to render |
| `--linear` | Test every triangle instead of using the BVH |
| `--single` | One thread and no tiles |
| `--leaf <n>` | Most triangles in a BVH leaf (default 4) |
| `--threads <n>` | Number of threads (default: all of them) |
| `--width <n>` | Image width; the height is 3/4 of it (default 1024) |
| `--samples <n>` | n x n rays per pixel for smooth edges (default 1) |

`--linear --single` together are the original renderer. Run the program with no
options to see every command. `cargo test --release` runs the tests.

## How it works

**Lectures this builds on:** Bounding Volume Hierarchies, Meshes, and Mesh
Rendering.

| What | Where |
|---|---|
| Ray/box slab test | `Node::slab_test` in [src/bvh.rs](src/bvh.rs) |
| Building the tree by median split | `Bvh::build` and `Bvh::add_node` in [src/bvh.rs](src/bvh.rs) |
| Walking the tree, nearest box first | `Bvh::traverse` in [src/bvh.rs](src/bvh.rs) |
| Ray/triangle test and shading normals | `Triangle::hit` in [src/polymesh.rs](src/polymesh.rs) |
| Searching a mesh with or without the BVH | `PolyMesh::search` in [src/polymesh.rs](src/polymesh.rs) |
| Original render loop | `render` in [src/render.rs](src/render.rs) |
| Tiles and threads | `render_tiles` in [src/render.rs](src/render.rs) |
| Benchmarks | [src/bench.rs](src/bench.rs) |
| Counting tests per pixel | [src/heatmap.rs](src/heatmap.rs) |
| The desert scene and its models | [src/desert.rs](src/desert.rs), [src/models.rs](src/models.rs), [src/noise.rs](src/noise.rs) |

**The box test.** A box is the overlap of three slabs, one for each axis, where
a slab is the space between two parallel planes. For each axis, the ray enters
the slab at one distance and leaves it at another:

```
t = (plane - origin) / direction
```

The ray is inside the box only while it is inside all three slabs, so it hits
the box if the *last* entry comes before the *first* exit.

**Building the tree.** The triangles in a box are split into two equal halves
along the axis where they are most spread out. This repeats until a box holds no
more than the leaf size. The ground in the largest scene has 223,168 triangles,
and halving them 16 times is enough to get down to 4.

**Walking the tree.** At each split the ray goes into the nearer box first and
saves the other for later. If it finds a hit that is closer than the saved box,
that box is skipped.

**Threads.** Tiles take very different amounts of time: sky is quick, a cactus is
not. Dividing them up evenly in advance would leave some threads idle, so a
thread that runs out of tiles takes some from another thread (work stealing,
from the rayon library).

Each of the 12 objects in the scene has its own tree. This project uses the
median split only. The surface area heuristic, which picks splits by estimated
cost, is the natural next step and is not implemented.

## Is the fast version correct?

- Every benchmark compares its images pixel by pixel and reports how many pixels
  differ: the four versions with each other, every leaf size, and every number of
  threads. The count is in the `different_pixels` column of the CSV files, and it
  must be 0. (Colors may differ by 0.0001 of full brightness. A ray that hits
  exactly on the edge between two triangles can get its color from either one.)
- A test fires rays at the scene and checks that the BVH finds the same hits as
  testing every triangle (`bvh_matches_linear_search` in `src/desert.rs`).
- Other tests cover rays parallel to a box, rays lying exactly in one of its
  sides, flat boxes, rays that start inside, triangles with no area, and tiles cut
  off by the edge of the image.

## Results

Measured on an AMD Ryzen 9 5950X (16 cores, 32 threads).

**Time to render one image, and how many times faster than the original:**

| Triangles | Original | Threads only | BVH only | BVH + threads |
|---:|---:|---:|---:|---:|
| 1,000 | 514 ms | 40 ms (13x) | 33 ms (16x) | 2.5 ms (204x) |
| 100,000 | 51.3 s | 4.1 s (13x) | 53 ms (977x) | 3.7 ms (13,763x) |
| 1,000,000 | 9.0 min | 42.7 s (13x) | 68 ms (7,934x) | 4.2 ms (127,482x) |

Conditions: 256x192 pixels, 1 ray per pixel, 1 light with shadows, BVH leaf size 4,
and 32 threads for the versions with threads. Each time is the median of up to 5
runs; the original on 1,000,000 triangles ran once. No image had a wrong pixel.

![Render time of the four versions](figures/ryzen_5950x/versions.png)

- **The BVH matters most, and more so for bigger scenes.** With 1,000 times more
  triangles the original takes 1,052 times as long, but the BVH version only 2.1
  times as long.
- **Threads help by about the same factor at every size**, about 13 times.
- **Building the BVH is cheap**: 0.11 seconds for 1,000,000 triangles.

**Number of threads** (1024x768, 1 ray per pixel, BVH with leaf size 4):

![Speedup by number of threads](figures/ryzen_5950x/threads.png)

On the largest scene, 8 threads are 7.5 times faster than 1, and 16 threads, one for
each core, are 11.7 times faster. With 32 threads every two share a core, so doubling
the threads again only brings it to 15.3 times.

**Leaf size** (1024x768, 1 ray per pixel, 1 thread):

![Render time by BVH leaf size](figures/ryzen_5950x/leaf_size.png)

Leaf sizes 2 and 4 are the fastest, within 2.2% of each other on every scene. The
default is 4 because it needs about half as many boxes. Smaller leaves mean more
boxes to test, and bigger ones mean more triangles.

**On a second computer.** An Apple M2 Pro (6 fast and 4 slow cores) gives the same
picture: on the largest scene the BVH is 5,604 times faster than the original, 10
threads are 6.4 times faster, and both together are 40,927 times faster. Its
[results](results/m2_pro) and [charts](figures/m2_pro) are included.

### Why the BVH helps

Each pixel is colored by how many box and triangle tests its camera ray needed.

![Tests per pixel with and without the BVH](figures/heatmap.png)

## Images

All are in [images/](images) at full size.

| Image | What it shows |
|---|---|
| `hero.png` | 1,000,000 triangles, 2048x1536, 16 rays per pixel |
| `desert_100k_linear.png`, `desert_100k_bvh.png` | Before and after: the same picture without and with the BVH |
| `heatmap_1m_linear.png`, `heatmap_1m_bvh.png` | Before and after: the work behind each pixel |
| `heatmap_1m_bvh_detail.png` | The same as `heatmap_1m_bvh.png` with a scale that shows more detail |
| `cracks_before.png`, `cracks_after.png` | The bug below and its fix |

### A bug and its fix

![Bright specks where rays slip between triangles](figures/cracks.png)

Bright specks showed up on the ground. A ray that hits the edge shared by two
triangles should hit one of them, but rounding can put it just outside both. It
then passes through the ground and shows the sky. The fix lets a hit count when
it is outside a triangle by up to 0.0001 of the triangle's size, which closes the
gaps and is far too small to see. The boxes of the BVH are enlarged to match;
otherwise they would skip those hits and bring the specks back
(`EDGE_TOLERANCE` and `triangle_box` in [src/polymesh.rs](src/polymesh.rs)).

## Making everything again

```
cargo run --release -- hero       # images/hero.png
cargo run --release -- heatmap    # images/heatmap_*.png, results/heatmap.csv
cargo run --release -- cracks     # images/cracks_*.png
cargo run --release -- 100k --linear
cargo run --release -- 100k
```

Benchmarks, with one folder of results for each computer:

```
cargo run --release -- bench all --out results/ryzen_5950x
```

Close other programs first. Most of the time goes to the original renderer on
the largest scene. Every measurement is the median of 5 runs, but stops repeating
once a minute has been spent on it. Only rendering is timed; building the BVH is
timed separately, and saving the image is not counted.

Charts (needs Python with `pip install matplotlib pillow`):

```
python3 scripts/make_figures.py results/ryzen_5950x "AMD Ryzen 9 5950X" --cores 16
python3 scripts/make_diagrams.py
```

## Credits

The scene, including all models and colors, is generated by this program. There
are no third-party models, textures or environment maps. The colors of the
heatmaps are from matplotlib's "inferno" scale.

Libraries: [glam](https://crates.io/crates/glam) for vectors,
[image](https://crates.io/crates/image) for saving PNG files, and
[rayon](https://crates.io/crates/rayon) for the thread pool. The ray tracing, the
BVH and the division into tiles are my own code.

## References

Used in the code:

1. T. L. Kay and J. T. Kajiya, "Ray tracing complex scenes," *ACM SIGGRAPH
   Computer Graphics* 20(4), 269–278, 1986.
   [doi:10.1145/15886.15916](https://doi.org/10.1145/15886.15916).
   The slab test, and visiting the nearest box first.
2. M. Pharr, W. Jakob and G. Humphreys, *Physically Based Rendering*, 4th ed.,
   MIT Press, 2023, [chapter 7](https://pbr-book.org/4ed/Primitives_and_Intersection_Acceleration).
   Storing the tree as a flat list in depth-first order, so a left child always
   follows its parent.
3. T. Möller and B. Trumbore, "Fast, minimum storage ray-triangle intersection,"
   *Journal of Graphics Tools* 2(1), 21–28, 1997.
   [doi:10.1080/10867651.1997.10487468](https://doi.org/10.1080/10867651.1997.10487468).
   The ray/triangle test.

Background on choosing better splits, which this project does not implement:

4. J. Goldsmith and J. Salmon, "Automatic creation of object hierarchies for ray
   tracing," *IEEE Computer Graphics and Applications* 7(5), 14–20, 1987.
   [doi:10.1109/MCG.1987.276983](https://doi.org/10.1109/MCG.1987.276983).
   Building the tree automatically, and estimating its cost from the surface
   areas of the boxes.
5. J. D. MacDonald and K. S. Booth, "Heuristics for ray tracing using space
   subdivision," *The Visual Computer* 6(3), 153–166, 1990.
   [doi:10.1007/BF01911006](https://doi.org/10.1007/BF01911006).
   The surface area heuristic.
