use serde::Serialize;

#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error("Ağ hatası: {0}")]
    Net(#[from] reqwest::Error),
    #[error("Dosya hatası: {0}")]
    Io(#[from] std::io::Error),
    #[error("Veri okunamadı: {0}")]
    Json(#[from] serde_json::Error),
    #[error("Arşiv hatası: {0}")]
    Zip(#[from] zip::result::ZipError),
    #[error("{0}")]
    Msg(String),
}

impl Serialize for Error {
    fn serialize<S: serde::Serializer>(&self, s: S) -> std::result::Result<S::Ok, S::Error> {
        s.serialize_str(&self.to_string())
    }
}

pub type Result<T> = std::result::Result<T, Error>;

pub fn msg<T>(s: impl Into<String>) -> Result<T> {
    Err(Error::Msg(s.into()))
}
