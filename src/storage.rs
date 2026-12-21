use std::fs;
use std::path::PathBuf;

use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};

use crate::util::data_dir;

#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq, Eq)]
pub enum SearchEngine {
    Yandex,
    Google,
    Bing,
    DuckDuckGo,
}

impl SearchEngine {
    pub const ALL: [SearchEngine; 4] = [
        SearchEngine::Yandex,
        SearchEngine::Google,
        SearchEngine::Bing,
        SearchEngine::DuckDuckGo,
    ];

    pub fn label(self) -> &'static str {
        match self {
            SearchEngine::Yandex => "Яндекс",
            SearchEngine::Google => "Google",
            SearchEngine::Bing => "Bing",
            SearchEngine::DuckDuckGo => "DuckDuckGo",
        }
    }

    pub fn query_url(self, query: &str) -> String {
        let q: String = url::form_urlencoded::byte_serialize(query.as_bytes()).collect();
        match self {
            SearchEngine::Yandex => format!("https://yandex.ru/search/?text={q}"),
            SearchEngine::Google => format!("https://www.google.com/search?q={q}"),
            SearchEngine::Bing => format!("https://www.bing.com/search?q={q}"),
            SearchEngine::DuckDuckGo => format!("https://duckduckgo.com/?q={q}"),
        }
    }
}

#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq, Eq)]
pub enum ThemeMode {
    System,
    Light,
    Dark,
}

impl ThemeMode {
    pub const ALL: [ThemeMode; 3] = [ThemeMode::System, ThemeMode::Light, ThemeMode::Dark];

    pub fn label(self) -> &'static str {
        match self {
            ThemeMode::System => "Как в системе",
            ThemeMode::Light => "Светлая",
            ThemeMode::Dark => "Тёмная",
        }
    }
}

#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct Settings {
    pub search_engine: SearchEngine,
    pub homepage: String,
    pub restore_session: bool,
    pub save_history: bool,
    pub theme: ThemeMode,
    pub downloads_dir: Option<String>,
    pub default_zoom: f64,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            search_engine: SearchEngine::Yandex,
            homepage: "cbrowser://newtab".to_string(),
            restore_session: true,
            save_history: true,
            theme: ThemeMode::System,
            downloads_dir: None,
            default_zoom: 1.0,
        }
    }
}

impl Settings {
    pub fn clean(mut self) -> Self {
        if self.homepage.trim().is_empty() {
            self.homepage = "cbrowser://newtab".to_string();
        }
        if !(0.25..=5.0).contains(&self.default_zoom) {
            self.default_zoom = 1.0;
        }
        self
    }
}

#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct HistoryEntry {
    pub url: String,
    pub title: String,
    pub time: i64,
}

#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct Bookmark {
    pub url: String,
    pub title: String,
    pub added: i64,
}

#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct DownloadRecord {
    pub url: String,
    pub path: String,
    pub done: bool,
    pub ok: bool,
    pub time: i64,
}

impl DownloadRecord {
    pub fn file_name(&self) -> String {
        std::path::Path::new(&self.path)
            .file_name()
            .and_then(|n| n.to_str())
            .map(|s| s.to_string())
            .unwrap_or_else(|| self.path.clone())
    }
}

#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct TabSession {
    pub url: String,
}

#[derive(Serialize, Deserialize, Clone, Debug, Default)]
pub struct Session {
    pub tabs: Vec<TabSession>,
    pub active: usize,
}

pub struct Store {
    pub dir: PathBuf,
}

impl Store {
    pub fn new() -> Self {
        let dir = data_dir();
        let _ = fs::create_dir_all(&dir);
        Self { dir }
    }

    pub fn load<T: DeserializeOwned>(&self, file: &str) -> Option<T> {
        let path = self.dir.join(file);
        let bytes = fs::read(path).ok()?;
        serde_json::from_slice(&bytes).ok()
    }

    pub fn save<T: Serialize>(&self, file: &str, value: &T) {
        let path = self.dir.join(file);
        let _ = fs::create_dir_all(&self.dir);
        match serde_json::to_vec_pretty(value) {
            Ok(bytes) => {
                if fs::write(&path, bytes).is_err() {
                    eprintln!("cbrowser: не удалось записать {}", path.display());
                }
            }
            Err(err) => eprintln!("cbrowser: не удалось сериализовать {file}: {err}"),
        }
    }

    pub fn load_settings(&self) -> Settings {
        self.load::<Settings>("settings.json")
            .map(Settings::clean)
            .unwrap_or_default()
    }

    pub fn load_history(&self) -> Vec<HistoryEntry> {
        self.load::<Vec<HistoryEntry>>("history.json").unwrap_or_default()
    }

    pub fn load_bookmarks(&self) -> Vec<Bookmark> {
        self.load::<Vec<Bookmark>>("bookmarks.json").unwrap_or_default()
    }

    pub fn load_downloads(&self) -> Vec<DownloadRecord> {
        self.load::<Vec<DownloadRecord>>("downloads.json").unwrap_or_default()
    }

    pub fn load_session(&self) -> Option<Session> {
        self.load::<Session>("session.json")
    }

    pub fn save_settings(&self, settings: &Settings) {
        self.save("settings.json", settings);
    }

    pub fn save_history(&self, history: &[HistoryEntry]) {
        self.save("history.json", &history);
    }

    pub fn save_bookmarks(&self, bookmarks: &[Bookmark]) {
        self.save("bookmarks.json", &bookmarks);
    }

    pub fn save_downloads(&self, downloads: &[DownloadRecord]) {
        self.save("downloads.json", &downloads);
    }

    pub fn save_session(&self, session: &Session) {
        self.save("session.json", session);
    }
}
