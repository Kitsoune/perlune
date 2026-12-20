use std::fs::{self, File};
use std::io::Write;
use std::path::Path;

use base64::Engine;
use base64::engine::general_purpose::STANDARD;
use serde::{Deserialize, Serialize};

use crate::convert::{Style, Tuning};
use crate::pattern::Pattern;
use crate::photo::{Adjustments, Photo, PhotoError};

pub const EXTENSION: &str = "perlune";
pub const FORMAT_VERSION: u32 = 1;
const FORMAT_NAME: &str = "perlune-project";

#[derive(Debug, thiserror::Error)]
pub enum FileError {
    #[error("the file cannot be read or written: {0}")]
    Io(#[from] std::io::Error),
    #[error("the file is damaged: {0}")]
    Damaged(#[from] serde_json::Error),
    #[error("this file is not a Perlune project")]
    NotAProject,
    #[error("this project was created by a newer version (format {0})")]
    TooRecent(u32),
    #[error("the source image is damaged: {0}")]
    DamagedImage(#[from] PhotoError),
    #[error("the source image is damaged")]
    DamagedEncoding,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Project {
    pub pattern: Pattern,
    pub source: Option<Source>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Source {
    pub photo: Photo,
    pub settings: SourceSettings,
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct SourceSettings {
    pub adjustments: Adjustments,
    pub style: Style,
    pub tuning: Tuning,
    pub max_colors: usize,
}

#[derive(Serialize, Deserialize)]
struct ProjectFile {
    format: String,
    version: u32,
    pattern: Pattern,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    source: Option<SourceFile>,
}

#[derive(Serialize, Deserialize)]
struct SourceFile {
    settings: SourceSettings,
    image_base64: String,
}

#[derive(Deserialize)]
struct Header {
    format: String,
    version: u32,
}

impl Project {
    pub fn to_bytes(&self) -> Result<Vec<u8>, FileError> {
        let source = self
            .source
            .as_ref()
            .map(|source| {
                Ok::<_, PhotoError>(SourceFile {
                    settings: source.settings,
                    image_base64: STANDARD.encode(source.photo.encode()?),
                })
            })
            .transpose()?;
        Ok(serde_json::to_vec(&ProjectFile {
            format: FORMAT_NAME.to_owned(),
            version: FORMAT_VERSION,
            pattern: self.pattern.clone(),
            source,
        })?)
    }

    pub fn from_bytes(bytes: &[u8]) -> Result<Self, FileError> {
        let header: Header = serde_json::from_slice(bytes).map_err(|_| FileError::NotAProject)?;
        if header.format != FORMAT_NAME {
            return Err(FileError::NotAProject);
        }
        if header.version > FORMAT_VERSION {
            return Err(FileError::TooRecent(header.version));
        }
        let file: ProjectFile = serde_json::from_slice(bytes)?;
        let source = file
            .source
            .map(|source| {
                let image = STANDARD
                    .decode(source.image_base64)
                    .map_err(|_| FileError::DamagedEncoding)?;
                Ok::<_, FileError>(Source {
                    photo: Photo::from_bytes(&image)?,
                    settings: source.settings,
                })
            })
            .transpose()?;
        Ok(Self {
            pattern: file.pattern,
            source,
        })
    }

    pub fn save(&self, path: &Path) -> Result<(), FileError> {
        write_atomically(path, &self.to_bytes()?)
    }

    pub fn load(path: &Path) -> Result<Self, FileError> {
        Self::from_bytes(&fs::read(path)?)
    }
}

pub fn write_atomically(path: &Path, bytes: &[u8]) -> Result<(), FileError> {
    if let Some(folder) = path.parent() {
        fs::create_dir_all(folder)?;
    }
    let mut temporary_name = path.file_name().unwrap_or_default().to_owned();
    temporary_name.push(".tmp");
    let temporary = path.with_file_name(temporary_name);
    let mut file = File::create(&temporary)?;
    file.write_all(bytes)?;
    file.sync_all()?;
    drop(file);
    fs::rename(&temporary, path)?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use image::{Rgba, RgbaImage};

    use super::*;
    use crate::bead::find_in_catalog;
    use crate::weave::{Grid, Technique};

    fn project(technique: Technique) -> Project {
        let grid = Grid::new(technique, 8, 6).unwrap();
        let palette = vec![find_in_catalog("DB0723").unwrap().clone()];
        let mut beads = vec![Some(0); grid.len()];
        beads[3] = None;
        let mut pixels = RgbaImage::from_pixel(12, 9, Rgba([200, 30, 40, 255]));
        pixels.put_pixel(0, 0, Rgba([0, 0, 0, 0]));
        Project {
            pattern: Pattern::new(grid, palette, beads).unwrap(),
            source: Some(Source {
                photo: Photo::from_pixels(pixels),
                settings: SourceSettings {
                    adjustments: Adjustments {
                        brightness: 0.25,
                        background_tolerance: Some(9.5),
                        ..Adjustments::default()
                    },
                    style: Style::Outlines,
                    tuning: Tuning::preset(Style::Outlines),
                    max_colors: 14,
                },
            }),
        }
    }

    #[test]
    fn projects_reopen_exactly_as_saved() {
        let folder = std::env::temp_dir().join(format!("perlune-project-{}", std::process::id()));
        for technique in [Technique::BrickStitch, Technique::Loom] {
            let path = folder.join("étoile de mer.perlune");
            let project = project(technique);
            project.save(&path).unwrap();
            project.save(&path).unwrap();
            assert_eq!(Project::load(&path).unwrap(), project);
            assert_eq!(fs::read_dir(&folder).unwrap().count(), 1);
        }
        fs::remove_dir_all(folder).unwrap();
    }

    #[test]
    fn foreign_newer_and_truncated_files_are_explained() {
        let bytes = project(Technique::Loom).to_bytes().unwrap();
        let text = String::from_utf8(bytes.clone()).unwrap();
        let newer = text.replacen("\"version\":1", "\"version\":99", 1);
        assert!(matches!(
            Project::from_bytes(newer.as_bytes()),
            Err(FileError::TooRecent(99))
        ));
        for foreign in ["", "{}", "hello", r#"{"format":"other","version":1}"#] {
            assert!(matches!(
                Project::from_bytes(foreign.as_bytes()),
                Err(FileError::NotAProject)
            ));
        }
        assert!(Project::from_bytes(&bytes[..bytes.len() / 2]).is_err());
        let damaged = text.replacen("\"image_base64\":\"", "\"image_base64\":\"!", 1);
        assert!(matches!(
            Project::from_bytes(damaged.as_bytes()),
            Err(FileError::DamagedEncoding)
        ));
    }
}
