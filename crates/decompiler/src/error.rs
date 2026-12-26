#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error("script does not parse: {0}")]
    Parse(String),
    #[error("rewrites overlap")]
    OverlappingEdits,
    #[error("{0} not found")]
    NotFound(&'static str),
    #[error("unsupported shape: {0}")]
    Shape(String),
    #[error("bytecode envelope: {0}")]
    Envelope(String),
    #[error("function {0:06x} is created by more than one function")]
    SharedFunction(u32),
    #[error("instruction {0:06x} belongs to more than one function")]
    SharedInstruction(u32),
    #[error("function {0:06x} is never created")]
    OrphanFunction(u32),
    #[error("at {address:06x}: {reason}")]
    Code { address: u32, reason: String },
}

pub type Result<T> = std::result::Result<T, Error>;
