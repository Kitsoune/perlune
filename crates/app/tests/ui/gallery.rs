use std::path::{Path, PathBuf};

use crate::workshop::Workshop;
use egui::{pos2, vec2};

fn folder() -> PathBuf {
    let folder = std::env::var_os("PERLUNE_GALLERY").expect("PERLUNE_GALLERY names a folder");
    PathBuf::from(folder)
}

fn capture(workshop: &mut Workshop, name: &str) {
    let image = workshop.harness.render().expect("a graphics adapter");
    image.save(folder().join(name)).unwrap();
}

fn photo(name: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../docs/samples")
        .join(name)
}

#[test]
#[ignore = "writes the pictures of the README"]
fn gallery() {
    let mut workshop = Workshop::open("gallery");
    workshop.harness.run_steps(120);
    capture(&mut workshop, "home.png");

    workshop.open_file(&photo("poppy.jpg"));
    workshop.wait_until_idle();
    capture(&mut workshop, "picture.png");
    workshop.click("Continuer");
    workshop.wait_until_idle();
    capture(&mut workshop, "work.png");
    workshop.click("Continuer");
    workshop.click_when_enabled("Simplifié");
    workshop.wait_until_idle();
    capture(&mut workshop, "result.png");
    workshop.click_when_enabled("Créer le patron");
    workshop.harness.run_steps(120);
    capture(&mut workshop, "editor.png");
    workshop.harness.hover_at(pos2(600.0, 400.0));
    workshop.harness.run_steps(2);
    for _ in 0..4 {
        workshop.click("Agrandir");
    }
    capture(&mut workshop, "editor-close.png");
    workshop.click("Voir tout");
    workshop.click("Sélection");
    workshop.drag(pos2(420.0, 380.0), pos2(560.0, 470.0));
    capture(&mut workshop, "selection.png");
    workshop.click("Exporter");
    capture(&mut workshop, "export.png");
    workshop.click("Annuler");
    workshop.click("Accueil");
    capture(&mut workshop, "unsaved.png");
    workshop.click("Ne pas enregistrer");
    workshop.click("Mes perles");
    workshop.click("DB0012");
    workshop.click("J'en ai");
    capture(&mut workshop, "beads.png");
}

#[test]
#[ignore = "writes the pictures of the README"]
fn loom_gallery() {
    let mut workshop = Workshop::open("loom-gallery");
    workshop.harness.set_size(vec2(1040.0, 680.0));
    let picture = workshop.picture();
    workshop.open_file(&picture);
    workshop.click("Enlever le fond");
    workshop.wait_until_idle();
    capture(&mut workshop, "background.png");
    workshop.click("Continuer");
    workshop.click("Métier à tisser");
    workshop.wait_until_idle();
    capture(&mut workshop, "loom-work.png");
    workshop.click("Continuer");
    workshop.click("Comparer");
    workshop.click("Personnalisé");
    workshop.wait_until_idle();
    capture(&mut workshop, "compare.png");
    workshop.click_when_enabled("Créer le patron");
    workshop.harness.run_steps(120);
    workshop.click("Gomme");
    workshop.drag(pos2(300.0, 300.0), pos2(420.0, 320.0));
    capture(&mut workshop, "loom-empty.png");
    workshop.click("Affichage");
    capture(&mut workshop, "display.png");
    workshop.harness.key_press(egui::Key::Escape);
    workshop.settle();
    workshop.click("Ajouter une couleur");
    capture(&mut workshop, "picker.png");
}

struct Film {
    frame: usize,
}

impl Film {
    fn hold(&mut self, workshop: &mut Workshop, frames: usize) {
        for _ in 0..frames {
            workshop.harness.run_steps(4);
            let name = format!("film/{:04}.png", self.frame);
            capture(workshop, &name);
            self.frame += 1;
        }
    }
}

#[test]
#[ignore = "writes the pictures of the README"]
fn demonstration() {
    std::fs::create_dir_all(folder().join("film")).unwrap();
    let mut film = Film { frame: 0 };
    let mut workshop = Workshop::open("film");
    film.hold(&mut workshop, 26);
    workshop.open_file(&photo("poppy.jpg"));
    workshop.wait_until_idle();
    film.hold(&mut workshop, 14);
    workshop.click("Continuer");
    workshop.wait_until_idle();
    film.hold(&mut workshop, 16);
    workshop.click("Continuer");
    workshop.wait_until_idle();
    for style in ["Fidèle", "Simplifié", "Contours"] {
        workshop.click(style);
        film.hold(&mut workshop, 10);
    }
    workshop.click_when_enabled("Créer le patron");
    film.hold(&mut workshop, 30);
    for _ in 0..3 {
        workshop.click("Agrandir");
        film.hold(&mut workshop, 4);
    }
    film.hold(&mut workshop, 14);
}
