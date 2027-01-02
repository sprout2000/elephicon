//! Settings saved in the config directory of the app.

use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Mutex;

use serde::{Deserialize, Serialize};

use crate::png2icons::Quality;

#[derive(Clone, Debug, Deserialize, PartialEq, Serialize)]
#[serde(default)]
pub struct Settings {
    /// Create icons on the desktop instead of the folder of the PNG file.
    pub desktop: bool,
    /// 0 (low) to 2 (high)
    pub quality: u8,
    /// Use bitmaps for the smaller sizes of ICO files.
    pub bmp: bool,
    pub language: Option<String>,
    /// Window position in physical pixels.
    pub position: Option<(i32, i32)>,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            desktop: true,
            quality: 2,
            bmp: true,
            language: None,
            position: None,
        }
    }
}

impl Settings {
    pub fn quality(&self) -> Quality {
        match self.quality {
            0 => Quality::NearestNeighbor,
            1 => Quality::Bicubic,
            _ => Quality::Bezier,
        }
    }
}

pub struct Store {
    path: PathBuf,
    settings: Mutex<Settings>,
}

impl Store {
    /// Loads the settings from `path` or, if there are none yet, from
    /// `legacy_path`, where the Electron version saved them.
    pub fn load(path: PathBuf, legacy_path: &Path) -> Self {
        let settings = [path.as_path(), legacy_path]
            .into_iter()
            .find_map(|path| fs::read(path).ok())
            .and_then(|json| {
                serde_json::from_slice(&json)
                    .inspect_err(|err| log::warn!("Couldn't read the settings: {err}"))
                    .ok()
            })
            .unwrap_or_default();

        Self {
            path,
            settings: Mutex::new(settings),
        }
    }

    pub fn get(&self) -> Settings {
        self.settings.lock().unwrap().clone()
    }

    /// Changes the settings without saving them.
    pub fn set(&self, change: impl FnOnce(&mut Settings)) {
        change(&mut self.settings.lock().unwrap());
    }

    pub fn save(&self) {
        let write = || {
            if let Some(dir) = self.path.parent() {
                fs::create_dir_all(dir)?;
            }
            fs::write(&self.path, serde_json::to_vec_pretty(&self.get())?)
        };
        if let Err(err) = write() {
            log::error!("Couldn't save the settings: {err}");
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn imports_electron_settings_once() {
        let dir = std::env::temp_dir().join(format!("elephicon-test-{}", std::process::id()));
        let (path, legacy) = (dir.join("new/settings.json"), dir.join("config.json"));
        fs::create_dir_all(&dir).unwrap();
        fs::write(
            &legacy,
            r#"{"ico":true,"desktop":false,"quality":1,"bmp":false,"ask":true,"language":"ja","x":10,"y":-20}"#,
        )
        .unwrap();

        let store = Store::load(path.clone(), &legacy);
        let expected = Settings {
            desktop: false,
            quality: 1,
            bmp: false,
            language: Some("ja".into()),
            position: None,
        };
        assert_eq!(store.get(), expected);

        store.set(|s| s.quality = 0);
        store.save();
        assert_eq!(Store::load(path, &legacy).get().quality, 0);

        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn missing_settings_are_defaults() {
        let store = Store::load("/nonexistent/a".into(), Path::new("/nonexistent/b"));
        assert_eq!(store.get(), Settings::default());
    }
}
