//! Tipe error terpadu. Setiap error dikirim ke UI sebagai `{ kind, message }`
//! sehingga frontend bisa menampilkan pesan yang jelas per jenis kesalahan.

use serde::Serialize;

#[derive(Debug, thiserror::Error)]
pub enum AppError {
    #[error("{0}")]
    InvalidUrl(String),
    #[error("{0}")]
    YtDlp(String),
    #[error("{0}")]
    DiskFull(String),
    #[error("Tidak ditemukan: {0}")]
    NotFound(String),
    #[error("Kesalahan database: {0}")]
    Db(#[from] rusqlite::Error),
    #[error("Kesalahan berkas: {0}")]
    Io(#[from] std::io::Error),
    #[error("{0}")]
    Other(String),
}

impl AppError {
    pub fn kind(&self) -> &'static str {
        match self {
            AppError::InvalidUrl(_) => "invalid_url",
            AppError::YtDlp(_) => "ytdlp",
            AppError::DiskFull(_) => "disk_full",
            AppError::NotFound(_) => "not_found",
            AppError::Db(_) => "db",
            AppError::Io(e) if is_disk_full_io(e) => "disk_full",
            AppError::Io(_) => "io",
            AppError::Other(_) => "other",
        }
    }
}

fn is_disk_full_io(e: &std::io::Error) -> bool {
    // ENOSPC (28) di Unix, ERROR_DISK_FULL (112) di Windows.
    matches!(e.raw_os_error(), Some(28) | Some(112))
}

impl Serialize for AppError {
    fn serialize<S: serde::Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        use serde::ser::SerializeStruct;
        let mut s = serializer.serialize_struct("AppError", 2)?;
        s.serialize_field("kind", self.kind())?;
        s.serialize_field("message", &self.to_string())?;
        s.end()
    }
}

impl From<tauri::Error> for AppError {
    fn from(e: tauri::Error) -> Self {
        AppError::Other(e.to_string())
    }
}

impl From<tauri_plugin_shell::Error> for AppError {
    fn from(e: tauri_plugin_shell::Error) -> Self {
        AppError::YtDlp(format!("Gagal menjalankan sidecar: {e}"))
    }
}

pub type AppResult<T> = Result<T, AppError>;
