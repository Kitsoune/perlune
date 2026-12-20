# Architecture

Perlune is a Cargo workspace with three crates.

| Crate | Role | Depends on a screen or an operating system |
| --- | --- | --- |
| `perlune-core` | Weave geometry, color science, conversion, editing, bead library, project files | No |
| `perlune-export` | PNG, PDF and CSV output | No |
| `perlune` | Desktop interface | Yes |

The first two crates hold everything an Android version would reuse.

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

1. **Sampling.** Each bead reads the exact part of the picture it will cover, averaged in linear light. When that part holds two distinct tones, the bead takes one of them instead of a blend, which avoids muddy fringes. A thin line wins over its surroundings when it stands out.
2. **Calming.** Texture is flattened between neighboring beads of similar color. Edges stop it.
3. **Choosing references.** The palette is picked directly among real beads, never computed first and matched afterwards. A greedy search followed by swaps minimizes the squared CIEDE2000 difference. Rare colors weigh more than their area, so an eye is not lost in a background. The search stops early when one more color would barely help.
4. **Placing beads.** Each bead balances color accuracy against agreement with its neighbors. Isolated beads are removed unless they contrast strongly with what surrounds them.
5. **Making it stitchable.** In brick stitch a bead hangs from the thread between two beads of the previous row. Beads with no such thread are supported or removed.

Dithering replaces step 4 when the user asks for it. Its error spreads along the real neighbors of each weave.

## Stitchability checks

The check starts from the longest row, as a beader would, and walks up and down.

- **Loose beads:** a group of beads without any thread bridge under it. Reported as a problem.
- **Wide overhang:** a row that grows by more than one bead at once. Feasible, reported as a remark.
- **Split row:** a row in several pieces. Feasible with separate threads, reported as a remark.
- **Empty loom cell:** reported as a problem.

## Sources

- Delica 11/0 size: [beadaholique.com](https://beadaholique.com/blogs/techniques-guides/seed-bead-size-chart), [artbeads.com](https://artbeads.com/blog/seed-bead-size-reference/)
- Beads per gram (193 on average for 11/0): [artbeads.com](https://artbeads.com/blog/how-many-beads-per-gram-and-inch/)
- Brick stitch increases and decreases: [artbeads.com](https://artbeads.com/design-studio/how-to-brick-stitch/)
- Warp threads, one more than the beads across: [firemountaingems.com](https://www.firemountaingems.com/learn/categories/essential-resources/how-tos/F407-video-tutorial-with-instructions.html)
- Colors: see [NOTICE.md](../NOTICE.md)
