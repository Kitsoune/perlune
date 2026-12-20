use std::collections::HashMap;
use std::path::Path;

use perlune_core::bead::find_in_catalog;
use perlune_core::pattern::Pattern;
use perlune_core::stitchable::{Issue, check, starting_row};
use perlune_core::weave::{Grid, Technique};

const REFERENCES: [(char, &str); 6] = [
    ('R', "DB0683"),
    ('W', "DB0200"),
    ('N', "DB0010"),
    ('O', "DB0651"),
    ('P', "DB2116"),
    ('G', "DB1833"),
];

fn handmade_pattern() -> Option<Pattern> {
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../prive/pingouin.txt");
    let drawing = std::fs::read_to_string(path).ok()?;
    let rows: Vec<&str> = drawing.lines().collect();
    let grid = Grid::new(Technique::BrickStitch, rows[0].len(), rows.len()).unwrap();
    let slots: HashMap<char, u16> = REFERENCES
        .iter()
        .zip(0..)
        .map(|(&(letter, _), slot)| (letter, slot))
        .collect();
    let palette = REFERENCES
        .map(|(_, code)| find_in_catalog(code).unwrap().clone())
        .to_vec();
    let beads = rows
        .concat()
        .chars()
        .map(|letter| slots.get(&letter).copied())
        .collect();
    Some(Pattern::new(grid, palette, beads).unwrap())
}

#[test]
#[ignore = "needs the private reference drawing"]
fn a_pattern_really_woven_by_hand_is_accepted() {
    let pattern = handmade_pattern().expect("the private drawing is available");
    let issues = check(&pattern);
    let problem = issues
        .iter()
        .find(|issue| matches!(issue, Issue::LooseBeads(_) | Issue::EmptyLoomCells(_)));
    assert_eq!(problem, None);
    assert_eq!(pattern.bead_count(), 199);
    assert_eq!(pattern.usage().len(), 6);
    assert_eq!(starting_row(&pattern), Some(17));
}
