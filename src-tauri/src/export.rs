use std::{fs::File, io::Write, path::Path};

use base64::{Engine, prelude::BASE64_STANDARD};
use netscope_application::{AppError, AppResult, ErrorCode};
use serde::{Deserialize, Serialize};
use specta::Type;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Type)]
#[serde(rename_all = "snake_case")]
pub enum ExportFormat {
    Json,
    Svg,
    /// The content is Base64.
    Png,
}

const MOST_COPIES: u32 = 1000;

fn failed(reason: impl std::fmt::Display) -> AppError {
    AppError::new(ErrorCode::ExportFailed, format!("The file could not be saved: {reason}"))
}

/// Never overwrites an earlier export.
pub fn save(folder: &Path, format: ExportFormat, content: &str) -> AppResult<String> {
    let (extension, bytes) = match format {
        ExportFormat::Json => ("json", content.as_bytes().to_vec()),
        ExportFormat::Svg => ("svg", content.as_bytes().to_vec()),
        ExportFormat::Png => ("png", BASE64_STANDARD.decode(content).map_err(failed)?),
    };
    std::fs::create_dir_all(folder).map_err(failed)?;
    for copy in 1..=MOST_COPIES {
        let path = folder.join(format!("netscope-map-{copy}.{extension}"));
        match File::create_new(&path) {
            Ok(mut file) => {
                file.write_all(&bytes).map_err(failed)?;
                return Ok(path.display().to_string());
            }
            Err(error) if error.kind() == std::io::ErrorKind::AlreadyExists => {}
            Err(error) => return Err(failed(error)),
        }
    }
    Err(failed("there are too many earlier exports"))
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    #[test]
    fn keeps_earlier_exports() {
        let folder = tempfile::tempdir().unwrap();
        let first = save(folder.path(), ExportFormat::Png, "aGk=").unwrap();
        let second = save(folder.path(), ExportFormat::Png, "aGkh").unwrap();
        assert_ne!(first, second);
        assert_eq!(std::fs::read(first).unwrap(), b"hi");
        assert_eq!(std::fs::read(second).unwrap(), b"hi!");
        assert!(save(folder.path(), ExportFormat::Png, "not base64").is_err());
    }
}
