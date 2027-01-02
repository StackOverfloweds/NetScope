//! Reads copies of the traffic and turns them into services per device. Nothing but sizes and names
//! leaves this module.

mod hello;
mod packet;
mod traffic;
mod tzsp;

use std::{
    net::{IpAddr, Ipv4Addr},
    time::{Duration, Instant},
};

use ipnet::IpNet;
use netscope_application::{
    AppError, AppResult, ErrorCode,
    ports::{FrameReader, Observed},
};
use tokio::sync::mpsc;

use crate::activity::{Observations, now_ms};
use traffic::Analyzer;

const REPORT_EVERY: Duration = Duration::from_secs(1);
/// Enough for all headers and the start of a connection, also when the network card joins packets.
const CAPTURED: usize = 4096;
/// The time is read again after this many frames, because asking for it costs more than a frame.
const FRAMES_PER_TIME: u32 = 64;

/// Listens for the copies that a MikroTik router sends.
pub fn start_mikrotik(
    address: Ipv4Addr,
    router: IpAddr,
    networks: Vec<IpNet>,
    sender: Observations,
) -> AppResult<()> {
    let reader = tzsp::Receiver::open(address, tzsp::PORT, router).map_err(|error| {
        AppError::new(
            ErrorCode::ActivityFailed,
            format!("UDP port {} could not be opened: {error}", tzsp::PORT),
        )
        .with_remediation("Another program may use it. Close it, and try again.")
    })?;
    start(reader, networks, sender);
    Ok(())
}

/// Runs on its own thread, which ends when nobody listens any more.
pub fn start(mut reader: impl FrameReader, networks: Vec<IpNet>, sender: Observations) {
    std::thread::spawn(move || {
        let mut analyzer = Analyzer::new(networks);
        let mut buffer = vec![0; CAPTURED];
        let mut reported = Instant::now();
        let mut at = now_ms();
        let mut frames = 0_u32;
        while !sender.is_closed() {
            match reader.read(&mut buffer) {
                Ok(Some(frame)) => {
                    frames += 1;
                    if frames.is_multiple_of(FRAMES_PER_TIME) {
                        at = now_ms();
                    }
                    analyzer.frame(&buffer[..frame.captured], frame.length, at);
                    if !frames.is_multiple_of(FRAMES_PER_TIME) {
                        continue;
                    }
                }
                Ok(None) => at = now_ms(),
                Err(error) => {
                    let error = AppError::new(
                        ErrorCode::ActivityFailed,
                        format!("Reading the traffic failed: {error}"),
                    )
                    .with_remediation("Check the cable and the network card. It continues on its own.");
                    if sender.blocking_send(Err(error)).is_err() {
                        break;
                    }
                    std::thread::sleep(REPORT_EVERY);
                    continue;
                }
            }
            if reported.elapsed() >= REPORT_EVERY {
                reported = Instant::now();
                at = now_ms();
                let observed = Observed::Traffic { uses: analyzer.take(at), missed: reader.missed() };
                if let Err(mpsc::error::SendError(_)) = sender.blocking_send(Ok(observed)) {
                    break;
                }
            }
        }
    });
}
