# Before and after

Version 0.1 shrank the picture to 50 columns and matched the colors. The result followed the picture closely, but an earring of 6,000 beads cannot be worn. Version 0.2 starts from the object: an earring has at most 15 columns and 30 rows, and the engine decides what deserves a bead.

![The four sample drawings, then version 0.1, Recognition, Silhouette and Colors](images/comparison.png)

From left to right for each subject: the picture, version 0.1, Recognition, Silhouette, Colors. Every version is drawn at the same height here, so the beads of version 0.1 look tiny.

## Brick stitch earrings

| Subject | Version | Grid | Beads | Colors | Color areas | Single beads | Symmetry |
| --- | --- | --- | ---: | ---: | ---: | ---: | ---: |
| Nutcracker | 0.1 | 50 × 192 | 6,378 | 16 | 68 | 7 | 0.73 |
| | Recognition | 11 × 30 | 233 | 6 | 26 | 8 | 1.00 |
| | Silhouette | 8 × 30 | 161 | 4 | 6 | 0 | 1.00 |
| | Colors | 9 × 30 | 183 | 6 | 9 | 0 | 1.00 |
| Cat | 0.1 | 50 × 65 | 2,380 | 15 | 44 | 12 | 0.87 |
| | Recognition | 15 × 19 | 215 | 6 | 10 | 4 | 1.00 |
| | Silhouette | 15 × 19 | 208 | 3 | 4 | 0 | 1.00 |
| | Colors | 15 × 19 | 206 | 3 | 4 | 0 | 1.00 |
| Owl | 0.1 | 50 × 88 | 3,323 | 13 | 42 | 9 | 1.00 |
| | Recognition | 15 × 24 | 281 | 6 | 16 | 4 | 1.00 |
| | Silhouette | 15 × 26 | 295 | 2 | 4 | 0 | 1.00 |
| | Colors | 15 × 25 | 284 | 5 | 14 | 0 | 1.00 |
| Robin | 0.1 | 50 × 42 | 1,041 | 9 | 16 | 2 | 0.50 |
| | Recognition | 15 × 14 | 112 | 4 | 4 | 1 | 0.54 |
| | Silhouette | 15 × 13 | 95 | 3 | 3 | 0 | 0.58 |
| | Colors | 15 × 13 | 102 | 3 | 3 | 0 | 0.57 |

## Loom

| Subject | Version | Grid | Beads | Colors | Color areas | Single beads | Symmetry |
| --- | --- | --- | ---: | ---: | ---: | ---: | ---: |
| Nutcracker | 0.1 | 50 × 126 | 6,300 | 15 | 68 | 3 | 0.73 |
| | Recognition | 15 × 27 | 405 | 5 | 27 | 10 | 1.00 |
| | Silhouette | 12 × 30 | 360 | 4 | 11 | 0 | 1.00 |
| | Colors | 14 × 30 | 420 | 5 | 14 | 0 | 1.00 |

A loom piece has no hole, so the background is filled with beads and counted.

## How to read it

- **Color areas** are groups of touching beads of the same color. Fewer areas means fewer thread changes and a clearer drawing.
- **Single beads** have no neighbor of their color. Recognition keeps a few on purpose, for an eye or a button.
- **Symmetry** is the share of beads identical to their mirror image. The robin is seen from the side, so it must not become symmetric.

## Faces

A face is drawn the way a beader would draw it. Once the two eyes are found, the nose, the mouth and the cheeks are looked for at their usual places and placed on the axis of the face, cheeks in mirror. Their colors are added to the palette when they are missing, so a pink nose stays pink. Shading and outlines are flattened first, so that shadows do not become beads.

## Photos of finished beadwork

A photo of real beadwork is not redrawn. Perlune notices the regular grid of beads and offers to read the pattern bead by bead. On a penguin earring woven from a hand-drawn chart of 199 beads, the reading agrees with the chart on 90 % of the cells. The metal hook and the parts removed while isolating the work account for most of the difference.

## What remains hard

- Very thin parts disappear at this size, such as the legs of the robin.
- Hands and other small limbs become plain blobs. A mitten needs about four beads to show a thumb.
- On the owl, the round eyes become angular: a pupil only has a few beads.
- A subject without a clear outline gives a poor earring, whatever the style. The larger brooch or free formats suit it better.

The limits, the number of colors, the symmetry and the difference between styles are checked by `crates/core/tests/miniature.rs`.
