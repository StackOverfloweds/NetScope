//! A DNS server that only passes requests on, and notes which device asked for which name.

use std::{
    collections::HashMap,
    io,
    net::{IpAddr, Ipv4Addr, SocketAddr},
    sync::{Arc, Mutex, PoisonError},
    time::Duration,
};

use ipnet::IpNet;
use netscope_application::{
    AppError, AppResult, ErrorCode,
    ports::{DnsPort, Lookup, Observed},
};
use tokio::{
    io::{AsyncReadExt, AsyncWriteExt},
    net::{TcpListener, TcpStream, UdpSocket},
    time::timeout,
};

use super::{Observations, now_ms};

const ANSWER_WITHIN: Duration = Duration::from_secs(2);
const IDLE: Duration = Duration::from_secs(10);
const AT_THE_SAME_TIME: usize = 512;
/// So that one device cannot keep the others waiting.
const PER_DEVICE: usize = 64;
const CONNECTIONS: usize = 128;
const CONNECTIONS_PER_DEVICE: usize = 8;
const LONGEST_CONNECTION: Duration = Duration::from_secs(120);
const HEADER: usize = 12;

struct Server {
    networks: Vec<IpNet>,
    upstreams: Vec<IpAddr>,
    lookups: Observations,
    requests: Arc<Limit>,
    connections: Arc<Limit>,
}

/// How much is answered at the same time, in all and for each device.
struct Limit {
    most: usize,
    most_per_device: usize,
    busy: Mutex<HashMap<IpAddr, usize>>,
}

/// One place of a device. Dropping it makes room again.
struct Place {
    limit: Arc<Limit>,
    device: IpAddr,
}

impl Limit {
    fn new(most: usize, most_per_device: usize) -> Arc<Self> {
        Arc::new(Self { most, most_per_device, busy: Mutex::default() })
    }

    fn enter(self: &Arc<Self>, device: IpAddr) -> Option<Place> {
        let mut busy = self.busy.lock().unwrap_or_else(PoisonError::into_inner);
        let own = busy.get(&device).copied().unwrap_or(0);
        if own >= self.most_per_device || busy.values().sum::<usize>() >= self.most {
            return None;
        }
        busy.insert(device, own + 1);
        Some(Place { limit: Arc::clone(self), device })
    }
}

impl Drop for Place {
    fn drop(&mut self) {
        let mut busy = self.limit.busy.lock().unwrap_or_else(PoisonError::into_inner);
        if let Some(own) = busy.get_mut(&self.device) {
            *own -= 1;
            if *own == 0 {
                busy.remove(&self.device);
            }
        }
    }
}

/// Returns once both sockets are open. They close when nobody listens to the lookups any more.
pub async fn start(
    place: (Ipv4Addr, u16),
    networks: Vec<IpNet>,
    upstreams: Vec<IpAddr>,
    dns_port: &Arc<impl DnsPort>,
    lookups: Observations,
) -> AppResult<()> {
    if upstreams.is_empty() {
        return Err(AppError::new(
            ErrorCode::ActivityFailed,
            "This network has no other DNS server that could answer the requests",
        ));
    }
    let (udp, tcp) = open(place, dns_port).await?;
    let server = Arc::new(Server {
        networks,
        upstreams,
        lookups,
        requests: Limit::new(AT_THE_SAME_TIME, PER_DEVICE),
        connections: Limit::new(CONNECTIONS, CONNECTIONS_PER_DEVICE),
    });
    tokio::spawn(Arc::clone(&server).serve_udp(Arc::new(udp)));
    tokio::spawn(server.serve_tcp(tcp));
    Ok(())
}

async fn open(place: (Ipv4Addr, u16), dns_port: &Arc<impl DnsPort>) -> AppResult<(UdpSocket, TcpListener)> {
    let bound = async { io::Result::Ok((UdpSocket::bind(place).await?, TcpListener::bind(place).await?)) };
    match bound.await {
        Err(error) if error.kind() == io::ErrorKind::PermissionDenied => {
            let dns_port = Arc::clone(dns_port);
            let internal = |message: String| AppError::new(ErrorCode::Internal, message);
            let sockets = tokio::task::spawn_blocking(move || dns_port.open(place.0))
                .await
                .map_err(|error| internal(error.to_string()))??;
            let convert = || {
                sockets.udp.set_nonblocking(true)?;
                sockets.tcp.set_nonblocking(true)?;
                io::Result::Ok((UdpSocket::from_std(sockets.udp)?, TcpListener::from_std(sockets.tcp)?))
            };
            convert().map_err(|error| internal(error.to_string()))
        }
        bound => bound.map_err(|error| cannot_open(&error, place.0)),
    }
}

fn cannot_open(error: &io::Error, address: Ipv4Addr) -> AppError {
    let failed = |message: String| AppError::new(ErrorCode::ActivityFailed, message);
    match error.kind() {
        io::ErrorKind::AddrInUse => failed(format!("Another program is already a DNS server on {address}"))
            .with_remediation("Stop that program, or use it as the source if it is AdGuard Home or Pi-hole."),
        _ => failed(format!("The DNS server could not start: {error}")),
    }
}

impl Server {
    fn serves(&self, client: IpAddr) -> bool {
        self.networks.iter().any(|network| network.contains(&client))
    }

    fn note(&self, client: IpAddr, request: &[u8]) {
        if let Some(name) = name_in(request) {
            // Answering matters more than noting everything.
            let _ = self.lookups.try_send(Ok(Observed::Lookups(vec![Lookup { at: now_ms(), client, name }])));
        }
    }

    async fn serve_udp(self: Arc<Self>, socket: Arc<UdpSocket>) {
        let mut buffer = vec![0; 65_535];
        loop {
            let received = tokio::select! {
                () = self.lookups.closed() => return,
                received = socket.recv_from(&mut buffer) => received,
            };
            let (length, client) = match received {
                Ok(received) => received,
                // Windows reports here that an earlier answer did not arrive.
                Err(error) => {
                    tracing::debug!(%error, "a DNS request could not be read");
                    tokio::time::sleep(Duration::from_millis(10)).await;
                    continue;
                }
            };
            if !self.serves(client.ip()) || !is_request(&buffer[..length]) {
                continue;
            }
            let Some(place) = self.requests.enter(client.ip()) else { continue };
            let request = buffer[..length].to_vec();
            self.note(client.ip(), &request);
            let (server, socket) = (Arc::clone(&self), Arc::clone(&socket));
            tokio::spawn(async move {
                let _place = place;
                let mut answer = None;
                for upstream in &server.upstreams {
                    answer = ask_udp(*upstream, &request).await;
                    if answer.is_some() {
                        break;
                    }
                }
                let answer = answer.unwrap_or_else(|| failure_for(&request));
                let _ = socket.send_to(&answer, client).await;
            });
        }
    }

    async fn serve_tcp(self: Arc<Self>, listener: TcpListener) {
        loop {
            let accepted = tokio::select! {
                () = self.lookups.closed() => return,
                accepted = listener.accept() => accepted,
            };
            let Ok((stream, client)) = accepted else {
                tokio::time::sleep(Duration::from_millis(100)).await;
                continue;
            };
            if !self.serves(client.ip()) {
                continue;
            }
            let Some(place) = self.connections.enter(client.ip()) else { continue };
            let server = Arc::clone(&self);
            tokio::spawn(async move {
                let _place = place;
                tokio::select! {
                    () = server.lookups.closed() => {}
                    _ = timeout(LONGEST_CONNECTION, server.talk(stream, client.ip())) => {}
                }
            });
        }
    }

    async fn talk(&self, mut stream: TcpStream, client: IpAddr) -> io::Result<()> {
        loop {
            let request = timeout(IDLE, read_message(&mut stream)).await??;
            if !is_request(&request) {
                return Ok(());
            }
            self.note(client, &request);
            let mut answer = None;
            for upstream in &self.upstreams {
                if let Ok(Ok(found)) = timeout(ANSWER_WITHIN, ask_tcp(*upstream, &request)).await {
                    answer = Some(found);
                    break;
                }
            }
            let answer = answer.unwrap_or_else(|| failure_for(&request));
            timeout(ANSWER_WITHIN, write_message(&mut stream, &answer)).await??;
        }
    }
}

async fn ask_udp(upstream: IpAddr, request: &[u8]) -> Option<Vec<u8>> {
    let any: SocketAddr = match upstream {
        IpAddr::V4(_) => (Ipv4Addr::UNSPECIFIED, 0).into(),
        IpAddr::V6(_) => (std::net::Ipv6Addr::UNSPECIFIED, 0).into(),
    };
    let ask = async {
        let socket = UdpSocket::bind(any).await.ok()?;
        socket.connect((upstream, 53)).await.ok()?;
        socket.send(request).await.ok()?;
        let mut buffer = vec![0; 65_535];
        loop {
            let length = socket.recv(&mut buffer).await.ok()?;
            if length >= HEADER && buffer[..2] == request[..2] {
                buffer.truncate(length);
                return Some(buffer);
            }
        }
    };
    timeout(ANSWER_WITHIN, ask).await.ok().flatten()
}

async fn ask_tcp(upstream: IpAddr, request: &[u8]) -> io::Result<Vec<u8>> {
    let mut stream = TcpStream::connect((upstream, 53)).await?;
    write_message(&mut stream, request).await?;
    read_message(&mut stream).await
}

/// Over TCP, every message starts with its length.
async fn read_message(stream: &mut TcpStream) -> io::Result<Vec<u8>> {
    let length = stream.read_u16().await?;
    let mut message = vec![0; length.into()];
    stream.read_exact(&mut message).await?;
    Ok(message)
}

async fn write_message(stream: &mut TcpStream, message: &[u8]) -> io::Result<()> {
    let length = u16::try_from(message.len()).map_err(io::Error::other)?;
    let mut framed = length.to_be_bytes().to_vec();
    framed.extend(message);
    stream.write_all(&framed).await
}

fn is_request(message: &[u8]) -> bool {
    message.len() >= HEADER && message[2] & 0x80 == 0
}

/// "The server failed", so that the device tries its other DNS server at once.
fn failure_for(request: &[u8]) -> Vec<u8> {
    let mut answer = request[..HEADER].to_vec();
    answer[2] |= 0x80;
    answer[3] = 0x82;
    answer[4..].fill(0);
    answer
}

/// The name in the question, in lower case.
fn name_in(message: &[u8]) -> Option<String> {
    if message.len() < HEADER || message[4..6] != [0, 1] {
        return None;
    }
    let mut labels: Vec<String> = vec![];
    let mut rest = &message[HEADER..];
    loop {
        let (&length, after) = rest.split_first()?;
        if length == 0 {
            break;
        }
        // A question never points to another place, and a name has at most 255 bytes.
        if length > 63 || labels.len() > 127 {
            return None;
        }
        let (label, next) = after.split_at_checked(length.into())?;
        labels.push(std::str::from_utf8(label).ok()?.to_ascii_lowercase());
        rest = next;
    }
    (!labels.is_empty()).then(|| labels.join("."))
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    fn question(name: &str) -> Vec<u8> {
        let mut message = vec![0x12, 0x34, 1, 0, 0, 1, 0, 0, 0, 0, 0, 0];
        for label in name.split('.') {
            message.push(u8::try_from(label.len()).unwrap_or(0));
            message.extend(label.as_bytes());
        }
        message.extend([0, 0, 1, 0, 1]);
        message
    }

    #[test]
    fn one_device_cannot_take_every_place() {
        let (busy, other): (IpAddr, IpAddr) = ([192, 0, 2, 66].into(), [192, 0, 2, 20].into());
        let limit = Limit::new(5, 3);
        let mut places: Vec<_> = (0..10).filter_map(|_| limit.enter(busy)).collect();
        assert_eq!(places.len(), 3);
        assert!(limit.enter(other).is_some());
        places.pop();
        assert!(limit.enter(busy).is_some());
        places.clear();
        assert!(limit.busy.lock().is_ok_and(|busy| busy.is_empty()));
    }

    #[test]
    fn reads_the_name() {
        assert_eq!(name_in(&question("WWW.Example.com")).as_deref(), Some("www.example.com"));
    }

    #[test]
    fn damaged_requests_do_no_harm() {
        let whole = question("www.example.com");
        for length in 0..whole.len() - 4 {
            assert_eq!(name_in(&whole[..length]), None, "{length}");
        }
        let mut pointer = question("a.example");
        pointer[HEADER] = 0xC0;
        assert_eq!(name_in(&pointer), None);
        assert!(!is_request(&failure_for(&whole)));
    }

    struct Helper(std::sync::atomic::AtomicUsize);

    impl DnsPort for Helper {
        fn open(&self, address: Ipv4Addr) -> AppResult<netscope_application::ports::DnsSockets> {
            self.0.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
            Ok(netscope_application::ports::DnsSockets {
                udp: std::net::UdpSocket::bind((address, 0)).unwrap(),
                tcp: std::net::TcpListener::bind((address, 0)).unwrap(),
            })
        }
    }

    #[tokio::test]
    async fn permission_is_asked_only_when_it_is_needed() {
        let helper = Arc::new(Helper(Default::default()));
        let asked = |helper: &Helper| helper.0.load(std::sync::atomic::Ordering::Relaxed);
        open((Ipv4Addr::LOCALHOST, 0), &helper).await.unwrap();
        assert_eq!(asked(&helper), 0);
        // An administrator, and Windows, may use every port.
        let refused = std::net::UdpSocket::bind((Ipv4Addr::LOCALHOST, 1))
            .is_err_and(|error| error.kind() == io::ErrorKind::PermissionDenied);
        if refused {
            let (udp, _) = open((Ipv4Addr::LOCALHOST, 1), &helper).await.unwrap();
            assert_eq!(asked(&helper), 1);
            udp.send_to(b"1", udp.local_addr().unwrap()).await.unwrap();
            assert_eq!(udp.recv_from(&mut [0; 8]).await.unwrap().0, 1);
        }
    }
}
