//! Settings file. The shipped `framework-glow.toml` is also the built-in default.

use std::{collections::BTreeMap, fs, io, path::Path};

use serde::Deserialize;

const DEFAULTS: &str = include_str!("../framework-glow.toml");
/// Very short steps would keep the CPU and embedded controller busy.
const STEP_MS: std::ops::RangeInclusive<u64> = 20..=60_000;

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Colour {
    Red,
    Yellow,
    Green,
    White,
    Amber,
}

impl Colour {
    pub fn name(self) -> &'static str {
        match self {
            Self::Red => "red",
            Self::Yellow => "yellow",
            Self::Green => "green",
            Self::White => "white",
            Self::Amber => "amber",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Shade {
    Off,
    Battery,
    #[serde(untagged)]
    Colour(Colour),
}

/// A shade and how long to show it, in milliseconds.
pub type Step = (Shade, u64);

#[derive(Clone, Debug, PartialEq)]
pub struct Config {
    /// Lowest percentage and colour of each level, in ascending order.
    pub levels: Vec<(u8, Colour)>,
    pub animations: Animations,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Animations {
    pub fingerprint_wait: Vec<Step>,
    pub fingerprint_match: Vec<Step>,
    pub fingerprint_no_match: Vec<Step>,
    pub charger_connected: Vec<Step>,
    pub battery_low: Vec<Step>,
}

#[derive(Default, Deserialize)]
#[serde(deny_unknown_fields)]
struct File {
    levels: Option<BTreeMap<Colour, u8>>,
    #[serde(default)]
    animations: FileAnimations,
}

#[derive(Default, Deserialize)]
#[serde(deny_unknown_fields)]
struct FileAnimations {
    fingerprint_wait: Option<Vec<Step>>,
    fingerprint_match: Option<Vec<Step>>,
    fingerprint_no_match: Option<Vec<Step>>,
    charger_connected: Option<Vec<Step>>,
    battery_low: Option<Vec<Step>>,
}

impl Default for Config {
    fn default() -> Self {
        let empty = Self {
            levels: Vec::new(),
            animations: Animations {
                fingerprint_wait: Vec::new(),
                fingerprint_match: Vec::new(),
                fingerprint_no_match: Vec::new(),
                charger_connected: Vec::new(),
                battery_low: Vec::new(),
            },
        };
        empty.merge(DEFAULTS).expect("built-in settings are valid")
    }
}

impl Config {
    /// Reads `path` over the defaults. A missing file means defaults.
    pub fn load(path: &Path) -> Result<Self, String> {
        let text = match fs::read_to_string(path) {
            Ok(text) => text,
            Err(e) if e.kind() == io::ErrorKind::NotFound => String::new(),
            Err(e) => return Err(format!("{}: {e}", path.display())),
        };
        Self::default()
            .merge(&text)
            .map_err(|e| format!("{}: {e}", path.display()))
    }

    fn merge(mut self, text: &str) -> Result<Self, String> {
        let file: File = toml::from_str(text).map_err(|e| e.to_string())?;
        if let Some(levels) = file.levels {
            self.levels = levels.into_iter().map(|(c, low)| (low, c)).collect();
            self.levels.sort();
        }
        let (old, new) = (&mut self.animations, file.animations);
        for (name, old, new) in [
            (
                "fingerprint_wait",
                &mut old.fingerprint_wait,
                new.fingerprint_wait,
            ),
            (
                "fingerprint_match",
                &mut old.fingerprint_match,
                new.fingerprint_match,
            ),
            (
                "fingerprint_no_match",
                &mut old.fingerprint_no_match,
                new.fingerprint_no_match,
            ),
            (
                "charger_connected",
                &mut old.charger_connected,
                new.charger_connected,
            ),
            ("battery_low", &mut old.battery_low, new.battery_low),
        ] {
            let Some(new) = new else { continue };
            if let Some((_, ms)) = new.iter().find(|(_, ms)| !STEP_MS.contains(ms)) {
                return Err(format!(
                    "animations.{name}: {ms} ms is outside {} to {} ms",
                    STEP_MS.start(),
                    STEP_MS.end()
                ));
            }
            *old = new;
        }
        self.check_levels()?;
        Ok(self)
    }

    fn check_levels(&self) -> Result<(), String> {
        if self.levels.first().is_none_or(|(low, _)| *low != 0) {
            return Err("levels: one colour must start at 0".into());
        }
        if let Some((low, _)) = self.levels.iter().find(|(low, _)| *low > 100) {
            return Err(format!("levels: {low} is above 100"));
        }
        if let Some(pair) = self.levels.windows(2).find(|p| p[0].0 == p[1].0) {
            return Err(format!("levels: two colours start at {}", pair[0].0));
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn parse(text: &str) -> Result<Config, String> {
        Config::default().merge(text)
    }

    #[test]
    fn empty_file_keeps_defaults() {
        let config = parse("").unwrap();
        assert_eq!(config, Config::default());
        assert_eq!(
            config.levels,
            [
                (0, Colour::Red),
                (20, Colour::Yellow),
                (50, Colour::Green),
                (90, Colour::White)
            ]
        );
    }

    #[test]
    fn overrides_only_what_is_set() {
        let config = parse(
            "[levels]\namber = 0\ngreen = 40\n[animations]\nbattery_low = []\n\
             charger_connected = [[\"battery\", 50], [\"off\", 60], [\"red\", 70]]",
        )
        .unwrap();
        assert_eq!(config.levels, [(0, Colour::Amber), (40, Colour::Green)]);
        assert!(config.animations.battery_low.is_empty());
        assert_eq!(
            config.animations.charger_connected,
            [
                (Shade::Battery, 50),
                (Shade::Off, 60),
                (Shade::Colour(Colour::Red), 70)
            ]
        );
        assert_eq!(
            config.animations.fingerprint_wait,
            Config::default().animations.fingerprint_wait
        );
    }

    #[test]
    fn rejects_mistakes() {
        for (text, want) in [
            ("[levels]\nred = 5", "must start at 0"),
            ("[levels]\nred = 0\ngreen = 101", "above 100"),
            ("[levels]\nred = 0\ngreen = 0", "two colours"),
            ("[levels]\npurple = 0", "purple"),
            ("[level]\nred = 0", "level"),
            ("[animations]\nbattery_low = [[\"red\", 0]]", "outside"),
            ("[animations]\nblink = []", "blink"),
        ] {
            let error = parse(text).unwrap_err();
            assert!(error.contains(want), "{text:?} gave {error:?}");
        }
    }

    #[test]
    fn missing_file_means_defaults() {
        let config = Config::load(Path::new("/nonexistent/glow.toml")).unwrap();
        assert_eq!(config, Config::default());
    }
}
