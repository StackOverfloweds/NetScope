use std::io;

use netscope_application::{
    AppError, AppResult, ErrorCode,
    ports::{Frame, FrameReader},
};

/// Cannot be created yet: Windows needs an extra driver to read all frames of a network card.
pub enum Capture {}

pub fn open(_: &str) -> AppResult<Capture> {
    Err(AppError::new(
        ErrorCode::ActivityFailed,
        "Unsupported: reading a network card does not work on Windows yet",
    )
    .with_remediation("Choose MikroTik as the source, or use NetScope on Linux."))
}

impl FrameReader for Capture {
    fn read(&mut self, _: &mut [u8]) -> io::Result<Option<Frame>> {
        match *self {}
    }

    fn missed(&mut self) -> u64 {
        match *self {}
    }
}
