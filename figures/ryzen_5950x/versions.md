AMD Ryzen 9 5950X, 256x192, 1 ray per pixel, up to 32 threads.
Each time is the median of the runs. In brackets: times faster than the original.

| Triangles | Original | Threads only | BVH only | BVH + threads |
|---:|---:|---:|---:|---:|
| 1,000 | 514 ms | 40 ms (13x) | 33 ms (16x) | 2.5 ms (204x) |
| 100,000 | 51.3 s | 4.1 s (13x) | 53 ms (977x) | 3.7 ms (13,763x) |
| 1,000,000 | 9.0 min | 42.7 s (13x) | 68 ms (7,934x) | 4.2 ms (127,482x) |
