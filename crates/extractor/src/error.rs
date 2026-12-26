#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error("settings response: {0}")]
    Settings(String),
    #[error("{0} not found")]
    NotFound(&'static str),
    #[error(transparent)]
    Decompiler(#[from] decompiler::Error),
}

pub type Result<T> = std::result::Result<T, Error>;
