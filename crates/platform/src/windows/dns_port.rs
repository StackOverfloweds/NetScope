use std::net::Ipv4Addr;

use netscope_application::{AppError, AppResult, ErrorCode, ports::DnsSockets};

/// Windows lets normal programs use the port, so a refusal has another reason.
pub fn open(address: Ipv4Addr) -> AppResult<DnsSockets> {
    Err(AppError::new(ErrorCode::ActivityFailed, format!("Windows does not permit port 53 on {address}"))
        .with_remediation(
            "Another program or Internet Connection Sharing may use it. Stop it, and try again.",
        ))
}
