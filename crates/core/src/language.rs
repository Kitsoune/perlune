use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Language {
    #[default]
    French,
    English,
}

impl Language {
    pub fn decimal(self, value: f32, digits: usize) -> String {
        let text = format!("{value:.digits$}");
        match self {
            Self::French => text.replace('.', ","),
            Self::English => text,
        }
    }
}
