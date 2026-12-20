use serde_json::{Value, json};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum Work {
    #[default]
    Idle,
    PreparingPicture,
    BrickStitch,
    Loom,
}

impl Work {
    fn state_text(self) -> &'static str {
        match self {
            Work::Idle => "Looking for an idea",
            Work::PreparingPicture => "Preparing a picture",
            Work::BrickStitch => "Designing a Brick Stitch pattern",
            Work::Loom => "Designing a bead loom pattern",
        }
    }

    fn small_image(self) -> Option<(&'static str, &'static str)> {
        match self {
            Work::BrickStitch => Some(("brick-stitch", "Brick Stitch")),
            Work::Loom => Some(("loom", "Bead loom")),
            _ => None,
        }
    }
}

pub fn build_activity(work: Work, started_at: u64) -> Value {
    let mut assets = json!({ "large_image": "perlune", "large_text": "Perlune" });
    if let Some((key, text)) = work.small_image() {
        assets["small_image"] = json!(key);
        assets["small_text"] = json!(text);
    }
    json!({
        "details": "Creating bead patterns",
        "state": work.state_text(),
        "timestamps": { "start": started_at },
        "assets": assets,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn keys(value: &Value) -> Vec<&str> {
        let mut names: Vec<&str> = value
            .as_object()
            .unwrap()
            .keys()
            .map(String::as_str)
            .collect();
        names.sort();
        names
    }

    #[test]
    fn only_expected_keys_are_sent() {
        let activity = build_activity(Work::Loom, 5);
        assert_eq!(
            keys(&activity),
            ["assets", "details", "state", "timestamps"]
        );
        assert_eq!(
            keys(&activity["assets"]),
            ["large_image", "large_text", "small_image", "small_text"]
        );
        assert_eq!(keys(&activity["timestamps"]), ["start"]);
    }

    #[test]
    fn idle_has_no_small_image_and_texts_fit_limits() {
        let idle = build_activity(Work::Idle, 1);
        assert_eq!(keys(&idle["assets"]), ["large_image", "large_text"]);
        for work in [
            Work::Idle,
            Work::PreparingPicture,
            Work::BrickStitch,
            Work::Loom,
        ] {
            let text = build_activity(work, 1)["state"].as_str().unwrap().len();
            assert!((2..=128).contains(&text));
        }
        assert_eq!(
            build_activity(Work::BrickStitch, 1)["assets"]["small_image"],
            "brick-stitch"
        );
    }
}
