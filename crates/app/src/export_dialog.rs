use std::io::Cursor;

use egui::Ui;
use egui_phosphor::regular as icon;
use image::ImageFormat;
use perlune_core::language::Language;
use perlune_core::pattern::Pattern;
use perlune_export::{
    ChartScale, ExportError, Marks, PdfOptions, PngOptions, bead_list_csv, pdf, png, render_beads,
};

use crate::beads::dialog_buttons;
use crate::shared::Shared;
use crate::texts::Text;
use crate::theme;
use crate::widgets::{checkbox, choice_card, dialog, radio};

const PIXELS_PER_MM: f32 = 24.0;
const LARGEST_PICTURE_SIDE: f32 = 8000.0;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Format {
    Pdf,
    Png,
    List,
}

impl Format {
    pub fn extension(self) -> &'static str {
        match self {
            Self::Pdf => "pdf",
            Self::Png => "png",
            Self::List => "csv",
        }
    }

    pub fn label(self) -> Text {
        match self {
            Self::Pdf => Text::ExportPdf,
            Self::Png => Text::ExportPng,
            Self::List => Text::ExportList,
        }
    }
}

#[derive(Clone)]
pub struct ExportDialog {
    pub format: Format,
    marks: Marks,
    scale: ChartScale,
    row_by_row: bool,
    realistic: bool,
}

pub enum Choice {
    Waiting,
    Cancelled,
    Confirmed,
}

impl Default for ExportDialog {
    fn default() -> Self {
        Self {
            format: Format::Pdf,
            marks: Marks::Letters,
            scale: ChartScale::Comfortable,
            row_by_row: true,
            realistic: true,
        }
    }
}

impl ExportDialog {
    pub fn show(&mut self, ui: &Ui, shared: &Shared) -> Choice {
        let mut choice = Choice::Waiting;
        let response = dialog(ui, "export").show(ui.ctx(), |ui| {
            ui.set_width(520.0);
            ui.label(theme::heading(shared.text(Text::ExportTitle)));
            for (format, symbol, hint) in [
                (Format::Pdf, icon::PRINTER, Text::ExportPdfHint),
                (Format::Png, icon::IMAGE, Text::ExportPngHint),
                (Format::List, icon::LIST_BULLETS, Text::ExportListHint),
            ] {
                let name = shared.text(format.label());
                let card = choice_card(ui, name, self.format == format, 72.0, |ui| {
                    ui.label(egui::RichText::new(symbol).size(30.0));
                    ui.add_space(6.0);
                    ui.vertical(|ui| {
                        ui.spacing_mut().item_spacing.y = 1.0;
                        ui.label(theme::strong(name));
                        ui.label(theme::soft(shared.text(hint)));
                    });
                });
                if card.clicked() {
                    self.format = format;
                }
            }
            ui.add_space(6.0);
            match self.format {
                Format::Pdf => self.pdf_settings(ui, shared),
                Format::Png => self.png_settings(ui, shared),
                Format::List => {}
            }
            let (confirmed, cancelled) = dialog_buttons(ui, shared, Text::Export);
            if confirmed {
                choice = Choice::Confirmed;
            } else if cancelled {
                choice = Choice::Cancelled;
            }
        });
        if response.should_close() && matches!(choice, Choice::Waiting) {
            choice = Choice::Cancelled;
        }
        choice
    }

    fn pdf_settings(&mut self, ui: &mut Ui, shared: &Shared) {
        ui.label(theme::strong(shared.text(Text::ChartSize)));
        for (scale, label) in [
            (ChartScale::Comfortable, Text::SizeComfortable),
            (ChartScale::FitPage, Text::SizeOnePage),
            (ChartScale::ActualSize, Text::SizeActual),
        ] {
            radio(ui, &mut self.scale, scale, shared.text(label));
        }
        self.marks_setting(ui, shared);
        checkbox(ui, &mut self.row_by_row, shared.text(Text::RowByRow));
    }

    fn png_settings(&mut self, ui: &mut Ui, shared: &Shared) {
        radio(
            ui,
            &mut self.realistic,
            true,
            shared.text(Text::PictureRealistic),
        );
        radio(
            ui,
            &mut self.realistic,
            false,
            shared.text(Text::PictureWithMarks),
        );
        if !self.realistic {
            self.marks_setting(ui, shared);
        }
    }

    fn marks_setting(&mut self, ui: &mut Ui, shared: &Shared) {
        ui.label(theme::strong(shared.text(Text::MarksTitle)));
        ui.horizontal(|ui| {
            for (marks, label) in [
                (Marks::Letters, Text::MarksLetters),
                (Marks::References, Text::MarksReferences),
                (Marks::None, Text::MarksNone),
            ] {
                radio(ui, &mut self.marks, marks, shared.text(label));
            }
        });
    }

    pub fn export(
        &self,
        pattern: &Pattern,
        title: &str,
        language: Language,
    ) -> Result<Vec<u8>, ExportError> {
        match self.format {
            Format::Pdf => pdf(
                pattern,
                &PdfOptions {
                    title: title.to_owned(),
                    language,
                    marks: self.marks,
                    scale: self.scale,
                    row_by_row: self.row_by_row,
                },
            ),
            Format::Png => {
                let (width, height) = pattern.grid().size_mm();
                let pixels_per_mm = PIXELS_PER_MM.min(LARGEST_PICTURE_SIDE / width.max(height));
                if self.realistic {
                    let picture = render_beads(pattern, pixels_per_mm)?;
                    let mut bytes = Cursor::new(Vec::new());
                    picture
                        .write_to(&mut bytes, ImageFormat::Png)
                        .map_err(|error| ExportError::Encode(error.to_string()))?;
                    Ok(bytes.into_inner())
                } else {
                    let options = PngOptions {
                        pixels_per_mm,
                        marks: self.marks,
                        numbers: true,
                    };
                    png(pattern, &options)
                }
            }
            Format::List => Ok(bead_list_csv(pattern, language).into_bytes()),
        }
    }
}

#[cfg(test)]
mod tests {
    use perlune_core::project::Project;

    use super::*;

    #[test]
    fn every_format_produces_its_own_kind_of_file() {
        let moon = Project::from_bytes(include_bytes!("../assets/moon.perlune")).unwrap();
        let signatures: [(Format, bool, &[u8]); 4] = [
            (Format::Pdf, true, b"%PDF"),
            (Format::Png, true, b"\x89PNG"),
            (Format::Png, false, b"\x89PNG"),
            (Format::List, true, "\u{feff}Lettre;".as_bytes()),
        ];
        for (format, realistic, signature) in signatures {
            let dialog = ExportDialog {
                format,
                realistic,
                ..ExportDialog::default()
            };
            let bytes = dialog
                .export(&moon.pattern, "Lune", Language::French)
                .unwrap();
            assert!(bytes.starts_with(signature), "{format:?}");
        }
    }
}
