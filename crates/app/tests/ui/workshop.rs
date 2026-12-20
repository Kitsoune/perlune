use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use egui::accesskit::Role;
use egui::{Event, Modifiers, PointerButton, Pos2, vec2};
use egui_kittest::kittest::{NodeT, Queryable};
use egui_kittest::{Harness, Node};
use image::{Rgba, RgbaImage};
use perlune::PerluneApp;
use perlune_core::project::Project;

const PATIENCE: Duration = Duration::from_secs(60);

pub struct Workshop {
    pub harness: Harness<'static, PerluneApp>,
    pub folder: PathBuf,
}

impl Workshop {
    pub fn open(name: &str) -> Self {
        Self::open_with(name, "{}")
    }

    pub fn open_in_english(name: &str) -> Self {
        Self::open_with(name, r#"{"language": "english"}"#)
    }

    fn open_with(name: &str, settings: &str) -> Self {
        let folder = std::env::temp_dir().join(format!("perlune-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&folder);
        std::fs::create_dir_all(&folder).unwrap();
        let data = folder.join("data");
        std::fs::create_dir_all(&data).unwrap();
        std::fs::write(data.join("settings.json"), settings).unwrap();
        let harness = Harness::builder()
            .with_size(vec2(1320.0, 860.0))
            .with_max_steps(400)
            .build_eframe(move |creation| {
                let mut app = PerluneApp::new(&creation.egui_ctx, data);
                app.skip_intro();
                app
            });
        let mut workshop = Self { harness, folder };
        workshop.settle();
        workshop
    }

    pub fn settle(&mut self) {
        self.harness.run_steps(8);
    }

    pub fn wait_until_idle(&mut self) {
        let started = Instant::now();
        while self.harness.state().is_computing() {
            assert!(started.elapsed() < PATIENCE, "the conversion never ends");
            std::thread::sleep(Duration::from_millis(20));
            self.harness.run_steps(2);
        }
        self.settle();
    }

    pub fn wait_for(&mut self, label: &str) {
        let started = Instant::now();
        while !self.has(label) {
            assert!(started.elapsed() < PATIENCE, "never saw {label}");
            std::thread::sleep(Duration::from_millis(20));
            self.harness.run_steps(2);
        }
    }

    pub fn click(&mut self, label: &str) {
        let target = self
            .control(label)
            .unwrap_or_else(|| panic!("no control {label}"));
        target.click();
        self.settle();
    }

    fn control<'a>(&'a self, label: &'a str) -> Option<Node<'a>> {
        self.harness
            .query_all_by_label_contains(label)
            .find(|node| node.accesskit_node().role() != Role::Label)
    }

    pub fn click_when_enabled(&mut self, label: &str) {
        let started = Instant::now();
        while self
            .control(label)
            .is_none_or(|node| node.accesskit_node().is_disabled())
        {
            assert!(started.elapsed() < PATIENCE, "{label} stayed disabled");
            std::thread::sleep(Duration::from_millis(20));
            self.harness.run_steps(2);
        }
        self.click(label);
    }

    pub fn open_file(&mut self, path: &Path) {
        let ctx = self.harness.ctx.clone();
        self.harness.state_mut().open_file(&ctx, path);
        self.settle();
    }

    pub fn read_beadwork(&mut self, path: &Path) {
        let ctx = self.harness.ctx.clone();
        self.harness.state_mut().read_beadwork(&ctx, path);
        self.settle();
    }

    pub fn drag(&mut self, from: Pos2, to: Pos2) {
        self.drag_along(&[from, to]);
    }

    pub fn drag_along(&mut self, points: &[Pos2]) {
        self.press(points[0], true);
        for leg in points.windows(2) {
            for step in 1..=6 {
                let position = leg[0] + (leg[1] - leg[0]) * (step as f32 / 6.0);
                self.harness.event(Event::PointerMoved(position));
                self.harness.run_steps(1);
            }
        }
        self.press(points[points.len() - 1], false);
        self.settle();
    }

    pub fn press(&mut self, position: Pos2, pressed: bool) {
        self.harness.event(Event::PointerMoved(position));
        self.harness.run_steps(1);
        self.harness.event(Event::PointerButton {
            pos: position,
            button: PointerButton::Primary,
            pressed,
            modifiers: Modifiers::NONE,
        });
        self.harness.run_steps(1);
    }

    pub fn picture(&self) -> PathBuf {
        let path = self.folder.join("coquelicot.png");
        RgbaImage::from_fn(420, 360, |x, y| {
            let (dx, dy) = (x as f32 - 210.0, y as f32 - 180.0);
            let radius = 120.0 + 26.0 * (5.0 * dy.atan2(dx)).cos();
            match dx.hypot(dy) {
                distance if distance < 34.0 => Rgba([24, 20, 22, 255]),
                distance if distance < radius => Rgba([196, 24, 34, 255]),
                _ => Rgba([250, 250, 250, 255]),
            }
        })
        .save(&path)
        .unwrap();
        path
    }

    pub fn reach_motif_step(&mut self) {
        let picture = self.picture();
        self.open_file(&picture);
        self.click("Continuer");
        self.wait_until_idle();
        self.click_when_enabled("Continuer");
        self.wait_until_idle();
    }

    pub fn create_default_pattern(&mut self) {
        self.reach_motif_step();
        self.click_when_enabled("Créer le patron");
        self.harness.run_steps(90);
    }

    pub fn selected_pixels(&self) -> usize {
        self.harness
            .state()
            .selected_pixels()
            .expect("a picture is being cut out")
    }

    pub fn has(&self, label: &str) -> bool {
        self.harness
            .query_all_by_label_contains(label)
            .next()
            .is_some()
    }

    pub fn project(&self) -> Project {
        self.harness
            .state()
            .open_project_snapshot()
            .expect("an editor is open")
    }
}

impl Drop for Workshop {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.folder);
    }
}
