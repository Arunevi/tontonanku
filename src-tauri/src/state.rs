use std::sync::Mutex;

use crate::db::{Db, Settings};
use crate::downloader::DownloadManager;

pub struct AppState {
    pub db: Db,
    pub downloads: DownloadManager,
    settings: Mutex<Settings>,
}

impl AppState {
    pub fn new(db: Db, settings: Settings) -> Self {
        AppState { db, downloads: DownloadManager::default(), settings: Mutex::new(settings) }
    }

    pub fn settings(&self) -> Settings {
        self.settings.lock().unwrap_or_else(|p| p.into_inner()).clone()
    }

    pub fn set_settings(&self, s: Settings) {
        *self.settings.lock().unwrap_or_else(|p| p.into_inner()) = s;
    }
}
