# Feasibility study: the pattern over the work table

The idea: hold a phone above the work and see the pattern on top of it. This is not part of the current version.

## The difficulty is scale

A Delica 11/0 bead is 1.6 mm wide. To point at the right bead, the overlay must stay within about half a bead, **0.8 mm**. Most augmented reality apps place furniture, where an error of a centimeter goes unnoticed.

## Options

| Approach | Verdict |
| --- | --- |
| ARCore plane detection | Not suitable alone. Google lists "[flat surfaces without texture, such as a white desk](https://developers.google.com/ar/design/environment/definition)" among its limitations, and a bead mat is exactly that |
| ARCore Augmented Images | Worth testing with a printed sheet as the reference image |
| Printed markers and a homography | **Recommended.** Four printed markers around the work give the exact position of the plane in every frame, without relying on the phone's motion tracking |
| Real projection with a small projector | Needs hardware, and hands cast shadows |

## Recommended design

1. Perlune prints a frame with four corner markers at a known distance, at actual size.
2. The phone stands on a fixed support, which frees both hands and removes most of the shake.
3. Each frame, the app finds the markers, computes the homography from pattern millimeters to camera pixels and draws the grid with adjustable transparency.
4. The app highlights one row at a time. This is easier to follow than the whole pattern and tolerates a small error.

## What is ready

- `Grid::bead_rect_mm` gives every bead in real millimeters, which is the input a homography needs.
- `perlune-core` has no dependency on the desktop, a window or a graphics library.
- The PDF export already prints at actual size.

## What must be proven first

A prototype of one to two weeks should answer these questions before any product work:

- Is the error below 0.8 mm at 30 cm, over a 15 cm piece, on a mid-range phone?
- Do markers stay visible with hands in the frame?
- Is following one row on a screen really faster than the printed chart? Only a beader can tell.

If the first answer is no, a row-by-row reading mode on the phone, without any camera, would bring most of the benefit.
