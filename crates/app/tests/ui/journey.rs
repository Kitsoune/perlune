use std::time::Duration;

use crate::workshop::Workshop;
use egui::{Event, Modifiers, pos2};
use egui_kittest::kittest::Queryable;
use perlune_core::stitchable::{Issue, check};
use perlune_core::weave::Technique;

#[test]
fn a_first_pattern_is_created_in_a_few_clicks() {
    let mut workshop = Workshop::open("first");
    assert!(workshop.has("Choisir une image"));
    let picture = workshop.picture();
    workshop.open_file(&picture);
    workshop.click("Enlever le fond");
    workshop.click("Continuer");
    workshop.click("Continuer");
    workshop.click("Simplifié");
    workshop.click_when_enabled("Créer le patron");
    assert!(workshop.has("Perles du patron"));
    let project = workshop.project();
    assert_eq!(project.pattern.technique(), Technique::BrickStitch);
    assert!(project.pattern.bead_count() < project.pattern.grid().len());
    let loose = check(&project.pattern)
        .iter()
        .any(|issue| matches!(issue, Issue::LooseBeads(_)));
    assert!(!loose);
    assert!(project.source.is_some());
}

#[test]
fn loom_patterns_are_rectangles_without_empty_cells() {
    let mut workshop = Workshop::open("loom");
    let picture = workshop.picture();
    workshop.open_file(&picture);
    workshop.click("Enlever le fond");
    workshop.click("Continuer");
    workshop.click("Métier à tisser");
    assert!(workshop.has("Perle de fond"));
    workshop.click("Continuer");
    workshop.click_when_enabled("Créer le patron");
    let pattern = workshop.project().pattern;
    assert_eq!(pattern.technique(), Technique::Loom);
    assert_eq!(pattern.bead_count(), pattern.grid().len());
    assert!(workshop.has("fils de chaîne"));
}

#[test]
fn painting_undoing_and_saving_shortcuts_work() {
    let mut workshop = Workshop::open("paint");
    workshop.create_default_pattern();
    std::thread::sleep(Duration::from_millis(30));
    workshop.harness.run_steps(90);
    let before = workshop.project().pattern;
    let least_used = before.usage().last().unwrap().slot;
    let code = before.bead(least_used).code.clone();
    workshop.click(&code);
    workshop.drag(pos2(440.0, 420.0), pos2(620.0, 470.0));
    let painted = workshop.project().pattern;
    assert_ne!(painted.beads(), before.beads());
    workshop
        .harness
        .key_press_modifiers(Modifiers::COMMAND, egui::Key::Z);
    workshop.settle();
    assert_eq!(workshop.project().pattern.beads(), before.beads());
    workshop
        .harness
        .key_press_modifiers(Modifiers::COMMAND, egui::Key::Y);
    workshop.settle();
    assert_eq!(workshop.project().pattern.beads(), painted.beads());
}

#[test]
fn leaving_with_unsaved_work_asks_first() {
    let mut workshop = Workshop::open("unsaved");
    workshop.create_default_pattern();
    workshop.click("Accueil");
    assert!(workshop.has("Enregistrer ce patron ?"));
    workshop.click("Ne pas enregistrer");
    assert!(workshop.has("Choisir une image"));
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
    assert_eq!(
        reopened.source.unwrap().settings,
        project.source.unwrap().settings
    );
    workshop.click("Accueil");
    assert!(workshop.has("Patrons récents"));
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
    assert!(workshop.has("Choisir une image"));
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
    assert!(workshop.has("Choisir une image"));
}

#[test]
fn the_interface_switches_to_english() {
    let mut workshop = Workshop::open("english");
    workshop.click("English");
    workshop.wait_for("Choose a picture");
    assert!(!workshop.has("Choisir une image"));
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
