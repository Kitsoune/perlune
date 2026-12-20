use std::fs::{self, File};
use std::io::Write;
use std::path::Path;

use base64::Engine;
use base64::engine::general_purpose::STANDARD;
use serde::{Deserialize, Serialize};

use crate::band::Arrangement;
use crate::convert::{Style, Tuning};
use crate::format::{Creation, Format, Size, USUAL_BAND_MM};
use crate::mask::{Mask, MaskError};
use crate::pattern::Pattern;
use crate::photo::{Adjustments, Photo, PhotoError};

pub const EXTENSION: &str = "perlune";
pub const FORMAT_VERSION: u32 = 2;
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
    #[error("the selection is damaged: {0}")]
    DamagedMask(#[from] MaskError),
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
    pub mask: Option<Mask>,
    pub settings: SourceSettings,
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct SourceSettings {
    pub adjustments: Adjustments,
    pub style: Style,
    pub tuning: Tuning,
    pub max_colors: usize,
    #[serde(default = "free_format")]
    pub format: Format,
    #[serde(default)]
    pub band: Band,
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Band {
    pub length_mm: f32,
    pub repeat_gap: Option<usize>,
}

impl Default for Band {
    fn default() -> Self {
        Self {
            length_mm: USUAL_BAND_MM,
            repeat_gap: Some(3),
        }
    }
}

impl Band {
    pub fn arrangement(self) -> Arrangement {
        self.repeat_gap
            .map_or(Arrangement::Centered, |gap| Arrangement::Repeated { gap })
    }
}

fn free_format() -> Format {
    Format::new(Creation::Custom, Size::Classic)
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
    #[serde(default, skip_serializing_if = "Option::is_none")]
    mask_base64: Option<String>,
}

#[derive(Default, Deserialize)]
struct FirstVersion {
    source: Option<FirstVersionSource>,
}

#[derive(Deserialize)]
struct FirstVersionSource {
    settings: FirstVersionSettings,
}

#[derive(Deserialize)]
struct FirstVersionSettings {
    adjustments: FirstVersionAdjustments,
}

#[derive(Deserialize)]
struct FirstVersionAdjustments {
    background_tolerance: Option<f32>,
}

impl FirstVersion {
    fn background_tolerance(bytes: &[u8]) -> Option<f32> {
        let file: Self = serde_json::from_slice(bytes).unwrap_or_default();
        file.source?.settings.adjustments.background_tolerance
    }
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
                let mask = source.mask.as_ref().map(Mask::encode).transpose()?;
                Ok::<_, FileError>(SourceFile {
                    settings: source.settings,
                    image_base64: STANDARD.encode(source.photo.encode()?),
                    mask_base64: mask.map(|bytes| STANDARD.encode(bytes)),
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
                let decode = |text: String| {
                    STANDARD
                        .decode(text)
                        .map_err(|_| FileError::DamagedEncoding)
                };
                let photo = Photo::from_bytes(&decode(source.image_base64)?)?;
                let mask = match source.mask_base64 {
                    Some(text) => Some(Mask::decode(&decode(text)?)?),
                    None => FirstVersion::background_tolerance(bytes).map(|tolerance| {
                        photo.plain_background_mask(source.settings.adjustments.crop, tolerance)
                    }),
                };
                Ok::<_, FileError>(Source {
                    photo,
                    mask,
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
                mask: Some(Mask::from_fn(12, 9, |x, y| x > 2 && y < 7)),
                settings: SourceSettings {
                    adjustments: Adjustments {
                        brightness: 0.25,
                        ..Adjustments::default()
                    },
                    style: Style::Recognition,
                    tuning: Tuning::preset(Style::Recognition),
                    max_colors: 14,
                    format: Format::new(Creation::Brooch, Size::Large),
                    band: Band::default(),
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
        let newer = text.replacen("\"version\":2", "\"version\":99", 1);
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

    #[test]
    fn projects_of_the_first_version_still_open() {
        let mut pixels = RgbaImage::from_pixel(20, 20, Rgba([250, 250, 250, 255]));
        for (x, y) in (6..14).flat_map(|x| (6..14).map(move |y| (x, y))) {
            pixels.put_pixel(x, y, Rgba([190, 20, 30, 255]));
        }
        let image = STANDARD.encode(Photo::from_pixels(pixels).encode().unwrap());
        let file = format!(
            r##"{{"format":"perlune-project","version":1,
            "pattern":{{"grid":{{"technique":"loom","columns":2,"rows":2}},
            "palette":[{{"code":"DB0723","name":"Opaque Red","color":"#B5121B"}}],
            "rows":[[0,0],[0,0]]}},
            "source":{{"settings":{{"adjustments":{{"crop":{{"x":0.0,"y":0.0,"width":1.0,"height":1.0}},
            "brightness":0.1,"contrast":0.0,"background_tolerance":14.0}},
            "style":"outlines","tuning":{{"smoothing":4.0,"outlines":0.8,"dithering":0.0}},
            "max_colors":9}},"image_base64":"{image}"}}}}"##
        );
        let source = Project::from_bytes(file.as_bytes())
            .unwrap()
            .source
            .unwrap();
        let mask = source.mask.unwrap();
        assert!(mask.is_kept(10, 10) && !mask.is_kept(1, 1));
        assert_eq!(source.settings.style, Style::Recognition);
        assert_eq!(source.settings.tuning.flatness, 0.5);
        assert_eq!(source.settings.tuning.detail, 0.8);
        assert_eq!(source.settings.format.creation, Creation::Custom);
    }
}
