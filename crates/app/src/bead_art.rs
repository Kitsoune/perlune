use std::cell::RefCell;

use egui::epaint::Vertex;
use egui::{
    Align2, Color32, ColorImage, Context, FontId, Mesh, Painter, Pos2, Rect, Shape, Stroke,
    StrokeKind, TextureHandle, TextureId, TextureOptions, Vec2, pos2, vec2,
};
use perlune_core::bead::{Bead, Sheen};
use perlune_core::color::Rgb;
use perlune_core::pattern::{Pattern, Slot, slot_label};
use perlune_core::weave::{Cell, Grid, RectMm, Technique};
use perlune_export::Marks;

use crate::theme;

const TILE: usize = 64;
const TILE_PADDING: f32 = 4.0;
const SHEENS: [Sheen; 3] = [Sheen::Matte, Sheen::Glossy, Sheen::Metallic];
const SMALLEST_DRAWN_BEAD: f32 = 5.2;
const SMALLEST_MARKED_BEAD: f32 = 17.0;
const OVERVIEW_PIXELS: usize = 4;

pub struct BeadArt {
    atlas: TextureHandle,
}

impl BeadArt {
    pub fn new(ctx: &Context) -> Self {
        let options = TextureOptions::LINEAR.with_mipmap_mode(Some(egui::TextureFilter::Linear));
        Self {
            atlas: ctx.load_texture("bead-atlas", atlas(), options),
        }
    }

    fn tile(sheen: Sheen, technique: Technique, highlight: bool) -> Rect {
        let column = SHEENS
            .iter()
            .position(|&known| known == sheen)
            .unwrap_or_default();
        let row = usize::from(technique == Technique::Loom) + 2 * usize::from(highlight);
        let size = vec2(1.0 / SHEENS.len() as f32, 0.25);
        let padding = TILE_PADDING / TILE as f32 * size;
        Rect::from_min_size(pos2(column as f32 * size.x, row as f32 * size.y), size)
            .shrink2(padding)
    }
}

fn atlas() -> ColorImage {
    let (width, height) = (TILE * SHEENS.len(), TILE * 4);
    let mut pixels = Vec::with_capacity(width * height);
    for y in 0..height {
        for x in 0..width {
            let sheen = SHEENS[x / TILE];
            let row = y / TILE;
            let inner = TILE as f32 - 2.0 * TILE_PADDING;
            let local =
                |value: usize| ((value % TILE) as f32 + 0.5 - TILE_PADDING) / inner * 2.0 - 1.0;
            let (across, along) = if row.is_multiple_of(2) {
                (local(x), local(y))
            } else {
                (local(y), local(x))
            };
            pixels.push(bead_texel(sheen, across, along, row >= 2));
        }
    }
    ColorImage::new([width, height], pixels)
}

fn bead_texel(sheen: Sheen, across: f32, along: f32, highlight: bool) -> Color32 {
    let coverage = rounded_coverage(across, along);
    let (darkening, shine, shine_width) = match sheen {
        Sheen::Matte => (0.20, 0.10, 0.45),
        Sheen::Glossy => (0.34, 0.42, 0.17),
        Sheen::Metallic => (0.48, 0.60, 0.13),
    };
    if highlight {
        let band = (-((across + 0.34) / shine_width).powi(2)).exp();
        let ends = (1.0 - along.abs().powi(6)).max(0.0);
        let strength = shine * band * ends * coverage;
        Color32::from_white_alpha((strength * 255.0) as u8)
    } else {
        let edge = across.abs().powf(2.4) + 0.35 * along.abs().powi(8);
        let tone = (1.0 - darkening * edge).clamp(0.0, 1.0);
        let value = (tone * coverage * 255.0) as u8;
        Color32::from_rgba_premultiplied(value, value, value, (coverage * 255.0) as u8)
    }
}

fn rounded_coverage(across: f32, along: f32) -> f32 {
    const HALF: f32 = 0.95;
    const CORNER: f32 = 0.3;
    const SOFTNESS: f32 = 0.04;
    let outside = |value: f32| (value.abs() - (HALF - CORNER)).max(0.0);
    let distance = outside(across).hypot(outside(along)) - CORNER;
    (0.5 - distance / SOFTNESS).clamp(0.0, 1.0)
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Placement {
    pub origin: Pos2,
    pub pixels_per_mm: f32,
}

impl Placement {
    pub fn fit(area: Rect, grid: &Grid) -> Self {
        let (width, height) = grid.size_mm();
        let pixels_per_mm = (area.width() / width).min(area.height() / height);
        let size = vec2(width, height) * pixels_per_mm;
        Self {
            origin: area.center() - size / 2.0,
            pixels_per_mm,
        }
    }

    pub fn rect(&self, bead: RectMm) -> Rect {
        Rect::from_min_size(
            self.origin + vec2(bead.x, bead.y) * self.pixels_per_mm,
            vec2(bead.width, bead.height) * self.pixels_per_mm,
        )
    }

    pub fn bounds(&self, grid: &Grid) -> Rect {
        let (width, height) = grid.size_mm();
        Rect::from_min_size(self.origin, vec2(width, height) * self.pixels_per_mm)
    }

    pub fn to_mm(self, position: Pos2) -> (f32, f32) {
        let offset = (position - self.origin) / self.pixels_per_mm;
        (offset.x, offset.y)
    }

    fn smallest_bead_side(&self, grid: &Grid) -> f32 {
        let (column, row) = grid.pitch_mm();
        column.min(row) * self.pixels_per_mm
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Look {
    pub marks: Marks,
    pub grid_lines: bool,
    pub empty_cells: Option<Color32>,
    pub revealed: f32,
    pub focus: Option<Slot>,
}

impl Default for Look {
    fn default() -> Self {
        Self {
            marks: Marks::None,
            grid_lines: false,
            empty_cells: None,
            revealed: 1.0,
            focus: None,
        }
    }
}

#[derive(Default)]
pub struct PatternPainter {
    overview: RefCell<Option<(u64, TextureHandle)>>,
}

impl PatternPainter {
    pub fn paint(
        &self,
        painter: &Painter,
        art: &BeadArt,
        pattern: &Pattern,
        revision: u64,
        placement: Placement,
        look: Look,
    ) {
        let grid = pattern.grid();
        let side = placement.smallest_bead_side(grid);
        if side < SMALLEST_DRAWN_BEAD && look.focus.is_none() {
            self.paint_overview(painter, pattern, revision, placement, look.revealed);
        } else {
            paint_bead_mesh(painter, art, pattern, placement, look);
        }
        if look.grid_lines && side >= SMALLEST_DRAWN_BEAD {
            paint_grid_lines(painter, grid, placement);
        }
        if look.marks != Marks::None && side >= SMALLEST_MARKED_BEAD {
            paint_marks(painter, pattern, placement, look.marks);
        }
    }

    fn paint_overview(
        &self,
        painter: &Painter,
        pattern: &Pattern,
        revision: u64,
        placement: Placement,
        revealed: f32,
    ) {
        let mut cache = self.overview.borrow_mut();
        let texture = match cache.take() {
            Some((known, texture)) if known == revision => texture,
            _ => painter.ctx().load_texture(
                "pattern-overview",
                overview(pattern),
                TextureOptions::LINEAR.with_mipmap_mode(Some(egui::TextureFilter::Linear)),
            ),
        };
        let bounds = placement.bounds(pattern.grid());
        let visible = Rect::from_min_size(bounds.min, bounds.size() * vec2(1.0, revealed));
        let uv = Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, revealed));
        painter.image(texture.id(), visible, uv, Color32::WHITE);
        *cache = Some((revision, texture));
    }
}

fn overview(pattern: &Pattern) -> ColorImage {
    let grid = pattern.grid();
    let size = [
        grid.columns() * OVERVIEW_PIXELS,
        grid.rows() * OVERVIEW_PIXELS,
    ];
    let mut image = ColorImage::filled(size, Color32::TRANSPARENT);
    for (cell, slot) in grid.cells().zip(pattern.beads()) {
        let Some(slot) = *slot else {
            continue;
        };
        let color = theme::color(pattern.bead(slot).color);
        let shift = usize::from(grid.is_shifted(cell.row)) * OVERVIEW_PIXELS / 2;
        let left = cell.column * OVERVIEW_PIXELS + shift;
        for y in 0..OVERVIEW_PIXELS {
            let start = (cell.row * OVERVIEW_PIXELS + y) * size[0] + left;
            image.pixels_mut()[start..start + OVERVIEW_PIXELS].fill(color);
        }
    }
    image
}

fn visible_cells(grid: &Grid, placement: Placement, clip: Rect) -> impl Iterator<Item = Cell> {
    let (column_pitch, row_pitch) = grid.pitch_mm();
    let (left, top) = placement.to_mm(clip.min);
    let (right, bottom) = placement.to_mm(clip.max);
    let range = |from: f32, to: f32, pitch: f32, limit: usize| {
        let first = (from / pitch - 1.0).floor().max(0.0) as usize;
        let last = (to / pitch + 1.0).ceil().max(0.0) as usize;
        first.min(limit)..last.min(limit)
    };
    let rows = range(top, bottom, row_pitch, grid.rows());
    let columns = range(left, right, column_pitch, grid.columns());
    let grid = *grid;
    rows.flat_map(move |row| {
        let columns = columns.start..columns.end.min(grid.row_len(row));
        columns.map(move |column| Cell::new(row, column))
    })
}

fn paint_bead_mesh(
    painter: &Painter,
    art: &BeadArt,
    pattern: &Pattern,
    placement: Placement,
    look: Look,
) {
    let grid = pattern.grid();
    let looks: Vec<(Color32, Sheen)> = pattern
        .palette()
        .iter()
        .map(|bead| (theme::color(bead.color), bead.sheen()))
        .collect();
    let last_row = (look.revealed * grid.rows() as f32).ceil() as usize;
    let mut mesh = Mesh::with_texture(art.atlas.id());
    for cell in visible_cells(grid, placement, painter.clip_rect()) {
        if cell.row >= last_row {
            break;
        }
        let Some(slot) = pattern.slot_at(cell) else {
            if let Some(ghost) = look.empty_cells {
                let rect = placement.rect(grid.bead_rect_mm(cell));
                let tile = BeadArt::tile(Sheen::Matte, grid.technique(), false);
                push_quad(&mut mesh, rect, tile, ghost);
            }
            continue;
        };
        let (color, sheen) = looks[usize::from(slot)];
        let dimmed = look.focus.is_some_and(|focus| focus != slot);
        let color = if dimmed {
            color.gamma_multiply(0.22)
        } else {
            color
        };
        let rect = placement.rect(grid.bead_rect_mm(cell));
        let technique = grid.technique();
        push_quad(
            &mut mesh,
            rect,
            BeadArt::tile(sheen, technique, false),
            color,
        );
        if !dimmed {
            let shine = BeadArt::tile(sheen, technique, true);
            push_quad(&mut mesh, rect, shine, Color32::WHITE);
        }
    }
    painter.add(Shape::mesh(mesh));
}

fn push_quad(mesh: &mut Mesh, rect: Rect, uv: Rect, color: Color32) {
    let first = mesh.vertices.len() as u32;
    mesh.indices
        .extend([0, 1, 2, 2, 1, 3].map(|corner| first + corner));
    let corners = [
        (rect.left_top(), uv.left_top()),
        (rect.right_top(), uv.right_top()),
        (rect.left_bottom(), uv.left_bottom()),
        (rect.right_bottom(), uv.right_bottom()),
    ];
    mesh.vertices
        .extend(corners.map(|(pos, uv)| Vertex { pos, uv, color }));
}

fn paint_grid_lines(painter: &Painter, grid: &Grid, placement: Placement) {
    const THIN: Color32 = Color32::from_rgba_premultiplied(8, 9, 16, 70);
    let mut mesh = Mesh::with_texture(TextureId::default());
    let mut line = |from: Pos2, size: Vec2, color: Color32| {
        mesh.add_colored_rect(Rect::from_min_size(from, size), color);
    };
    for cell in visible_cells(grid, placement, painter.clip_rect()) {
        let rect = placement.rect(grid.bead_rect_mm(cell));
        line(rect.left_top(), vec2(rect.width(), 1.0), THIN);
        line(rect.left_top(), vec2(1.0, rect.height()), THIN);
        if cell.column + 1 == grid.row_len(cell.row) {
            line(rect.right_top(), vec2(1.0, rect.height()), THIN);
        }
        if cell.row + 1 == grid.rows() {
            line(rect.left_bottom(), vec2(rect.width(), 1.0), THIN);
        }
    }
    let bounds = placement.bounds(grid);
    let (_, row_pitch) = grid.pitch_mm();
    for row in (10..grid.rows()).step_by(10) {
        let y = bounds.top() + row as f32 * row_pitch * placement.pixels_per_mm;
        line(
            pos2(bounds.left(), y - 1.0),
            vec2(bounds.width(), 2.0),
            theme::INK.gamma_multiply(0.6),
        );
    }
    painter.add(Shape::mesh(mesh));
}

fn paint_marks(painter: &Painter, pattern: &Pattern, placement: Placement, marks: Marks) {
    let grid = pattern.grid();
    let labels: Vec<String> = (0..)
        .zip(pattern.palette())
        .map(|(slot, bead)| match marks {
            Marks::References => bead.short_code().to_owned(),
            _ => slot_label(slot),
        })
        .collect();
    let longest = labels.iter().map(String::len).max().unwrap_or(1).max(1);
    let (column_pitch, row_pitch) = grid.pitch_mm();
    let width = column_pitch * placement.pixels_per_mm;
    let height = row_pitch * placement.pixels_per_mm;
    let size = (height * 0.62).min(width * 1.45 / longest as f32).min(26.0);
    if size < 7.0 {
        return;
    }
    let font = FontId::new(size, theme::semibold());
    for cell in visible_cells(grid, placement, painter.clip_rect()) {
        if let Some(slot) = pattern.slot_at(cell) {
            let rect = placement.rect(grid.bead_rect_mm(cell));
            painter.text(
                rect.center(),
                Align2::CENTER_CENTER,
                &labels[usize::from(slot)],
                font.clone(),
                contrasting(pattern.bead(slot).color),
            );
        }
    }
}

pub fn contrasting(color: Rgb) -> Color32 {
    if color.is_light() {
        Color32::BLACK
    } else {
        Color32::WHITE
    }
}

pub fn paint_bead(painter: &Painter, art: &BeadArt, rect: Rect, bead: &Bead, technique: Technique) {
    let mut mesh = Mesh::with_texture(art.atlas.id());
    let base = BeadArt::tile(bead.sheen(), technique, false);
    push_quad(&mut mesh, rect, base, theme::color(bead.color));
    let shine = BeadArt::tile(bead.sheen(), technique, true);
    push_quad(&mut mesh, rect, shine, Color32::WHITE);
    painter.add(Shape::mesh(mesh));
}

pub fn paint_swatch(painter: &Painter, art: &BeadArt, rect: Rect, bead: &Bead) {
    paint_bead(painter, art, rect, bead, Technique::BrickStitch);
    painter.rect_stroke(
        rect.shrink(rect.width() * 0.03),
        rect.width() * 0.15,
        Stroke::new(1.0, theme::INK.gamma_multiply(0.25)),
        StrokeKind::Inside,
    );
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_beads_on_screen_are_drawn() {
        let grid = Grid::new(Technique::BrickStitch, 200, 200).unwrap();
        let placement = Placement {
            origin: pos2(-500.0, -500.0),
            pixels_per_mm: 20.0,
        };
        let clip = Rect::from_min_size(pos2(0.0, 0.0), vec2(320.0, 260.0));
        let cells: Vec<_> = visible_cells(&grid, placement, clip).collect();
        assert!(cells.len() < 300);
        for cell in grid.cells() {
            if placement.rect(grid.bead_rect_mm(cell)).intersects(clip) {
                assert!(cells.contains(&cell));
            }
        }
    }

    #[test]
    fn fitted_work_stays_inside_its_area() {
        let area = Rect::from_min_size(pos2(10.0, 20.0), vec2(300.0, 500.0));
        for technique in [Technique::BrickStitch, Technique::Loom] {
            let grid = Grid::new(technique, 80, 30).unwrap();
            let bounds = Placement::fit(area, &grid).bounds(&grid);
            assert!(area.expand(0.01).contains_rect(bounds));
            assert!((bounds.center() - area.center()).length() < 0.01);
        }
    }

    #[test]
    fn overview_shifts_brick_rows_by_half_a_bead() {
        let bead = perlune_core::bead::find_in_catalog("DB0010")
            .unwrap()
            .clone();
        let grid = Grid::new(Technique::BrickStitch, 3, 2).unwrap();
        let pattern = Pattern::new(grid, vec![bead], vec![Some(0); 5]).unwrap();
        let image = overview(&pattern);
        let opaque_in = |row: usize| {
            (0..image.resolution()[0])
                .filter(|x| image.pixels()[row * image.resolution()[0] + x].a() == 255)
                .collect::<Vec<_>>()
        };
        assert_eq!(opaque_in(0), (0..12).collect::<Vec<_>>());
        assert_eq!(opaque_in(OVERVIEW_PIXELS), (2..10).collect::<Vec<_>>());
    }
}
