//! Preferences kept between launches: theme, zoom, window size and the list of
//! recently opened files. Stored as `settings.json` in [`files::config_dir`].

use crate::files;
use serde_json::{Value, json};
use std::path::{Path, PathBuf};

/// Entries kept in the recent-files list.
const MAX_RECENT: usize = 10;

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Settings {
    /// `true` for the Paper theme, `false` for dark.
    pub paper: bool,
    pub font_size: Option<f32>,
    /// Inner window size in points (not updated while maximized).
    pub window: Option<[f32; 2]>,
    pub maximized: bool,
    /// Most recent first.
    pub recent: Vec<PathBuf>,
}

/// The settings together with the file they are stored in.
pub struct SettingsStore {
    /// `None` when no per-user folder exists; nothing is saved then.
    file: Option<PathBuf>,
    pub current: Settings,
}

impl SettingsStore {
    /// Loads the user's settings. A missing or damaged file gives the defaults.
    pub fn load() -> Self {
        Self::load_from(files::config_dir().map(|dir| dir.join("settings.json")))
    }

    pub fn load_from(file: Option<PathBuf>) -> Self {
        let current = file.as_deref().and_then(read).unwrap_or_default();
        Self { file, current }
    }

    /// Saves everything except the recent files, which another window may
    /// have changed in the meantime.
    pub fn save_preferences(&mut self) {
        self.refresh_recent();
        self.write();
    }

    /// Moves `path` to the top of the recent files.
    pub fn add_recent(&mut self, path: &Path) {
        let Ok(path) = std::path::absolute(path) else {
            return;
        };
        self.refresh_recent();
        self.current.recent.retain(|known| *known != path);
        self.current.recent.insert(0, path);
        self.current.recent.truncate(MAX_RECENT);
        self.write();
    }

    pub fn remove_recent(&mut self, path: &Path) {
        self.refresh_recent();
        self.current.recent.retain(|known| known != path);
        self.write();
    }

    pub fn clear_recent(&mut self) {
        self.current.recent.clear();
        self.write();
    }

    fn refresh_recent(&mut self) {
        if let Some(saved) = self.file.as_deref().and_then(read) {
            self.current.recent = saved.recent;
        }
    }

    fn write(&self) {
        let Some(file) = &self.file else {
            return;
        };
        let Settings {
            paper,
            font_size,
            window,
            maximized,
            recent,
        } = &self.current;
        let recent: Vec<&str> = recent.iter().filter_map(|path| path.to_str()).collect();
        let value = json!({
            "theme": if *paper { "paper" } else { "dark" },
            "font_size": font_size,
            "window": window,
            "maximized": maximized,
            "recent": recent,
        });
        let result = file
            .parent()
            .map_or(Ok(()), files::create_private_dir)
            .and_then(|()| files::write_private(file, format!("{value:#}\n").as_bytes()));
        if let Err(error) = result {
            log::warn!("cannot save {}: {error}", file.display());
        }
    }
}

fn read(file: &Path) -> Option<Settings> {
    let value: Value = serde_json::from_slice(&std::fs::read(file).ok()?).ok()?;
    let number = |value: &Value| {
        value
            .as_f64()
            .map(|number| number as f32)
            .filter(|number| number.is_finite())
    };
    let window = value["window"].as_array().and_then(|size| {
        let [width, height] = size.as_slice() else {
            return None;
        };
        Some([number(width)?, number(height)?])
    });
    Some(Settings {
        paper: value["theme"] == "paper",
        font_size: number(&value["font_size"]),
        window,
        maximized: value["maximized"] == true,
        recent: value["recent"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(|path| path.as_str().map(PathBuf::from))
            .take(MAX_RECENT)
            .collect(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn settings_survive_a_restart() {
        let dir = files::test_dir("settings");
        let file = dir.join("new-folder").join("settings.json");
        let mut store = SettingsStore::load_from(Some(file.clone()));
        assert_eq!(store.current, Settings::default());
        store.current.paper = true;
        store.current.font_size = Some(19.0);
        store.current.window = Some([900.0, 700.0]);
        store.save_preferences();
        store.add_recent(&dir.join("a.md"));
        assert_eq!(SettingsStore::load_from(Some(file)).current, store.current);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn recent_files_are_unique_newest_first_and_limited() {
        let mut store = SettingsStore::load_from(None);
        let dir = std::env::temp_dir();
        for i in 0..15 {
            store.add_recent(&dir.join(format!("{i}.md")));
        }
        store.add_recent(&dir.join("10.md"));
        assert_eq!(store.current.recent.len(), MAX_RECENT);
        assert_eq!(store.current.recent[0], dir.join("10.md"));
        assert_eq!(store.current.recent[1], dir.join("14.md"));
    }

    /// Two windows share the file; saving the zoom in one must not drop a file
    /// opened in the other.
    #[test]
    fn saving_preferences_keeps_files_opened_in_another_window() {
        let dir = files::test_dir("settings-shared");
        let file = Some(dir.join("settings.json"));
        let mut first = SettingsStore::load_from(file.clone());
        let mut second = SettingsStore::load_from(file.clone());
        second.add_recent(&dir.join("b.md"));
        first.current.font_size = Some(20.0);
        first.save_preferences();
        let saved = SettingsStore::load_from(file).current;
        assert_eq!(saved.recent, vec![dir.join("b.md")]);
        assert_eq!(saved.font_size, Some(20.0));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_damaged_file_gives_the_defaults() {
        let dir = files::test_dir("settings-damaged");
        let file = dir.join("settings.json");
        std::fs::write(&file, "{ nope").unwrap();
        assert_eq!(
            SettingsStore::load_from(Some(file)).current,
            Settings::default()
        );
        let _ = std::fs::remove_dir_all(&dir);
    }
}
