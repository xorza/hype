# What the order of the GPU costs

2026-12-26. `hype.gpu` on Vulkan, an integrated GPU of a laptop with 16 hardware threads, Mesa's driver. Each time is the least of 15, from the submission until it is
done, and twice the same within a tenth but for the first line.

By default each pass and dispatch waits for all before it, by a barrier over all memory. Within `overlap` none waits for another.

| What is submitted | in turn | overlapping |
|---|---|---|
| 200 dispatches of 1 group, which do next to nothing | 0.64 ms | 0.21 ms |
| 200 dispatches of 1 group with 1,000 rounds | 10.7 ms | 0.26 ms |
| 200 dispatches of 256 groups with 100 rounds | 3.6 ms | 2.3 ms |
| 200 dispatches of 4,096 groups with 200 rounds | 65 ms | 63 ms |
| 50 passes of 64 × 64 pixels, 20 draws each | 0.6 ms | 0.4 ms |
| 50 passes of 512 × 512 | 6.2 ms | 6.0 ms |
| 50 passes of 1,024 × 1,024 | 22 ms | 22 ms |

- A barrier costs 2 to 6 µs with what the GPU has to finish before it. A frame of 50 passes loses 0.2 ms.
- What fills the GPU by itself loses nothing. What uses a small part of it loses all that could have run beside it, 40 times in the second line, and that is what
  `overlap` is for.

## A pass recorded by several threads

The time to record a pass of draws that are each given 36 bytes, the least of 15:

| Draws | 1 part | 2 | 4 | 8 | 16 |
|---|---|---|---|---|---|
| 100 | 0.09 ms | 0.15 ms | 0.20 ms | 0.23 ms | 0.36 ms |
| 1,000 | 0.29 ms | 0.38 ms | 0.50 ms | 0.51 ms | 0.45 ms |
| 10,000 | 2.5 ms | 1.7 ms | 1.5 ms | 1.4 ms | 1.6 ms |
| 100,000 | 14.4 ms | 10.5 ms | 9.5 ms | 6.7 ms | 7.6 ms |

A draw takes 140 to 250 ns of one thread, and parts are worth it from some thousands of draws on.
