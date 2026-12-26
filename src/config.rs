use std::fs;
use std::path::{Path, PathBuf};

use crate::theme::ReaderTheme;

const MAX_RECENT_FILES: usize = 5;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum SavedViewMode {
    #[default]
    Continuous,
    SinglePage,
}

impl SavedViewMode {
    pub fn as_str(self) -> &'static str {
        match self {
            SavedViewMode::Continuous => "continuous",
            SavedViewMode::SinglePage => "single",
        }
    }

    pub fn parse(raw: &str) -> Self {
        match raw.trim().to_ascii_lowercase().as_str() {
            "single" => SavedViewMode::SinglePage,
            _ => SavedViewMode::Continuous,
        }
    }
}

#[derive(Debug, Clone)]
pub struct AppConfig {
    pub theme: ReaderTheme,
    pub view_mode: SavedViewMode,
    pub sidebar_open: bool,
    pub recent_paths: Vec<PathBuf>,
}

impl Default for AppConfig {
    fn default() -> Self {
        Self {
            theme: ReaderTheme::Light,
            view_mode: SavedViewMode::Continuous,
            sidebar_open: false,
            recent_paths: Vec::new(),
        }
    }
}

impl AppConfig {
    fn config_path() -> Option<PathBuf> {
        if let Some(appdata) = std::env::var_os("APPDATA") {
            return Some(PathBuf::from(appdata).join("LumaPDF").join("settings.ini"));
        }
        std::env::current_exe()
            .ok()
            .and_then(|exe| exe.parent().map(|dir| dir.join("settings.ini")))
    }

    pub fn load() -> Self {
        let Some(path) = Self::config_path() else {
            return Self::default();
        };
        let Ok(content) = fs::read_to_string(path) else {
            return Self::default();
        };

        let mut cfg = Self::default();
        for line in content.lines() {
            let trimmed = line.trim();
            if trimmed.is_empty() || trimmed.starts_with('#') {
                continue;
            }
            let Some((key, value)) = trimmed.split_once('=') else {
                continue;
            };
            match key.trim() {
                "theme" => {
                    cfg.theme = match value.trim().to_ascii_lowercase().as_str() {
                        "sepia" => ReaderTheme::Sepia,
                        "dark" => ReaderTheme::Dark,
                        _ => ReaderTheme::Light,
                    };
                }
                "view_mode" => {
                    cfg.view_mode = SavedViewMode::parse(value);
                }
                "sidebar_open" => {
                    cfg.sidebar_open = value.trim().eq_ignore_ascii_case("true");
                }
                "recent" => {
                    let p = PathBuf::from(value.trim());
                    if !value.trim().is_empty()
                        && p.exists()
                        && !cfg.recent_paths.contains(&p)
                        && cfg.recent_paths.len() < MAX_RECENT_FILES
                    {
                        cfg.recent_paths.push(p);
                    }
                }
                _ => {}
            }
        }
        cfg
    }

    pub fn save(&self) {
        let Some(path) = Self::config_path() else {
            return;
        };
        if let Some(parent) = path.parent() {
            if fs::create_dir_all(parent).is_err() {
                return;
            }
        }

        let theme_str = match self.theme {
            ReaderTheme::Light => "light",
            ReaderTheme::Sepia => "sepia",
            ReaderTheme::Dark => "dark",
        };

        let mut out = String::new();
        out.push_str("# LumaPDF settings\n");
        out.push_str(&format!("theme={theme_str}\n"));
        out.push_str(&format!("view_mode={}\n", self.view_mode.as_str()));
        out.push_str(&format!("sidebar_open={}\n", self.sidebar_open));
        for recent in self.recent_paths.iter().take(MAX_RECENT_FILES) {
            if let Some(s) = path_to_clean_line(recent) {
                out.push_str(&format!("recent={s}\n"));
            }
        }

        let _ = fs::write(path, out);
    }

    pub fn push_recent(&mut self, path: &Path) {
        self.recent_paths.retain(|p| p != path);
        self.recent_paths.insert(0, path.to_path_buf());
        self.recent_paths.truncate(MAX_RECENT_FILES);
    }
}

fn path_to_clean_line(path: &Path) -> Option<String> {
    let text = path.to_str()?;
    if text.contains('\n') || text.contains('\r') {
        return None;
    }
    Some(text.to_owned())
}
