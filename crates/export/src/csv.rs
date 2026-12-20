use perlune_core::language::Language;
use perlune_core::pattern::{Pattern, Usage, slot_label};

use crate::texts::Texts;

const BOM: char = '\u{feff}';
const FORMULA_STARTS: [char; 6] = ['=', '+', '-', '@', '\t', '\r'];
const GRAM_STEP: f32 = 10.0;
const GRAM_TOLERANCE: f32 = 1e-3;

pub(crate) fn grams_rounded_up(usage: &Usage) -> f32 {
    (usage.grams() * GRAM_STEP - GRAM_TOLERANCE).ceil() / GRAM_STEP
}

fn neutralized(value: &str) -> String {
    if value.starts_with(FORMULA_STARTS) {
        format!("'{value}")
    } else {
        value.to_owned()
    }
}

fn escaped(value: &str, separator: char) -> String {
    if value.contains([separator, '"', '\n', '\r']) {
        format!("\"{}\"", value.replace('"', "\"\""))
    } else {
        value.to_owned()
    }
}

fn line(fields: &[String], separator: char) -> String {
    let cells: Vec<_> = fields
        .iter()
        .map(|field| escaped(field, separator))
        .collect();
    cells.join(&separator.to_string())
}

pub(crate) fn bead_list(pattern: &Pattern, language: Language) -> String {
    let texts = Texts::of(language);
    let separator = texts.csv_separator;
    let header: Vec<_> = texts
        .csv_header
        .iter()
        .map(|&title| title.to_owned())
        .collect();
    let mut lines = vec![line(&header, separator)];
    for usage in pattern.usage() {
        let bead = pattern.bead(usage.slot);
        lines.push(line(
            &[
                slot_label(usage.slot),
                neutralized(&bead.code),
                neutralized(&bead.localized_name(language)),
                bead.color.to_string(),
                usage.count.to_string(),
                language.decimal(grams_rounded_up(&usage), 1),
            ],
            separator,
        ));
    }
    format!("{BOM}{}\r\n", lines.join("\r\n"))
}
