use perlune_core::language::Language;
use perlune_core::weave::Technique;

pub(crate) struct Texts {
    pub colon: &'static str,
    pub brick_stitch: &'static str,
    pub loom: &'static str,
    pub technique: &'static str,
    pub size: &'static str,
    pub size_value: &'static str,
    pub finished_size: &'static str,
    pub finished_size_value: &'static str,
    pub total_beads: &'static str,
    pub colors: &'static str,
    pub warp_threads: &'static str,
    pub start_with_row: &'static str,
    pub reference: &'static str,
    pub letter: &'static str,
    pub name: &'static str,
    pub quantity: &'static str,
    pub grams: &'static str,
    pub total: &'static str,
    pub page_of: &'static str,
    pub chart: &'static str,
    pub row_by_row: &'static str,
    pub row: &'static str,
    pub starting_column: &'static str,
    pub empty: &'static str,
    pub csv_header: [&'static str; 6],
    pub csv_separator: char,
}

const FRENCH: Texts = Texts {
    colon: " : ",
    brick_stitch: "Brick stitch",
    loom: "Métier à tisser",
    technique: "Technique",
    size: "Dimensions",
    size_value: "{} × {} perles",
    finished_size: "Taille finie estimée",
    finished_size_value: "environ {} × {} cm",
    total_beads: "Total de perles",
    colors: "Couleurs",
    warp_threads: "Fils de chaîne",
    start_with_row: "Commencer par la rangée {}",
    reference: "Référence",
    letter: "Lettre",
    name: "Nom",
    quantity: "Quantité",
    grams: "Grammes",
    total: "Total",
    page_of: "Page {} sur {}",
    chart: "Grille",
    row_by_row: "Rangée par rangée",
    row: "Rangée {}",
    starting_column: "(colonne {})",
    empty: "vide",
    csv_header: [
        "Lettre",
        "Référence",
        "Nom",
        "Couleur",
        "Quantité",
        "Grammes",
    ],
    csv_separator: ';',
};

const ENGLISH: Texts = Texts {
    colon: ": ",
    brick_stitch: "Brick stitch",
    loom: "Loom",
    technique: "Technique",
    size: "Size",
    size_value: "{} × {} beads",
    finished_size: "Estimated finished size",
    finished_size_value: "about {} × {} cm",
    total_beads: "Total beads",
    colors: "Colors",
    warp_threads: "Warp threads",
    start_with_row: "Start with row {}",
    reference: "Reference",
    letter: "Letter",
    name: "Name",
    quantity: "Quantity",
    grams: "Grams",
    total: "Total",
    page_of: "Page {} of {}",
    chart: "Chart",
    row_by_row: "Row by row",
    row: "Row {}",
    starting_column: "(column {})",
    empty: "empty",
    csv_header: ["Letter", "Reference", "Name", "Color", "Quantity", "Grams"],
    csv_separator: ',',
};

impl Texts {
    pub(crate) fn of(language: Language) -> &'static Self {
        match language {
            Language::French => &FRENCH,
            Language::English => &ENGLISH,
        }
    }

    pub(crate) fn technique_name(&self, technique: Technique) -> &'static str {
        match technique {
            Technique::BrickStitch => self.brick_stitch,
            Technique::Loom => self.loom,
        }
    }

    pub(crate) fn labeled(&self, label: &str) -> String {
        format!("{label}{}", self.colon.trim_end())
    }
}

pub(crate) fn fill(template: &str, values: &[&dyn ToString]) -> String {
    let mut pieces = template.split("{}");
    let mut text = pieces.next().unwrap_or_default().to_owned();
    for (piece, value) in pieces.zip(values) {
        text.push_str(&value.to_string());
        text.push_str(piece);
    }
    text
}
