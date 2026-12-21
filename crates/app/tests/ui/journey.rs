use std::path::PathBuf;

use crate::workshop::Workshop;
use egui::{Event, Modifiers, pos2};
use egui_kittest::kittest::Queryable;
use perlune_core::bead::find_in_catalog;
use perlune_core::format::Creation;
use perlune_core::pattern::Pattern;
use perlune_core::stitchable::{Issue, check};
use perlune_core::weave::{Cell, Grid, Technique};

fn has_loose_beads(pattern: &Pattern) -> bool {
    check(pattern)
        .iter()
        .any(|issue| matches!(issue, Issue::LooseBeads(_) | Issue::EmptyLoomCells(_)))
}

#[test]
fn earrings_are_created_in_a_few_clicks() {
    let mut workshop = Workshop::open("earrings");
    assert!(workshop.has("Que voulez-vous créer"));
    workshop.click("Partir d'une image");
    workshop.click("Boucles d'oreilles");
    assert!(workshop.has("Continuer"));
    workshop.create_default_pattern();
    assert!(workshop.has("Perles du patron"));
    assert!(!workshop.has("montre déjà un ouvrage"));
    let project = workshop.project();
    let grid = project.pattern.grid();
    assert_eq!(project.pattern.technique(), Technique::BrickStitch);
    assert!(grid.columns() <= 15 && grid.rows() <= 30);
    assert!(project.pattern.bead_count() < 350);
    assert!(!has_loose_beads(&project.pattern));
    let source = project.source.unwrap();
    assert_eq!(source.settings.format.creation, Creation::Earrings);
    assert!(source.mask.is_some_and(|mask| !mask.keeps_everything()));
}

#[test]
fn bracelets_are_full_bands_for_the_loom() {
    let mut workshop = Workshop::open("bracelet");
    workshop.click("Partir d'une image");
    workshop.click("Bracelet");
    workshop.reach_motif_step();
    workshop.click_when_enabled("Créer le patron");
    let pattern = workshop.project().pattern;
    assert_eq!(pattern.technique(), Technique::Loom);
    assert_eq!((pattern.grid().columns(), pattern.grid().rows()), (13, 100));
    assert_eq!(pattern.bead_count(), pattern.grid().len());
    assert!(workshop.has("fils de chaîne"));
}

#[test]
fn every_style_respects_the_chosen_format() {
    let mut workshop = Workshop::open("styles");
    workshop.click("Partir d'une image");
    workshop.click("Broche");
    workshop.click("Petite");
    workshop.reach_motif_step();
    workshop.click("Silhouette");
    workshop.wait_until_idle();
    workshop.click_when_enabled("Créer le patron");
    let pattern = workshop.project().pattern;
    assert!(pattern.grid().columns() <= 20 && pattern.grid().rows() <= 26);
    assert!(pattern.usage().len() <= 4);
}

#[test]
fn selection_tools_combine_and_can_be_undone() {
    let mut workshop = Workshop::open("cutout");
    let picture = workshop.picture();
    workshop.open_file(&picture);
    workshop.click("Continuer");
    workshop.wait_until_idle();
    let found = workshop.selected_pixels();
    workshop.click("Tout garder");
    let everything = workshop.selected_pixels();
    assert!(found < everything);
    workshop.click("Gomme");
    workshop.drag(pos2(640.0, 300.0), pos2(1000.0, 520.0));
    let erased = workshop.selected_pixels();
    assert!(erased < everything);
    workshop.click("Lasso");
    workshop.click("Enlever");
    workshop.drag_along(&[
        pos2(700.0, 560.0),
        pos2(900.0, 560.0),
        pos2(900.0, 700.0),
        pos2(700.0, 700.0),
    ]);
    let cut = workshop.selected_pixels();
    assert!(cut < erased);
    workshop.click("Inverser");
    assert_eq!(workshop.selected_pixels(), everything - cut);
    for expected in [cut, erased, everything, found] {
        workshop
            .harness
            .key_press_modifiers(Modifiers::COMMAND, egui::Key::Z);
        workshop.settle();
        assert_eq!(workshop.selected_pixels(), expected);
    }
}

fn beadwork_photo(workshop: &Workshop) -> (PathBuf, Pattern) {
    let grid = Grid::new(Technique::BrickStitch, 11, 15).unwrap();
    let palette = ["DB0723", "DB0010", "DB0200"]
        .map(|code| find_in_catalog(code).unwrap().clone())
        .to_vec();
    let beads = grid
        .cells()
        .map(|Cell { row, column }| match (row, column) {
            (0..=3, _) => Some(0),
            (6, 3 | 7) => Some(1),
            (12.., _) => Some(1),
            _ => Some(2),
        })
        .collect();
    let pattern = Pattern::new(grid, palette, beads).unwrap();
    let work = perlune_export::render_beads(&pattern, 22.0).unwrap();
    let mut photo = image::RgbaImage::from_pixel(700, 760, image::Rgba([178, 140, 104, 255]));
    for y in 0..work.height() {
        let covered: Vec<u32> = (0..work.width())
            .filter(|&x| work.get_pixel(x, y)[3] > 0)
            .collect();
        if let (Some(&first), Some(&last)) = (covered.first(), covered.last()) {
            for x in first..=last {
                photo.put_pixel(150 + x, 150 + y, image::Rgba([40, 34, 36, 255]));
            }
        }
    }
    image::imageops::overlay(&mut photo, &work, 150, 150);
    let path = workshop.folder.join("ouvrage.png");
    photo.save(&path).unwrap();
    (path, pattern)
}

#[test]
fn finished_beadwork_is_turned_back_into_a_pattern() {
    let mut workshop = Workshop::open("reading");
    let (path, expected) = beadwork_photo(&workshop);
    workshop.read_beadwork(&path);
    workshop.wait_until_idle();
    workshop.click_when_enabled("Continuer");
    workshop.settle();
    workshop.wait_until_idle();
    workshop.settle();
    workshop.wait_until_idle();
    workshop.click_when_enabled("Ouvrir dans l'éditeur");
    let found = workshop.project().pattern;
    assert_eq!(found.technique(), Technique::BrickStitch);
    let difference = found.bead_count().abs_diff(expected.bead_count());
    assert!(difference <= 12, "{} beads", found.bead_count());
}

#[test]
fn a_photo_of_beadwork_is_read_instead_of_redrawn() {
    let mut workshop = Workshop::open("beaded");
    let (path, _) = beadwork_photo(&workshop);
    workshop.click("Partir d'une image");
    workshop.click("Boucles d'oreilles");
    workshop.click("Continuer");
    workshop.open_file(&path);
    workshop.wait_for("montre déjà un ouvrage");
    workshop.click("Relire les perles");
    workshop.settle();
    assert!(workshop.has("Isoler l'ouvrage"));
}

#[test]
fn painting_and_undoing_restores_the_pattern() {
    let mut workshop = Workshop::open("paint");
    workshop.create_default_pattern();
    let before = workshop.project().pattern;
    let least_used = before.usage().last().unwrap().slot;
    let code = before.bead(least_used).code.clone();
    workshop.click(&code);
    workshop.drag(pos2(440.0, 420.0), pos2(620.0, 470.0));
    let painted = workshop.project().pattern;
    assert_ne!(painted.beads(), before.beads());
    for (key, expected) in [(egui::Key::Z, &before), (egui::Key::Y, &painted)] {
        workshop
            .harness
            .key_press_modifiers(Modifiers::COMMAND, key);
        workshop.settle();
        assert_eq!(workshop.project().pattern.beads(), expected.beads());
    }
}

#[test]
fn leaving_with_unsaved_work_asks_first() {
    let mut workshop = Workshop::open("unsaved");
    workshop.create_default_pattern();
    workshop.click("Accueil");
    assert!(workshop.has("Enregistrer ce patron ?"));
    workshop.click("Ne pas enregistrer");
    assert!(workshop.has("Que voulez-vous créer"));
}

#[test]
fn saved_patterns_reopen_identical_and_join_the_recent_list() {
    let mut workshop = Workshop::open("reopen");
    workshop.create_default_pattern();
    let project = workshop.project();
    let path = workshop.folder.join("broche coquelicot.perlune");
    project.save(&path).unwrap();
    workshop.open_file(&path);
    let reopened = workshop.project();
    assert_eq!(reopened.pattern, project.pattern);
    let (before, after) = (project.source.unwrap(), reopened.source.unwrap());
    assert_eq!(before.settings, after.settings);
    assert_eq!(before.mask, after.mask);
    workshop.click("Accueil");
    workshop.click("broche coquelicot");
    assert!(workshop.has("Perles du patron"));
}

#[test]
fn own_beads_can_be_found_and_added_to_the_stock() {
    let mut workshop = Workshop::open("stock");
    workshop.click("Mes perles");
    workshop
        .harness
        .get_by_role(egui::accesskit::Role::TextInput)
        .focus();
    workshop.harness.run_steps(2);
    workshop.harness.event(Event::Text("723".to_owned()));
    workshop.settle();
    workshop.click("DB0723");
    workshop.click("J'en ai");
    let library = std::fs::read_to_string(workshop.folder.join("data/library.json")).unwrap();
    assert!(library.contains("DB0723"));
    workshop.click("Retour");
    assert!(workshop.has("Que voulez-vous créer"));
}

#[test]
fn unreadable_files_show_a_message_and_keep_the_app_usable() {
    let mut workshop = Workshop::open("broken");
    let broken = workshop.folder.join("broken.png");
    std::fs::write(&broken, b"nothing").unwrap();
    workshop.open_file(&broken);
    assert!(workshop.has("ne peut pas être lue"));
    let foreign = workshop.folder.join("foreign.perlune");
    std::fs::write(&foreign, b"{}").unwrap();
    workshop.open_file(&foreign);
    assert!(workshop.has("n'est pas un patron Perlune"));
    assert!(workshop.has("Que voulez-vous créer"));
}

#[test]
fn settings_change_the_language_and_the_discord_choice() {
    let mut workshop = Workshop::open("settings");
    let settings = workshop.folder.join("data/settings.json");
    workshop.click("Réglages");
    assert!(workshop.has("Discord"));
    workshop.click("English");
    workshop.wait_for("What would you like to make");
    let saved = std::fs::read_to_string(settings).unwrap();
    assert!(saved.contains("\"english\""));
    assert!(saved.contains("\"shows_activity\": false"));
}

#[test]
fn buttons_over_the_pattern_never_paint_beads() {
    let mut workshop = Workshop::open("zoom");
    workshop.create_default_pattern();
    let before = workshop.project().pattern;
    for label in ["Agrandir", "Agrandir", "Réduire", "Voir tout", "Agrandir"] {
        workshop.click(label);
    }
    assert_eq!(workshop.project().pattern, before);
}

#[test]
fn escape_closes_menus_and_dialogs() {
    let mut workshop = Workshop::open("escape");
    workshop.create_default_pattern();
    for (opener, content) in [
        ("Affichage", "Numéros"),
        ("Exporter", "PDF à imprimer"),
        ("Ajouter une couleur", "Irisé métallisé"),
    ] {
        workshop.click(opener);
        assert!(workshop.has(content), "{opener} opens");
        workshop.harness.key_press(egui::Key::Escape);
        workshop.settle();
        assert!(!workshop.has(content), "{opener} closes");
    }
}

#[test]
fn a_pattern_is_drawn_by_hand_from_a_blank_grid() {
    let mut workshop = Workshop::open("drawing");
    workshop.click("Commencer à dessiner");
    assert!(workshop.has("Nouvelle grille"));
    workshop.click("Boucles d'oreilles");
    workshop.click("Métier à tisser");
    workshop.click("Commencer à dessiner");
    let blank = workshop.project();
    let grid = blank.pattern.grid();
    assert_eq!(
        (grid.technique(), grid.columns(), grid.rows()),
        (Technique::Loom, 15, 30)
    );
    assert_eq!(blank.pattern.bead_count(), 0);
    assert!(blank.source.is_none());
    assert!(workshop.has("Choisissez vos couleurs"));
    workshop.click("Ajouter une couleur");
    workshop
        .harness
        .get_by_role(egui::accesskit::Role::TextInput)
        .focus();
    workshop.harness.run_steps(2);
    workshop.harness.event(Event::Text("723".to_owned()));
    workshop.settle();
    workshop.click("DB0723");
    workshop.drag(pos2(560.0, 300.0), pos2(640.0, 520.0));
    let painted = workshop.project().pattern;
    assert!(painted.bead_count() > 0);
    assert!(painted.palette().iter().all(|bead| bead.code == "DB0723"));
    workshop.harness.key_press(egui::Key::F);
    workshop.settle();
    workshop.press(pos2(520.0, 700.0), true);
    workshop.press(pos2(520.0, 700.0), false);
    workshop.settle();
    let filled = workshop.project().pattern;
    assert_eq!(filled.bead_count(), filled.grid().len());
    workshop
        .harness
        .key_press_modifiers(Modifiers::COMMAND, egui::Key::Z);
    workshop.settle();
    assert_eq!(workshop.project().pattern.beads(), painted.beads());
    let path = workshop.folder.join("dessin.perlune");
    workshop.project().save(&path).unwrap();
    workshop.open_file(&path);
    assert_eq!(workshop.project().pattern, painted);
    let options = perlune_export::PngOptions {
        pixels_per_mm: 8.0,
        marks: perlune_export::Marks::Letters,
        numbers: true,
    };
    assert!(!perlune_export::png(&painted, &options).unwrap().is_empty());
}
