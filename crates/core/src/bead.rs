use std::collections::HashMap;
use std::sync::LazyLock;

use serde::{Deserialize, Serialize};

use crate::color::Rgb;
use crate::language::Language;

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Bead {
    pub code: String,
    pub name: String,
    pub color: Rgb,
    #[serde(default, skip_serializing_if = "is_false")]
    pub discontinued: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Sheen {
    Matte,
    Glossy,
    Metallic,
}

impl Bead {
    pub fn sheen(&self) -> Sheen {
        if self.name.contains("Matte") {
            Sheen::Matte
        } else if ["Metallic", "Galvanized", "Plated"]
            .iter()
            .any(|finish| self.name.contains(finish))
        {
            Sheen::Metallic
        } else {
            Sheen::Glossy
        }
    }

    pub fn localized_name(&self, language: Language) -> String {
        match language {
            Language::French => french_name(&self.name),
            Language::English => self.name.clone(),
        }
    }

    pub fn short_code(&self) -> &str {
        let digits = self.code.strip_prefix("DB").unwrap_or(&self.code);
        match digits.trim_start_matches('0') {
            "" => digits,
            trimmed => trimmed,
        }
    }
}

fn is_false(value: &bool) -> bool {
    !value
}

#[derive(Deserialize)]
struct CatalogFile {
    beads: Vec<Bead>,
}

static CATALOG: LazyLock<Vec<Bead>> = LazyLock::new(|| {
    let file: CatalogFile = serde_json::from_str(include_str!("../data/miyuki-delica.json"))
        .expect("the embedded catalog is validated by tests");
    file.beads
});

static CATALOG_INDEX: LazyLock<HashMap<&'static str, usize>> = LazyLock::new(|| {
    CATALOG
        .iter()
        .enumerate()
        .map(|(index, bead)| (bead.code.as_str(), index))
        .collect()
});

pub fn catalog() -> &'static [Bead] {
    &CATALOG
}

pub fn find_in_catalog(code: &str) -> Option<&'static Bead> {
    CATALOG_INDEX.get(code).map(|&index| &CATALOG[index])
}

const FINISHES: [(&str, &str); 20] = [
    ("Duracoat", "Duracoat"),
    ("Color-Lined", "intérieur coloré"),
    ("Silver-Lined", "intérieur argenté"),
    ("Gold-Lined", "intérieur doré"),
    ("Copper-Lined", "intérieur cuivré"),
    ("Nickel Plated", "plaqué nickel"),
    ("Gold Plated", "plaqué or"),
    ("Silver Plated", "plaqué argent"),
    ("Copper Plated", "plaqué cuivre"),
    ("Palladium Plated", "plaqué palladium"),
    ("Glazed Luster", "lustré glacé"),
    ("Gold Luster", "lustré or"),
    ("Galvanized", "galvanisé"),
    ("Metallic", "métallisé"),
    ("Transparent", "transparent"),
    ("Alabaster", "albâtre"),
    ("Opaque", "opaque"),
    ("Luster", "lustré"),
    ("Glazed", "glacé"),
    ("Matte", "mat"),
];

const SHADES: [(&str, &str); 21] = [
    ("Special Coating", "Finition spéciale"),
    ("Iridescent", "Irisé"),
    ("Palladium", "Palladium"),
    ("Crystal", "Cristal"),
    ("Yellow", "Jaune"),
    ("Orange", "Orange"),
    ("Purple", "Violet"),
    ("Copper", "Cuivre"),
    ("Silver", "Argent"),
    ("Nickel", "Nickel"),
    ("Brown", "Brun"),
    ("Black", "Noir"),
    ("Green", "Vert"),
    ("Beige", "Beige"),
    ("White", "Blanc"),
    ("Gold", "Doré"),
    ("Gray", "Gris"),
    ("Blue", "Bleu"),
    ("Pink", "Rose"),
    ("Red", "Rouge"),
    ("Mix", "Mélange"),
];

fn french_name(english: &str) -> String {
    let mut remaining = english.to_owned();
    let mut take = |table: &[(&str, &'static str)]| {
        let mut found: Vec<(usize, &'static str)> = Vec::new();
        for &(term, translation) in table {
            if let Some(position) = remaining.find(term) {
                let blank = " ".repeat(term.len());
                remaining.replace_range(position..position + term.len(), &blank);
                found.push((position, translation));
            }
        }
        found.sort_unstable_by_key(|&(position, _)| position);
        found
            .into_iter()
            .map(|(_, translation)| translation)
            .collect::<Vec<_>>()
    };
    let mut finishes = take(&FINISHES);
    let silk = take(&[("Silk", "satiné")]);
    let mut shades = take(&SHADES);
    let suffix = take(&[("AB", "AB")]);
    if shades.is_empty()
        && let Some(gold_luster) = finishes.iter_mut().find(|finish| **finish == "lustré or")
    {
        *gold_luster = "lustré";
        shades.push("Doré");
    }
    if !remaining.chars().all(|c| c == ' ' || c == '-') || shades.is_empty() {
        return english.to_owned();
    }
    let mut words = vec![shades.join("-")];
    words.extend(
        finishes
            .into_iter()
            .chain(silk)
            .chain(suffix)
            .map(str::to_owned),
    );
    words.join(" ")
}

#[cfg(test)]
mod tests {
    use std::collections::HashSet;

    use super::*;

    #[test]
    fn catalog_codes_are_unique_and_well_formed() {
        let codes: HashSet<_> = catalog().iter().map(|bead| &bead.code).collect();
        assert_eq!(codes.len(), 1288);
        assert_eq!(catalog().len(), codes.len());
        for code in codes {
            let digits = code.strip_prefix("DB").unwrap();
            assert!(digits.len() >= 4 && digits[..4].chars().all(|c| c.is_ascii_digit()));
        }
    }

    #[test]
    fn well_known_references_have_the_expected_color_family() {
        assert_eq!(find_in_catalog("DB0010").unwrap().name, "Opaque Black");
        assert!(find_in_catalog("DB0010").unwrap().color.to_lab().l < 10.0);
        assert!(find_in_catalog("DB0200").unwrap().color.to_lab().l > 90.0);
        assert!(find_in_catalog("DB0723").unwrap().color.to_lab().a > 50.0);
        assert!(find_in_catalog("DB9999").is_none());
    }

    #[test]
    fn every_catalog_name_is_fully_translated() {
        for bead in catalog() {
            let french = french_name(&bead.name);
            assert_ne!(french, "", "{}", bead.name);
            for word in ["Opaque ", "Lined", "Matte", "Luster", "Blue", "Green"] {
                assert!(!french.contains(word), "{} -> {french}", bead.name);
            }
        }
        let name = |code| french_name(&find_in_catalog(code).unwrap().name);
        assert_eq!(name("DB0200"), "Blanc opaque");
        assert_eq!(name("DB0351"), "Blanc mat opaque AB");
        assert_eq!(name("DB0041"), "Argent intérieur argenté transparent");
    }

    #[test]
    fn custom_names_are_left_untouched() {
        assert_eq!(french_name("Perle de grand-mère"), "Perle de grand-mère");
    }

    #[test]
    fn short_code_drops_prefix_and_padding() {
        assert_eq!(find_in_catalog("DB0010").unwrap().short_code(), "10");
        assert_eq!(find_in_catalog("DB0022L").unwrap().short_code(), "22L");
    }
}
