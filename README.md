<p align="center">
  <img src="docs/images/banner.png" alt="Perlune, with its woven moon logo and three bead patterns on a night sky" width="100%">
</p>

<h1 align="center">Perlune</h1>

<p align="center">
  <strong>Turn any picture into a bead pattern you can actually weave.</strong><br>
  Real Miyuki Delica references, exact quantities, no internet connection.
</p>

<p align="center">
  <a href="https://github.com/Kitsoune/perlune/actions/workflows/ci.yml"><img src="https://github.com/Kitsoune/perlune/actions/workflows/ci.yml/badge.svg" alt="Tests"></a>
  <a href="https://github.com/Kitsoune/perlune/releases/latest"><img src="https://img.shields.io/github/v/release/Kitsoune/perlune?color=9A1B43" alt="Latest release"></a>
  <img src="https://img.shields.io/badge/platform-Windows-202648" alt="Windows">
  <img src="https://img.shields.io/badge/Rust-2024-202648?logo=rust" alt="Rust 2024">
  <a href="LICENSE"><img src="https://img.shields.io/badge/license-MIT-202648" alt="MIT license"></a>
</p>

My mother makes brooches out of tiny glass beads. Customers hand her a photo and ask for it in beads. Drawing the chart by hand takes hours, and image generators invent half beads, impossible gradients and colors nobody sells.

Perlune computes the chart instead. Every cell is a bead that exists, sits where the thread can hold it, and is counted. And since an earring only has about 200 beads, it spends them on what makes the subject recognizable.

<p align="center">
  <img src="docs/images/demo.gif" alt="A drawing of a nutcracker becomes an earring pattern in Perlune" width="100%">
</p>

## What it does

<p align="center">
  <img src="docs/images/home.png" alt="The home screen of Perlune" width="100%">
</p>

- **Two ways to create.** Turn a picture into a pattern, or draw your own on a blank brick stitch or loom grid, bead by bead.
- **Starts from the object.** Earrings up to 15 × 30 beads, bracelets, brooches in three sizes, or your own dimensions.
- **Finds the subject.** Automatic detection, then brush, eraser, lasso, polygon, magic wand and area tools to correct it.
- **Keeps the essentials.** Outline, eyes and key details, with few colors. Three styles side by side, and a manual mode.
- **Uses real beads.** 1,288 Miyuki Delica 11/0 references, only the beads you own, or a collection of your choice.
- **Reads finished work.** Give it a photo of beadwork and it recovers an editable pattern bead by bead, even from the normal creation path, with your help when the photo is hard to read.
- **Lets you retouch.** Brush, fill, picker, selection, eraser, replace a color everywhere, undo.
- **Checks the weave.** Perlune warns you when a bead has no thread to hang from, and tells you which row to start with.
- **Counts for you.** Beads and grams per reference, and what is missing from your stock.
- **Prints cleanly.** A4 PDF with symbols, split over several pages when needed, plus row by row reading.

The interface is in French, and switches to English in one click. Everything runs on your computer. No account, no server, nothing sent. If you turn it on, Discord can show that you are working on a pattern, never which one.

## Small patterns that stay recognizable

<p align="center">
  <img src="docs/images/comparison.png" alt="Four drawings, the result of version 0.1, then the three styles of version 0.2" width="100%">
</p>

For each subject, from left to right: the drawing, version 0.1, then the Recognition, Silhouette and Colors styles. The nutcracker went from 6,378 beads to 233. The [full measurements](docs/comparison.md) also say what remains hard.

## Two techniques, two patterns

<p align="center">
  <img src="docs/images/techniques.png" alt="The same nutcracker in brick stitch and on a loom" width="100%">
</p>

| Brick stitch | Bead loom |
| --- | --- |
| Beads stand upright, staggered by half a bead | Beads lie down, aligned in rows and columns |
| The work can take any outline, ideal for brooches | The work is a rectangle, ideal for bracelets |
| Row lengths vary | Every cell holds a bead |

A Delica bead is wider than it is long, and the two techniques turn it by a quarter. Perlune converts the picture separately for each one, so your circle stays round.

## Install

1. Download `Perlune-x.y.z-setup.exe` from the [latest release](https://github.com/Kitsoune/perlune/releases/latest).
2. Open it. No administrator rights are needed.

Perlune runs on 64-bit Windows 10 and 11. Nothing else has to be installed.

There is also a portable version: a single file, nothing to install. The files are not code-signed, so Windows may show a blue warning the first time. Choose **More info**, then **Run anyway**.

## Use

<p align="center">
  <img src="docs/images/editor.png" alt="The pattern editor" width="100%">
</p>

**From a picture**

1. **Choose** what you want to make.
2. **Add a picture** and correct the selection if needed.
3. **Pick** the result you like best, then retouch it and print it.

**Free drawing**

1. **Choose** the technique and the size in beads, or start from earrings, a brooch or a bracelet.
2. **Add colors** from your bead library and paint the grid with the brush, the fill and the eraser.
3. **Save, print or export** it like any other pattern.

<p align="center">
  <img src="docs/images/drawing.png" alt="Drawing a pattern by hand on a blank grid" width="100%">
</p>

The wheel zooms, the right button moves the view, `Ctrl+Z` undoes.

## Build from source

You need [Rust](https://rustup.rs/) 1.95 or later.

```sh
git clone https://github.com/Kitsoune/perlune
cd perlune
cargo run --release
```

Run the tests with `cargo test --workspace`. The README pictures come from the real application:

```sh
PERLUNE_GALLERY=some/folder cargo test -p perlune --test ui -- --ignored
```

## How it works

| Crate | Content |
| --- | --- |
| `perlune-core` | Weave geometry, CIEDE2000 color matching, conversion, selection, beadwork reading, project files |
| `perlune-export` | PDF, PNG and CSV |
| `perlune-vision` | Finds the subject of a picture with a small local neural network |
| `perlune-presence` | Optional Discord activity |
| `perlune` | Desktop interface built with [egui](https://github.com/emilk/egui) |

The [architecture notes](docs/architecture.md) explain the conversion step by step. The [file format](docs/file-format.md) is plain JSON.

## Good to know

Miyuki does not publish RGB values. The colors come from the official product photos and remain approximate, especially for metallic and AB beads. When a shade matters, compare with the real bead and correct its color in **My beads**.

Reading beadwork from a photo works best with a sharp picture taken from the front, at least 15 pixels per bead. Below that, Perlune says so and lets you align the beads by hand.

Finished sizes are estimates too. Thread and tension change them slightly.

## Roadmap

- Other Delica sizes (15/0, 10/0, 8/0), once reliable color data exists
- Peyote stitch
- A row by row guide on screen that remembers where you stopped
- Android, then the pattern shown over the work table: see the [feasibility study](docs/augmented-reality.md)

## Contribute

Bug reports and ideas are welcome in the [issues](https://github.com/Kitsoune/perlune/issues). If a bead color looks wrong, a daylight photo next to white paper helps a lot.

For code, please run `cargo fmt`, `cargo clippy --workspace --all-targets` and `cargo test --workspace` before opening a pull request. Changes to the conversion need a test.

## Releases

Each [release](https://github.com/Kitsoune/perlune/releases) comes with an installer, a portable executable, checksums and notes. The full history is in the [changelog](CHANGELOG.md).

## License

[MIT](LICENSE) for the code. Bead colors are adapted from [craft-color-codes](https://github.com/makebead/craft-color-codes) by [MakeBead](https://makebead.com/), CC BY 4.0. Fonts, icons and pictures are credited in [NOTICE.md](NOTICE.md).

Miyuki and Delica are trademarks of their owner. Perlune is an independent project.
