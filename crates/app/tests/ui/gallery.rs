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

fn sample(name: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../docs/samples")
        .join(name)
}

#[test]
#[ignore = "writes the pictures of the README"]
fn gallery() {
    let mut workshop = Workshop::open("gallery");
    for name in ["sample-brooch", "sample-earrings", "sample-custom"] {
        let source = Path::new(env!("CARGO_MANIFEST_DIR")).join(format!("assets/{name}.perlune"));
        let copy = workshop.folder.join(match name {
            "sample-brooch" => "Broche chat roux.perlune",
            "sample-earrings" => "Boucles casse-noisette.perlune",
            _ => "Hibou.perlune",
        });
        std::fs::copy(source, &copy).unwrap();
        workshop.open_file(&copy);
        workshop.click("Accueil");
    }
    workshop.harness.run_steps(60);
    capture(&mut workshop, "home.png");

    workshop.click("Boucles d'oreilles");
    capture(&mut workshop, "format.png");
    workshop.click("Continuer");
    capture(&mut workshop, "drop.png");
    workshop.open_file(&sample("poppy.jpg"));
    workshop.wait_until_idle();
    capture(&mut workshop, "cutout.png");
    workshop.click("Pinceau");
    workshop.click("Enlever");
    workshop.drag(pos2(700.0, 300.0), pos2(900.0, 360.0));
    workshop.click("Polygone");
    capture(&mut workshop, "cutout-brush.png");

    workshop.open_file(&sample("nutcracker.png"));
    workshop.wait_until_idle();
    workshop.click_when_enabled("Continuer");
    workshop.wait_until_idle();
    capture(&mut workshop, "motif.png");
    workshop.click("Comparer");
    workshop.click("Manuel");
    workshop.wait_until_idle();
    capture(&mut workshop, "motif-manual.png");
    workshop.click("Reconnaissance");
    workshop.wait_until_idle();
    workshop.click_when_enabled("Créer le patron");
    workshop.harness.run_steps(120);
    capture(&mut workshop, "editor.png");
    workshop.click("Exporter");
    capture(&mut workshop, "export.png");
}

#[test]
#[ignore = "writes the pictures of the README"]
fn small_window_gallery() {
    let mut workshop = Workshop::open("small-gallery");
    workshop.harness.set_size(vec2(1040.0, 680.0));
    workshop.settle();
    capture(&mut workshop, "small-home.png");
    workshop.click("Réglages");
    capture(&mut workshop, "small-settings.png");
    workshop.harness.key_press(egui::Key::Escape);
    workshop.settle();
    workshop.click("Bracelet");
    capture(&mut workshop, "small-format.png");
    workshop.click("Continuer");
    workshop.open_file(&sample("owl.png"));
    workshop.wait_until_idle();
    capture(&mut workshop, "small-cutout.png");
    workshop.click_when_enabled("Continuer");
    workshop.wait_until_idle();
    capture(&mut workshop, "small-motif.png");
}

#[test]
#[ignore = "needs the private reference photos"]
fn private_gallery() {
    let private = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../prive");
    let mut workshop = Workshop::open("private-gallery");
    workshop.click("Boucles d'oreilles");
    workshop.click("Continuer");
    workshop.open_file(&private.join("penguin-crop.png"));
    workshop.wait_for("montre déjà un ouvrage");
    capture(&mut workshop, "pingouin-propose.png");
    workshop.click("Relire les perles");
    workshop.wait_until_idle();
    workshop.click_when_enabled("Continuer");
    for _ in 0..3 {
        workshop.settle();
        workshop.wait_until_idle();
    }
    capture(&mut workshop, "pingouin-relu.png");
    workshop.click("Retour");
    workshop.click("Retour");
    for (file, name) in [
        ("penguin-crop.png", "pingouin"),
        ("boucles-casse-noisette.png", "boucles"),
    ] {
        workshop.read_beadwork(&private.join(file));
        workshop.wait_until_idle();
        capture(&mut workshop, &format!("lecture-{name}-1.png"));
        workshop.click_when_enabled("Continuer");
        for _ in 0..3 {
            workshop.settle();
            workshop.wait_until_idle();
        }
        capture(&mut workshop, &format!("lecture-{name}-2.png"));
    }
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
    let film_folder = folder().join("film");
    let _ = std::fs::remove_dir_all(&film_folder);
    std::fs::create_dir_all(film_folder).unwrap();
    let mut film = Film { frame: 0 };
    let mut workshop = Workshop::open("film");
    film.hold(&mut workshop, 16);
    workshop.click("Boucles d'oreilles");
    film.hold(&mut workshop, 12);
    workshop.click("Continuer");
    workshop.open_file(&sample("nutcracker.png"));
    workshop.wait_until_idle();
    film.hold(&mut workshop, 14);
    workshop.click_when_enabled("Continuer");
    workshop.wait_until_idle();
    for style in ["Reconnaissance", "Silhouette", "Couleurs", "Reconnaissance"] {
        workshop.click(style);
        workshop.wait_until_idle();
        film.hold(&mut workshop, 10);
    }
    workshop.click_when_enabled("Créer le patron");
    film.hold(&mut workshop, 34);
}
