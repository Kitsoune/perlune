use std::path::PathBuf;

use perlune_core::format::Creation;
use perlune_core::project::Project;

pub enum Action {
    Create(Creation),
    RebuildFromPhoto,
    Back,
    Home,
    ChooseImage,
    ChooseProject,
    OpenProject(PathBuf),
    ShowBeads,
    StartEditing(Box<Project>, String),
    Rework,
    Save,
    Export,
}
