// error.rs
use thiserror::Error;
use windows::core::Error as WinError;

#[derive(Error, Debug)]
pub enum DriverError {
    #[error("Windows API error: {0}")]
    Windows(#[from] WinError),

    #[error("IO error: {0}")]
    Io(#[from] std::io::Error),

    #[error("Driver file not found: {0}")]
    DriverNotFound(String),

    #[error("Service marked for deletion (reboot required)")]
    MarkedForDeletion,

    #[error("Failed to connect to filter port")]
    PortConnectFailed,

    #[error("Port not connected")]
    PortNotConnected,

    #[error("Unsupported driver: {0}")]
    UnsupportedDriver(String),

    #[error("Driver operation failed: {0}")]
    Other(String),
}

pub type Result<T> = std::result::Result<T, DriverError>;

impl From<String> for DriverError {
    fn from(err: String) -> Self {
        DriverError::Other(err)
    }
}

impl From<&str> for DriverError {
    fn from(err: &str) -> Self {
        DriverError::Other(err.to_string())
    }
}

impl From<DriverError> for std::io::Error {
    fn from(error: DriverError) -> Self {
        match error {
            DriverError::Io(error) => error,
            DriverError::Windows(error) => {
                std::io::Error::from_raw_os_error(error.code().0)
            }
            DriverError::MarkedForDeletion => std::io::Error::new(
                std::io::ErrorKind::Other,
                "Service marked for deletion",
            ),
            other => std::io::Error::new(std::io::ErrorKind::Other, other.to_string()),
        }
    }
}

impl DriverError {
    pub fn from_io(err: std::io::Error) -> Self {
        if err.raw_os_error() == Some(1072) {
            DriverError::MarkedForDeletion
        } else {
            DriverError::Io(err)
        }
    }

    pub fn from_win(err: WinError) -> Self {
        if err.code().0 as u32 == 1072 {
            DriverError::MarkedForDeletion
        } else {
            DriverError::Windows(err)
        }
    }
}