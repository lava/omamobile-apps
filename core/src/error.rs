//! The one error type: a code from the contract and a sentence for the user.

use serde_json::{json, Value};
use std::io;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Code {
    NotFound,
    Permission,
    Exists,
    NotEmpty,
    NoSpace,
    InvalidName,
    ReadOnly,
    Cancelled,
    Unsupported,
    Io,
}

impl Code {
    pub fn as_str(self) -> &'static str {
        match self {
            Code::NotFound => "not_found",
            Code::Permission => "permission",
            Code::Exists => "exists",
            Code::NotEmpty => "not_empty",
            Code::NoSpace => "no_space",
            Code::InvalidName => "invalid_name",
            Code::ReadOnly => "read_only",
            Code::Cancelled => "cancelled",
            Code::Unsupported => "unsupported",
            Code::Io => "io",
        }
    }
}

#[derive(Clone, Debug)]
pub struct Error {
    pub code: Code,
    pub message: String,
}

pub type Res<T> = Result<T, Error>;

impl Error {
    pub fn new(code: Code, message: impl Into<String>) -> Self {
        Error {
            code,
            message: message.into(),
        }
    }

    pub fn unsupported(message: impl Into<String>) -> Self {
        Self::new(Code::Unsupported, message)
    }

    pub fn cancelled() -> Self {
        Self::new(Code::Cancelled, "The operation was cancelled.")
    }

    /// Describes a system error that happened to the item called `name`.
    pub fn io(e: &io::Error, name: &str) -> Self {
        use Code::*;
        let (code, message) = match e.raw_os_error().unwrap_or(0) {
            libc::ENOENT => (NotFound, format!("“{name}” no longer exists.")),
            libc::EACCES | libc::EPERM => (
                Permission,
                format!("You do not have permission to do this with “{name}”."),
            ),
            libc::EEXIST => (Exists, format!("“{name}” already exists.")),
            libc::ENOTEMPTY => (NotEmpty, format!("The folder “{name}” is not empty.")),
            libc::ENOSPC | libc::EDQUOT => (
                NoSpace,
                format!("There is not enough free space for “{name}”."),
            ),
            libc::ENAMETOOLONG => (InvalidName, format!("The name “{name}” is too long.")),
            libc::EROFS => (
                ReadOnly,
                format!("“{name}” is on a drive that cannot be written to."),
            ),
            libc::ENOTDIR => (Unsupported, format!("“{name}” is not a folder.")),
            libc::ELOOP => (
                Unsupported,
                format!("“{name}” is a link that leads nowhere."),
            ),
            libc::EFBIG => (
                Unsupported,
                format!("“{name}” is too large for this drive."),
            ),
            libc::EBUSY => (Unsupported, format!("“{name}” is in use by the system.")),
            _ if e.kind() == io::ErrorKind::Interrupted => {
                return Self::cancelled();
            }
            _ => (Io, format!("“{name}” could not be read or written ({e}).")),
        };
        Error { code, message }
    }

    /// Like [`Error::io`], for a call that puts `name` into a folder: there
    /// EINVAL is how FAT and friends reject a character.
    pub fn create(e: &io::Error, name: &str) -> Self {
        if e.raw_os_error() == Some(libc::EINVAL) {
            return Self::new(
                Code::InvalidName,
                format!("The name “{name}” is not allowed on this drive."),
            );
        }
        Self::io(e, name)
    }

    pub fn json(&self) -> Value {
        json!({"error": self.body()})
    }

    pub fn body(&self) -> Value {
        json!({"code": self.code.as_str(), "message": self.message})
    }
}
