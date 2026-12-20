# The `.perlune` file format

A `.perlune` file is a UTF-8 JSON document. It holds the pattern and, when it was made from a picture, the picture and the settings that produced it.

```json
{
  "format": "perlune-project",
  "version": 2,
  "pattern": {
    "grid": { "technique": "brick-stitch", "columns": 3, "rows": 2 },
    "palette": [
      { "code": "DB0010", "name": "Opaque Black", "color": "#131313" }
    ],
    "rows": [[0, null, 0], [0, 0]]
  },
  "source": {
    "settings": { "...": "..." },
    "image_base64": "...",
    "mask_base64": "..."
  }
}
```

| Field | Meaning |
| --- | --- |
| `technique` | `brick-stitch` or `loom` |
| `palette` | Complete copy of each reference used, so a pattern still opens after the bead library changes |
| `rows` | One list per row, top to bottom. A number is a position in `palette`, `null` is an empty cell |
| `source` | Optional. The picture is stored as JPEG, or as PNG when it has transparency |
| `mask_base64` | Optional. A gray PNG the size of the picture: white is kept, black is removed |

In brick stitch, every second row holds `columns - 1` beads and sits half a bead to the right.

## Compatibility

- Version 2 added the selection mask, the format of the object and new style names. Version 1 files are converted when opened: their background setting becomes a mask.
- `version` grows when an older Perlune could no longer read the file correctly. Newer files are refused with a clear message.
- Row lengths, palette positions and grid size are checked when a file is opened.
- Files are written to a temporary file first, then renamed, so an interrupted save never damages the previous version.
