//! Use cases, and the ports the outer layers implement.

pub mod error;
pub mod network;
pub mod ports;
pub mod settings;

pub use error::{AppError, AppResult, ErrorCode};
