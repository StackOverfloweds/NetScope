use std::{net::Ipv4Addr, time::Duration};

use netscope_domain::device::{OpenPort, PortServiceSource};
use tokio::{io::AsyncReadExt, net::TcpSocket, time::timeout};

use super::clean;

const BANNER_WITHIN: Duration = Duration::from_millis(800);
/// Services that speak first. Nothing is ever sent to them.
const TALKATIVE: [u16; 5] = [21, 22, 25, 110, 143];

pub async fn check(source: Ipv4Addr, ip: Ipv4Addr, port: u16, wait: Duration) -> Option<OpenPort> {
    let socket = TcpSocket::new_v4().ok()?;
    socket.bind((source, 0).into()).ok()?;
    let mut stream = timeout(wait, socket.connect((ip, port).into())).await.ok()?.ok()?;

    if TALKATIVE.contains(&port) {
        let mut buffer = [0_u8; 256];
        if let Ok(Ok(length)) = timeout(BANNER_WITHIN, stream.read(&mut buffer)).await {
            let text = String::from_utf8_lossy(&buffer[..length]);
            if let Some(banner) = text.lines().next().and_then(clean) {
                let service_source = Some(PortServiceSource::Banner);
                return Some(OpenPort { port, service: Some(banner), service_source });
            }
        }
    }
    let service = usual_service(port).map(str::to_owned);
    let service_source = service.is_some().then_some(PortServiceSource::PortNumber);
    Some(OpenPort { port, service, service_source })
}

fn usual_service(port: u16) -> Option<&'static str> {
    Some(match port {
        21 => "FTP",
        22 => "SSH",
        23 => "Telnet",
        25 => "SMTP",
        53 => "DNS",
        80 | 8000 | 8080 => "HTTP",
        110 => "POP3",
        139 => "NetBIOS",
        143 => "IMAP",
        443 | 8443 => "HTTPS",
        445 => "SMB",
        515 => "LPD printing",
        548 => "AFP",
        554 => "RTSP",
        631 => "IPP printing",
        1883 => "MQTT",
        3306 => "MySQL",
        3389 => "Remote Desktop",
        5432 => "PostgreSQL",
        5900 => "VNC",
        6379 => "Redis",
        9100 => "Raw printing",
        32400 => "Plex",
        62078 => "iOS sync",
        _ => return None,
    })
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use tokio::{io::AsyncWriteExt, net::TcpListener};

    use super::*;

    const HOME: Ipv4Addr = Ipv4Addr::LOCALHOST;

    #[tokio::test]
    async fn tells_open_ports_from_closed_ones() {
        let listener = TcpListener::bind((HOME, 0)).await.unwrap();
        let port = listener.local_addr().unwrap().port();
        let wait = Duration::from_secs(1);
        assert_eq!(check(HOME, HOME, port, wait).await.map(|open| open.port), Some(port));
        drop(listener);
        assert_eq!(check(HOME, HOME, port, wait).await, None);
    }

    #[tokio::test]
    async fn a_service_that_closes_early_is_still_open() {
        let listener = TcpListener::bind((HOME, 0)).await.unwrap();
        let port = listener.local_addr().unwrap().port();
        tokio::spawn(async move {
            let (mut stream, _) = listener.accept().await.unwrap();
            stream.write_all(b"bye").await.unwrap();
        });
        assert!(check(HOME, HOME, port, Duration::from_secs(1)).await.is_some());
    }
}
