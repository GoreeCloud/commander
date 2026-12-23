//! One error type for everything a client may be told.

use rustix::io::Errno;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Fault {
    pub code: &'static str,
    pub message: String,
}

pub type Outcome<T> = Result<T, Fault>;

impl Fault {
    pub fn new(code: &'static str, message: impl Into<String>) -> Self {
        Self {
            code,
            message: message.into(),
        }
    }
    pub fn denied(message: impl Into<String>) -> Self {
        Self::new("denied", message)
    }
    pub fn invalid(message: impl Into<String>) -> Self {
        Self::new("invalid_request", message)
    }
    pub fn unavailable(message: impl Into<String>) -> Self {
        Self::new("unavailable", message)
    }

    /// Translate a kernel error without echoing any absolute path.
    pub fn from_errno(error: Errno) -> Self {
        match error {
            Errno::NOENT | Errno::NOTDIR => Self::new("not_found", "Nothing exists at that path."),
            Errno::LOOP => Self::denied("Symbolic links are not followed."),
            Errno::XDEV => Self::denied("That path leaves the granted folder."),
            Errno::ACCESS | Errno::PERM => {
                Self::denied("The account running Commander cannot read that path.")
            }
            Errno::NOSYS => Self::unavailable(
                "This kernel lacks openat2, which contained file access requires.",
            ),
            other => Self::new(
                "io_error",
                format!("The device reported error {}.", other.raw_os_error()),
            ),
        }
    }
}

impl std::fmt::Display for Fault {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}: {}", self.code, self.message)
    }
}

impl std::error::Error for Fault {}
