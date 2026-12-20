# Architecture

Perlune is a Cargo workspace with five crates.

| Crate | Role | Depends on a screen or an operating system |
| --- | --- | --- |
| `perlune-core` | Weave geometry, color science, conversion, editing, bead library, project files | No |
| `perlune-export` | PNG, PDF and CSV output | No |
| `perlune-vision` | Finds the subject of a picture | No |
| `perlune-presence` | Optional Discord activity | Windows |
| `perlune` | Desktop interface | Yes |

The first three crates hold everything an Android version would reuse.

## Why Rust and egui

| Option | Strength | Reason it was not chosen |
| --- | --- | --- |
| **egui** | One small executable, GPU drawing, accessibility tree, scriptable interface tests | Chosen |
| Slint | Elegant declarative interface | The editor canvas, the heart of the app, would have to be drawn as an image |
| Iced | Clean architecture | No accessibility tree yet |
| Tauri | Web ecosystem | Adds a web view, a second language and a message layer for an app that is mostly a canvas |

Drawing uses OpenGL through `glow`, which runs on modest integrated graphics.

## Two weaves, two geometries

A Delica 11/0 bead is a cylinder, about 1.6 mm wide and 1.3 mm long. The two techniques do not place it the same way.

| | Brick stitch | Loom |
| --- | --- | --- |
| Hole direction | Vertical | Horizontal |
| Column pitch | 1.6 mm | 1.3 mm |
| Row pitch | 1.3 mm | 1.6 mm |
| Odd rows | Shifted by half a bead, one bead shorter | Aligned |
| Neighbors of a bead | 6 | 4 |
| Empty cells | Allowed, the work can have any outline | Not allowed |

`Grid` is the single source of truth for this geometry. Sampling, smoothing, dithering, filling, drawing and printing all go through it, so a pattern is never converted for one weave and displayed as the other.

## From picture to beads

A bead pattern is closer to an icon than to a small photo. An earring has about 200 beads, so the engine decides what deserves a bead instead of shrinking the picture.

1. **Isolating.** The subject is found by a small neural network that runs on the computer, then corrected with the selection tools. The picture is cropped to the subject, so every bead counts.
2. **Flattening.** Soft shadows, highlights and thin outlines are merged into the area they belong to, at a scale measured in beads. A shadow on a red coat stays red, a black outline does not become a row of black beads.
3. **Choosing references.** The palette is picked directly among real beads, never computed first and matched afterwards. A greedy search followed by swaps minimizes the squared CIEDE2000 difference, with a minimum distance between two chosen beads so that no two look alike.
4. **Labelling.** Every pixel receives one of these beads. From here on there are no more shades, only areas.
5. **Proportions.** Rows and columns where little changes are narrowed, busy ones are widened. A face gains beads, long legs lose some. The idea comes from axis-aligned image retargeting.
6. **Symmetry.** When the subject looks nearly the same on both sides of a vertical axis, both halves vote together.
7. **Voting.** Each bead takes the label that covers most of its area, with a bonus for contrast. The grid is tried at several offsets and the clearest one wins.
8. **Protecting details.** Small, contrasting, solid areas such as eyes are found beforehand and keep their beads even when they would lose the vote. When a pair of eyes is found, the face receives more beads, and the nose, mouth and cheeks are drawn on its axis.
9. **Making it stitchable.** In brick stitch a bead hangs from the thread between two beads of a neighboring row. Beads with no such thread are supported or removed.

| Style | Colors | Proportions | Details | Smallest area |
| --- | --- | --- | --- | --- |
| Recognition | Up to the limit of the format | Adapted | Protected | 2 beads |
| Silhouette | 4 at most | Kept | Ignored | 5 beads |
| Colors | Up to the limit of the format | Slightly adapted | Ignored | 4 beads |
| Manual | Your choice | Your choice | Your choice | 2 beads |
| Detailed | Up to the limit of the format | Kept | Sharp edges | 1 bead |

**Detailed** is the engine of the first version. It suits large free formats, and is the only one that can mix beads to imitate gradients.

See the [measurements before and after](comparison.md).

## From beadwork to pattern

1. A photo of finished work is recognized by the regularity of its beads, even when it is given to the normal creation path.
2. Thin gaps and highlights are extracted from the photo. Large color areas are ignored on purpose, they would hide the beads.
3. The picture is compared with shifted copies of itself. The shifts that match give the bead size, the tilt and the technique.
4. Several candidates are aligned on the photo. The one whose points fall best between the gaps wins.
5. Each bead is read in its center with a median, so that a highlight does not change its color.
6. The grid follows the weave, not the photo. Rows that look misaligned are reported, and so are beads whose color is uncertain.

When the photo is too small, blurred or seen at an angle, the confidence is low and the user sets the size, the tilt and the position by hand. Perspective is only corrected through a tilt and a slant. Loom work needs a sharper photo than brick stitch, about 18 pixels per bead, because the gaps between beads of a row are very thin.

## Stitchability checks

The check starts from the longest row, as a beader would, and follows the thread from row to row in both directions. A pompom hanging from a hat is therefore valid.

- **Loose beads:** a group of beads that no thread bridge connects to the rest. Reported as a problem.
- **Wide overhang:** a row that grows by more than one bead at once. Feasible, reported as a remark.
- **Split row:** a row in several pieces. Feasible with separate threads, reported as a remark.
- **Empty loom cell:** reported as a problem.

## Sources

- Delica 11/0 size: [beadaholique.com](https://beadaholique.com/blogs/techniques-guides/seed-bead-size-chart), [artbeads.com](https://artbeads.com/blog/seed-bead-size-reference/)
- Beads per gram (193 on average for 11/0): [artbeads.com](https://artbeads.com/blog/how-many-beads-per-gram-and-inch/)
- Brick stitch increases and decreases: [artbeads.com](https://artbeads.com/design-studio/how-to-brick-stitch/)
- Warp threads, one more than the beads across: [firemountaingems.com](https://www.firemountaingems.com/learn/categories/essential-resources/how-tos/F407-video-tutorial-with-instructions.html)
- Colors: see [NOTICE.md](../NOTICE.md)
