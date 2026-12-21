# Changelog

All notable changes to Perlune are listed here. Versions follow [Semantic Versioning](https://semver.org/).

## [0.3.0] - 2026-12-21

### Added

- Free drawing: a blank brick stitch or loom grid sized in beads, with earrings, brooch and bracelet sizes as optional starting points. Colors come from the bead library, and the pattern is saved, reopened and exported like any other.
- The editor shows the empty places of a hand-drawn grid, and the Display menu can show or hide them.

### Changed

- The home screen offers two ways to create, from a picture or by drawing, with recent patterns, the bead library and pattern recovery below.
- The free format of the picture path now starts at 15 beads wide.

## [0.2.3] - 2026-12-21

### Changed

- When reading a photo of beadwork, a metal hook above or below the work is no longer read as beads.
- Reading corrects the exposure and the color cast of the photo using the white beads, so white stays white under warm, cool or dim light. The photo's own highlights limit how much it is brightened, so light gray beads in a work without white are no longer read as white.
- Shaded beads along the outline of the work are read as their real color instead of a darker one.
- The isolation step of the reading explains how to keep light beads on a light background.
- When two separate shapes of the same color touch, the smaller one keeps its beads, so a pompom stays visible next to a beard.
- Eyes up to four beads large keep a dark pupil, so a cat 15 beads wide no longer has blank green eyes.
- Slender parts sticking out of a subject, such as arms, keep their beads at small sizes, so a waving hand stays attached to its arm.
- Dark details at the very top of a subject, such as jewels on a crown, are no longer taken for eyes.
- Lone beads in a shade close to their neighbors take the neighbors' color, so shaded photos give fewer stray beads.
- The free format starts at 15 beads wide and brooches start at the small size (20 wide), instead of about 900 beads.

## [0.2.2] - 2026-12-20

### Added

- A visual identity drawn from the logo: night blue and violet, moon silver, and the Fraunces typeface for the name.
- A short opening animation: the moon is woven row by row, then the name appears. A click skips it.
- The settings show the version and the author, Kitsoune (KITS Progress Inc.).
- Thin parts that stick out, such as legs, keep at least one bead instead of vanishing.

### Changed

- New home screen with a night sky header.
- The README pictures and animation show the English interface.

## [0.2.1] - 2026-12-20

### Added

- A photo of finished beadwork given to the creation path is recognized, and Perlune offers to read its pattern bead by bead instead of redrawing it.
- Faces drawn like a beader would: eyes level, nose and mouth on the axis, cheeks in mirror, with their own colors.

### Changed

- Shadows, highlights and outlines are flattened before conversion, so they no longer turn into stray beads.
- Separate shapes, such as a pompom next to a beard, keep a gap between them.
- Colors keep their hue: a bright red no longer turns orange.
- Conversion is about twice as fast.

## [0.2.0] - 2026-12-20

### Added

- Formats for earrings (up to 15 × 30 beads), bracelets and brooches in three sizes, and a free format.
- New conversion made for small pieces: it keeps the outline, the eyes and the key details, balances front-facing subjects and gives more beads to the busy parts.
- Three styles that really differ (Recognition, Silhouette, Colors) and a manual mode.
- Bracelets with a repeated or centered motif and an adjustable length.
- Automatic subject detection, entirely on the computer.
- Selection tools: brush, eraser, lasso, polygon, connected area, magic wand, invert, undo and redo.
- Pattern recovery from a photo of finished beadwork, with manual alignment when the photo is hard to read.
- Preview at actual size.
- Optional Discord activity, off by default. It never shows a project name, a file or a pattern.

### Changed

- New home page and a three-step path: format, picture, motif.
- Patterns are now sized for the object, not for the picture.
- Project files use version 2 of the format. Older projects still open.

### Fixed

- Parts that hang from a row above, such as a pompom, are no longer reported as impossible to stitch.

## [0.1.1] - 2026-12-20

### Added

- Second display method, through DirectX 12, for computers without a working OpenGL driver.
- A clear message when the window cannot be displayed.

### Fixed

- Copy and paste in text fields.

## [0.1.0] - 2026-12-20

### Added

- Conversion of a photo or drawing into a bead pattern, in brick stitch or on a loom, each with its own geometry.
- Catalog of 1,288 Miyuki Delica 11/0 references, personal stock, custom references and collections.
- Three conversion styles to compare, plus custom settings.
- Framing, brightness, contrast and background removal.
- Pattern editor with brush, fill, picker, selection, eraser, color replacement, undo and redo.
- Checks that every bead can really be stitched.
- Export to printable PDF, PNG picture and bead list.
- Project files that keep the original picture and its settings.
- French and English interface.
