#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error("settings response: {0}")]
    Settings(String),
    #[error("{0} not found")]
    NotFound(&'static str),
    #[error("downloading {0}")]
    Download(Box<dyn std::error::Error + Send + Sync>),
    #[error(transparent)]
    Decompiler(#[from] decompiler::Error),
}

pub type Result<T> = std::result::Result<T, Error>;
