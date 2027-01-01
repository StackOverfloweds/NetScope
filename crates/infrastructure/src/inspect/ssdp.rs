use std::{
    net::{Ipv4Addr, SocketAddr},
    time::Duration,
};

use netscope_application::ports::Announcement;
use netscope_domain::device::{DeviceService, ServiceSource};
use socket2::{Domain, Protocol, Socket, Type};
use tokio::{
    net::UdpSocket,
    time::{Instant, sleep, timeout_at},
};

use super::clean;

const GROUP: (Ipv4Addr, u16) = (Ipv4Addr::new(239, 255, 255, 250), 1900);
const SEARCHES: [&str; 2] = ["ssdp:all", "urn:schemas-upnp-org:device:InternetGatewayDevice:1"];

pub async fn search(source: Ipv4Addr, duration: Duration) -> std::io::Result<Vec<Announcement>> {
    let deadline = Instant::now() + duration;
    let socket = Socket::new(Domain::IPV4, Type::DGRAM, Some(Protocol::UDP))?;
    socket.set_nonblocking(true)?;
    socket.set_multicast_if_v4(&source)?;
    socket.set_multicast_ttl_v4(2)?;
    socket.bind(&SocketAddr::new(source.into(), 0).into())?;
    let socket = UdpSocket::from_std(socket.into())?;

    let ask = async {
        // Datagrams get lost, so everything is asked twice.
        for _ in 0..2 {
            for target in SEARCHES {
                let request = format!(
                    "M-SEARCH * HTTP/1.1\r\nHOST: 239.255.255.250:1900\r\nMAN: \"ssdp:discover\"\r\nMX: 2\r\nST: {target}\r\n\r\n"
                );
                socket.send_to(request.as_bytes(), GROUP).await?;
            }
            sleep(Duration::from_millis(300)).await;
        }
        std::io::Result::Ok(())
    };
    let listen = async {
        let mut found = vec![];
        let mut buffer = [0_u8; 2048];
        loop {
            match timeout_at(deadline, socket.recv_from(&mut buffer)).await {
                Ok(Ok((length, SocketAddr::V4(from)))) => {
                    let service = parse(&String::from_utf8_lossy(&buffer[..length]));
                    found.extend(service.map(|service| Announcement {
                        ip: *from.ip(),
                        hostname: None,
                        service,
                    }));
                }
                // Windows reports an earlier "port unreachable" here; later answers still arrive.
                Ok(_) => {}
                Err(_) => break found,
            }
        }
    };
    let (asked, found) = tokio::join!(ask, listen);
    asked.map(|()| found)
}

/// Keeps answers that name a device type; the rest only repeats identifiers.
fn parse(response: &str) -> Option<DeviceService> {
    let mut lines = response.lines();
    if !lines.next()?.starts_with("HTTP/1.1 200") {
        return None;
    }
    let header = |name: &str| {
        response.lines().find_map(|line| {
            let (key, value) = line.split_once(':')?;
            key.trim().eq_ignore_ascii_case(name).then(|| value.trim())
        })
    };
    let kind = header("ST").filter(|kind| kind.starts_with("urn:") && !kind.contains(":service:"))?;
    Some(DeviceService {
        source: ServiceSource::Ssdp,
        kind: clean(kind)?,
        name: header("SERVER").and_then(clean),
    })
}

#[cfg(test)]
mod tests {
    use super::parse;

    #[test]
    fn reads_the_device_type_and_server() {
        let response = "HTTP/1.1 200 OK\r\nCACHE-CONTROL: max-age=120\r\nst: urn:schemas-upnp-org:device:InternetGatewayDevice:1\r\nServer: Linux/3.14 UPnP/1.0 MiniUPnPd/2.1\r\n\r\n";
        let service = parse(response).expect("a device");
        assert!(service.kind.contains("InternetGatewayDevice"));
        assert_eq!(service.name.as_deref(), Some("Linux/3.14 UPnP/1.0 MiniUPnPd/2.1"));
    }

    #[test]
    fn ignores_everything_else() {
        for response in [
            "",
            "NOTIFY * HTTP/1.1\r\nST: urn:x:device:Y:1\r\n",
            "HTTP/1.1 200 OK\r\nST: uuid:123\r\n",
            "HTTP/1.1 200 OK\r\nST: urn:x:service:Layer3:1\r\n",
            "HTTP/1.1 200 OK\r\n",
        ] {
            assert_eq!(parse(response), None, "{response:?}");
        }
    }
}
