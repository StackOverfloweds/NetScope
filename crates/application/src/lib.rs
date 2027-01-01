//! Use cases, and the ports the outer layers implement.

pub mod activity;
pub mod diagnostics;
pub mod discovery;
pub mod error;
pub mod monitoring;
pub mod network;
pub mod ports;
pub mod scanning;
pub mod settings;
pub mod topology;

pub use error::{AppError, AppResult, ErrorCode};
