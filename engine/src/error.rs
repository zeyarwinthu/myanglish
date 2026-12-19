use std::fmt;
use std::path::{Path, PathBuf};

#[derive(Debug)]
pub enum EngineError {
    Io {
        path: PathBuf,
        source: std::io::Error,
    },
    Dictionary {
        path: PathBuf,
        line: usize,
        message: String,
    },
    Spec {
        path: PathBuf,
        line: usize,
        message: String,
    },
    Rules {
        path: PathBuf,
        message: String,
    },
    DataFile {
        path: PathBuf,
        message: String,
    },
}

impl fmt::Display for EngineError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            EngineError::Io { path, source } => write!(f, "{}: {}", path.display(), source),
            EngineError::Dictionary {
                path,
                line,
                message,
            }
            | EngineError::Spec {
                path,
                line,
                message,
            } => write!(f, "{}:{}: {}", path.display(), line, message),
            EngineError::Rules { path, message } | EngineError::DataFile { path, message } => {
                write!(f, "{}: {}", path.display(), message)
            }
        }
    }
}

impl std::error::Error for EngineError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            EngineError::Io { source, .. } => Some(source),
            _ => None,
        }
    }
}

pub(crate) fn read_file(path: &Path) -> Result<String, EngineError> {
    std::fs::read_to_string(path).map_err(|source| EngineError::Io {
        path: path.to_path_buf(),
        source,
    })
}
