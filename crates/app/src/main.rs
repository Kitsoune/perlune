#![windows_subsystem = "windows"]

use std::panic::catch_unwind;
use std::path::PathBuf;

use directories::ProjectDirs;
use eframe::{NativeOptions, Renderer};
use egui::{IconData, ViewportBuilder};
use perlune::PerluneApp;
use rfd::{MessageDialog, MessageLevel};

fn main() {
    let has_opened =
        catch_unwind(|| open_window(Renderer::Glow)).is_ok_and(|result| result.is_ok());
    if has_opened {
        return;
    }
    let opened = open_window(Renderer::Wgpu);
    if let Err(error) = opened {
        MessageDialog::new()
            .set_level(MessageLevel::Error)
            .set_title("Perlune")
            .set_description(format!(
                "Perlune ne peut pas s'afficher sur cet ordinateur. Mettez à jour le pilote de la carte graphique, puis réessayez.\n\n\
                 Perlune cannot be displayed on this computer. Update the graphics driver, then try again.\n\n{error}"
            ))
            .show();
    }
}

fn open_window(renderer: Renderer) -> eframe::Result {
    let options = NativeOptions {
        viewport: ViewportBuilder::default()
            .with_title("Perlune")
            .with_icon(window_icon())
            .with_inner_size([1320.0, 860.0])
            .with_min_inner_size([1040.0, 680.0])
            .with_drag_and_drop(true),
        renderer,
        ..Default::default()
    };
    eframe::run_native(
        "Perlune",
        options,
        Box::new(|creation| {
            let mut app = PerluneApp::new(&creation.egui_ctx, data_folder());
            if let Some(file) = std::env::args_os().nth(1) {
                app.open_file(&creation.egui_ctx, &PathBuf::from(file));
            }
            Ok(Box::new(app))
        }),
    )
}

fn data_folder() -> PathBuf {
    ProjectDirs::from("", "", "Perlune").map_or_else(
        || std::env::temp_dir().join("perlune"),
        |folders| folders.data_dir().to_owned(),
    )
}

fn window_icon() -> IconData {
    let icon = image::load_from_memory(include_bytes!("../assets/icon.png"))
        .expect("the embedded icon is a valid PNG")
        .into_rgba8();
    let (width, height) = icon.dimensions();
    IconData {
        rgba: icon.into_raw(),
        width,
        height,
    }
}
