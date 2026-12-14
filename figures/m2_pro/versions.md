Apple M2 Pro, 256x192, 1 ray per pixel, up to 10 threads.
Each time is the median of the runs. In brackets: times faster than the original.

| Triangles | Original | Threads only | BVH only | BVH + threads |
|---:|---:|---:|---:|---:|
| 1,000 | 389 ms | 55 ms (7.1x) | 28 ms (14x) | 4.1 ms (95x) |
| 100,000 | 34.6 s | 5.0 s (6.9x) | 51 ms (684x) | 7.5 ms (4,614x) |
| 1,000,000 | 6.0 min | 56.2 s (6.4x) | 64 ms (5,604x) | 8.8 ms (40,927x) |
