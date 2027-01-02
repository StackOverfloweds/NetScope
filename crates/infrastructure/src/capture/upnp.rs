//! Asks a home router how much went through its Internet connection. Only reads, needs no password,
//! and never talks to anything but that router.

use std::{
    net::{IpAddr, Ipv4Addr, SocketAddr},
    time::Duration,
};

use futures_util::StreamExt;
use reqwest::Url;
use socket2::{Domain, Protocol, Socket, Type};
use tokio::{
    net::UdpSocket,
    sync::mpsc,
    time::{Instant, sleep, timeout_at},
};

use crate::http;

const SERVICE: &str = "WANCommonInterfaceConfig";
const SEARCH: Duration = Duration::from_secs(3);
const SEARCH_AGAIN: Duration = Duration::from_secs(30);
const POLL_EVERY: Duration = Duration::from_secs(2);
const MOST_BYTES: usize = 512 * 1024;
const MOST_ERRORS: u32 = 3;
const READINGS_TO_PROVE: u32 = 10;
/// Above that, the router has started again and counts from zero.
const MOST_PER_SECOND: u64 = 10_000_000_000 / 8;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Total {
    /// Received and sent since the last time.
    Amount { received: u64, sent: u64, duration: Duration },
    /// The router does not tell, or not any more.
    Missing,
    /// It answers, but what it counts is not the traffic.
    Wrong,
}

/// Runs until nobody listens any more.
pub async fn watch(source: Ipv4Addr, router: Ipv4Addr, sender: mpsc::Sender<(Ipv4Addr, Total)>) {
    let work = async {
        loop {
            if let Some(counters) = Counters::find(source, router).await {
                follow(&counters, router, &sender).await;
            }
            if sender.send((router, Total::Missing)).await.is_err() {
                return;
            }
            sleep(SEARCH_AGAIN).await;
        }
    };
    tokio::select! {
        () = sender.closed() => {}
        () = work => {}
    }
}

async fn follow(counters: &Counters, router: Ipv4Addr, sender: &mpsc::Sender<(Ipv4Addr, Total)>) {
    let mut meter = Meter::default();
    let mut errors = 0;
    while errors < MOST_ERRORS {
        let now = Instant::now();
        match tokio::join!(counters.read("Received"), counters.read("Sent")) {
            (Some(received), Some(sent)) => {
                errors = 0;
                if let Some(total) = meter.read(now, received, sent)
                    && sender.send((router, total)).await.is_err()
                {
                    return;
                }
            }
            _ => errors += 1,
        }
        sleep(POLL_EVERY).await;
    }
}

/// Some home routers answer with numbers that have nothing to do with the traffic. No connection
/// receives without sending, so nothing counts before something was sent.
#[derive(Default)]
struct Meter {
    last: Option<(Instant, u64, u64)>,
    is_proven: bool,
    /// Since the first reading, as long as it is not proven.
    waiting: (u64, Duration, u32),
}

impl Meter {
    fn read(&mut self, now: Instant, received: u64, sent: u64) -> Option<Total> {
        let (at, before_received, before_sent) = self.last.replace((now, received, sent))?;
        let duration = now - at;
        let (received, sent) =
            (grown(before_received, received, duration), grown(before_sent, sent, duration));
        if self.is_proven {
            return Some(Total::Amount { received, sent, duration });
        }
        self.waiting.0 += received;
        self.waiting.1 += duration;
        self.waiting.2 += 1;
        if sent == 0 {
            return (self.waiting.2 >= READINGS_TO_PROVE).then_some(Total::Wrong);
        }
        self.is_proven = true;
        Some(Total::Amount { received: self.waiting.0, sent, duration: self.waiting.1 })
    }
}

/// Many routers count with 32 bits, which start again after 4 GB.
fn grown(before: u64, now: u64, duration: Duration) -> u64 {
    const ROUND: u64 = 1 << 32;
    let grown = match now.checked_sub(before) {
        Some(grown) => grown,
        // Only from close to the end to close to the start. Everything else is a new start or a mistake.
        None if (ROUND / 2..ROUND).contains(&before) && now + ROUND - before < ROUND / 2 => {
            now + ROUND - before
        }
        None => 0,
    };
    let most = MOST_PER_SECOND.saturating_mul(duration.as_secs().max(1));
    if grown > most { 0 } else { grown }
}

struct Counters {
    client: reqwest::Client,
    url: Url,
    service: String,
}

impl Counters {
    async fn find(source: Ipv4Addr, router: Ipv4Addr) -> Option<Self> {
        let client = http::client_without_redirects(&http::tls().ok()?).ok()?;
        for place in search(source, router).await.ok()? {
            let request = client.get(place.clone()).timeout(SEARCH);
            let Some(text) = text_of(request).await else { continue };
            let Some((service, path)) = service(&text) else { continue };
            let base = tag(&text, "URLBase").and_then(|base| Url::parse(base).ok()).unwrap_or(place);
            let url = base.join(path).ok().filter(|url| is_at(url, router));
            if let Some(url) = url {
                let found = Self { client, url, service: service.to_owned() };
                // Some routers list it, but do not answer.
                return found.read("Received").await.map(|_| found);
            }
        }
        None
    }

    async fn read(&self, direction: &str) -> Option<u64> {
        let action = format!("GetTotalBytes{direction}");
        let body = format!(
            "<?xml version=\"1.0\"?><s:Envelope xmlns:s=\"http://schemas.xmlsoap.org/soap/envelope/\" s:encodingStyle=\"http://schemas.xmlsoap.org/soap/encoding/\"><s:Body><u:{action} xmlns:u=\"{}\"></u:{action}></s:Body></s:Envelope>",
            self.service
        );
        let request = self
            .client
            .post(self.url.clone())
            .timeout(SEARCH)
            .header("Content-Type", "text/xml; charset=\"utf-8\"")
            .header("SOAPAction", format!("\"{}#{action}\"", self.service))
            .body(body);
        tag(&text_of(request).await?, &format!("NewTotalBytes{direction}"))?.parse().ok()
    }
}

fn is_at(url: &Url, router: Ipv4Addr) -> bool {
    url.scheme() == "http" && url.host_str().and_then(|host| host.parse().ok()) == Some(router)
}

/// The content of an answer that is no error and not too large.
async fn text_of(request: reqwest::RequestBuilder) -> Option<String> {
    let response = request.send().await.ok()?.error_for_status().ok()?;
    let mut parts = response.bytes_stream();
    let mut whole = vec![];
    while let Some(part) = parts.next().await {
        whole.extend_from_slice(&part.ok()?);
        if whole.len() > MOST_BYTES {
            return None;
        }
    }
    Some(String::from_utf8_lossy(&whole).into_owned())
}

/// Where the router describes itself.
async fn search(source: Ipv4Addr, router: Ipv4Addr) -> std::io::Result<Vec<Url>> {
    const GROUP: Ipv4Addr = Ipv4Addr::new(239, 255, 255, 250);
    let socket = Socket::new(Domain::IPV4, Type::DGRAM, Some(Protocol::UDP))?;
    socket.set_nonblocking(true)?;
    socket.set_multicast_if_v4(&source)?;
    socket.bind(&SocketAddr::new(source.into(), 0).into())?;
    let socket = UdpSocket::from_std(socket.into())?;
    // Firewalls let in the answer to a direct question. Some routers only answer the group.
    for address in [router, GROUP] {
        for kind in ["device:InternetGatewayDevice:1", "device:InternetGatewayDevice:2"] {
            let request = format!(
                "M-SEARCH * HTTP/1.1\r\nHOST: 239.255.255.250:1900\r\nMAN: \"ssdp:discover\"\r\nMX: 1\r\nST: urn:schemas-upnp-org:{kind}\r\n\r\n"
            );
            // One of both ways is enough.
            let _ = socket.send_to(request.as_bytes(), (address, 1900)).await;
        }
    }
    let deadline = Instant::now() + SEARCH;
    let mut found: Vec<Url> = vec![];
    let mut buffer = [0_u8; 2048];
    while let Ok(received) = timeout_at(deadline, socket.recv_from(&mut buffer)).await {
        // Windows reports an earlier "port unreachable" here.
        let Ok((length, from)) = received else { continue };
        if from.ip() != IpAddr::V4(router) {
            continue;
        }
        if let Some(url) = location(&String::from_utf8_lossy(&buffer[..length]))
            && is_at(&url, router)
            && !found.contains(&url)
        {
            found.push(url);
        }
    }
    Ok(found)
}

fn location(answer: &str) -> Option<Url> {
    answer.lines().find_map(|line| {
        let (name, value) = line.split_once(':')?;
        name.trim().eq_ignore_ascii_case("location").then(|| Url::parse(value.trim()).ok())?
    })
}

fn tag<'a>(text: &'a str, name: &str) -> Option<&'a str> {
    let start = text.find(&format!("<{name}>"))? + name.len() + 2;
    let length = text[start..].find(&format!("</{name}>"))?;
    Some(text[start..start + length].trim())
}

/// The full name of the service that counts, and where to ask it.
fn service(description: &str) -> Option<(&str, &str)> {
    description.split("<service>").skip(1).find_map(|part| {
        let kind = tag(part, "serviceType").filter(|kind| kind.contains(SERVICE))?;
        // It becomes part of a request.
        let is_plain = kind.chars().all(|letter| letter.is_ascii_alphanumeric() || ":-_.".contains(letter));
        is_plain.then_some((kind, tag(part, "controlURL")?))
    })
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    const DESCRIPTION: &str = "<root><device><serviceList><service><serviceType>urn:schemas-upnp-org:service:Layer3Forwarding:1</serviceType><controlURL>/ctl/L3F</controlURL></service></serviceList><deviceList><device><serviceList><service>
        <serviceType>urn:schemas-upnp-org:service:WANCommonInterfaceConfig:1</serviceType><controlURL>/ctl/CmnIfCfg</controlURL></service></serviceList></device></deviceList></device></root>";

    #[test]
    fn finds_the_service_that_counts() {
        let (kind, path) = service(DESCRIPTION).unwrap();
        assert!(kind.ends_with("WANCommonInterfaceConfig:1"));
        assert_eq!(path, "/ctl/CmnIfCfg");
        assert_eq!(service("<service><serviceType>x</serviceType>"), None);
    }

    #[test]
    fn only_the_router_itself_is_asked() {
        let router = Ipv4Addr::new(192, 0, 2, 1);
        let url = |text: &str| is_at(&Url::parse(text).unwrap(), router);
        assert!(url("http://192.0.2.1:5000/root.xml"));
        assert!(
            !url("http://192.0.2.9:5000/root.xml")
                && !url("http://example.com/")
                && !url("file:///etc/passwd")
        );
        assert_eq!(
            location("HTTP/1.1 200 OK\r\nLOCATION: http://192.0.2.1:5000/a\r\n").unwrap().path(),
            "/a"
        );
    }

    #[test]
    fn counters_start_again() {
        let second = Duration::from_secs(1);
        assert_eq!(grown(100, 350, second), 250);
        assert_eq!(grown((1 << 32) - 10, 20, second), 30);
        // The router started again.
        assert_eq!(grown(3_000_000_000, 5, second), 0);
        assert_eq!(grown(1 << 40, 5, second), 0);
    }

    #[test]
    fn a_counter_that_goes_back_a_little_is_no_new_round() {
        // Seen at a real home router, where it became 4 GB.
        let long = Duration::from_secs(5);
        assert_eq!(grown(5_000_000, 4_999_448, long), 0);
        assert_eq!(grown(4_000_000_000, 3_999_999_448, long), 0);
    }

    #[test]
    fn a_counter_without_anything_sent_is_not_believed() {
        let (start, second) = (Instant::now(), Duration::from_secs(1));
        let mut meter = Meter::default();
        let results: Vec<_> =
            (0..=10_u32).map(|n| meter.read(start + second * n, u64::from(n) * 552, 7)).collect();
        assert!(results[..10].iter().all(Option::is_none));
        assert_eq!(results[10], Some(Total::Wrong));
        // Once it is proven, nothing from before is lost.
        let amount =
            |received, sent, seconds| Some(Total::Amount { received, sent, duration: second * seconds });
        assert_eq!(meter.read(start + second * 11, 11 * 552, 107), amount(11 * 552, 100, 11));
        assert_eq!(meter.read(start + second * 12, 12 * 552, 107), amount(552, 0, 1));
    }
}
