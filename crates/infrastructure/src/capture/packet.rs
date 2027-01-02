//! Reads the headers of a captured frame. Everything in it may be damaged or made up.

use std::{
    hash::{DefaultHasher, Hash, Hasher},
    net::{IpAddr, Ipv4Addr, Ipv6Addr},
};

pub const TCP: u8 = 6;
pub const UDP: u8 = 17;
pub const GRE: u8 = 47;
pub const ESP: u8 = 50;

const IPV4: u16 = 0x0800;
const IPV6: u16 = 0x86DD;
const VLAN: [u16; 3] = [0x8100, 0x88A8, 0x9100];
const PPPOE: u16 = 0x8864;
/// How much of the content is enough to tell two packets apart.
const COMPARED: usize = 64;

pub type Mac = [u8; 6];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct End {
    pub mac: Mac,
    pub ip: IpAddr,
    /// 0 where the protocol has none.
    pub port: u16,
}

#[derive(Debug)]
pub struct Packet<'a> {
    pub from: End,
    pub to: End,
    pub protocol: u8,
    /// Position in the stream, for TCP.
    pub sequence: u32,
    /// The first packet of a TCP connection.
    pub is_start: bool,
    /// With the IP header, but without Ethernet.
    pub length: u64,
    pub payload: &'a [u8],
    /// The same for two copies of one packet.
    pub fingerprint: u64,
}

fn u16_at(data: &[u8], at: usize) -> Option<u16> {
    Some(u16::from_be_bytes(data.get(at..at + 2)?.try_into().ok()?))
}

fn bytes<const N: usize>(data: &[u8], at: usize) -> Option<[u8; N]> {
    data.get(at..at + N)?.try_into().ok()
}

/// `length` is that of the whole frame, which may be longer than what was captured.
pub fn parse(frame: &[u8], length: usize) -> Option<Packet<'_>> {
    let (to, from): (Mac, Mac) = (bytes(frame, 0)?, bytes(frame, 6)?);
    let mut kind = u16_at(frame, 12)?;
    let mut at = 14;
    while VLAN.contains(&kind) {
        kind = u16_at(frame, at + 2)?;
        at += 4;
    }
    if kind == PPPOE {
        kind = match u16_at(frame, at + 6)? {
            0x0021 => IPV4,
            0x0057 => IPV6,
            _ => return None,
        };
        at += 8;
    }
    let ip = frame.get(at..)?;
    let length = length.saturating_sub(at);
    match kind {
        IPV4 => ipv4(ip, length, from, to),
        IPV6 => ipv6(ip, length, from, to),
        _ => None,
    }
}

fn ipv4(ip: &[u8], length: usize, from: Mac, to: Mac) -> Option<Packet<'_>> {
    let first = *ip.first()?;
    let header = usize::from(first & 0x0F) * 4;
    if first >> 4 != 4 || header < 20 {
        return None;
    }
    // 0 when the network card hands over several packets as a very large one.
    let total = match usize::from(u16_at(ip, 2)?) {
        0 => length,
        total => total,
    };
    let protocol = *ip.get(9)?;
    let (source, target) = (Ipv4Addr::from(bytes::<4>(ip, 12)?), Ipv4Addr::from(bytes::<4>(ip, 16)?));
    // Without the time to live and the checksum, which every router changes.
    let mut hasher = DefaultHasher::new();
    (ip.get(..8)?, protocol, source, target).hash(&mut hasher);
    let content = ip.get(header..ip.len().min(total))?;
    let is_later_fragment = u16_at(ip, 6)? & 0x1FFF != 0;
    let ends = (End { mac: from, ip: source.into(), port: 0 }, End { mac: to, ip: target.into(), port: 0 });
    Some(transport(content, protocol, is_later_fragment, total as u64, ends, hasher))
}

fn ipv6(ip: &[u8], length: usize, from: Mac, to: Mac) -> Option<Packet<'_>> {
    const HEADER: usize = 40;
    if *ip.first()? >> 4 != 6 {
        return None;
    }
    let total = match usize::from(u16_at(ip, 4)?) {
        0 => length,
        payload => payload + HEADER,
    };
    let (source, target) = (Ipv6Addr::from(bytes::<16>(ip, 8)?), Ipv6Addr::from(bytes::<16>(ip, 24)?));
    let mut protocol = *ip.get(6)?;
    let mut at = HEADER;
    let mut is_later_fragment = false;
    // Extra headers in front of the content.
    while matches!(protocol, 0 | 43 | 44 | 60) {
        let size = if protocol == 44 {
            is_later_fragment = u16_at(ip, at + 2)? & 0xFFF8 != 0;
            8
        } else {
            (usize::from(*ip.get(at + 1)?) + 1) * 8
        };
        protocol = *ip.get(at)?;
        at += size;
    }
    let mut hasher = DefaultHasher::new();
    (protocol, total, source, target).hash(&mut hasher);
    let content = ip.get(at..ip.len().min(total))?;
    let ends = (End { mac: from, ip: source.into(), port: 0 }, End { mac: to, ip: target.into(), port: 0 });
    Some(transport(content, protocol, is_later_fragment, total as u64, ends, hasher))
}

fn transport(
    content: &[u8],
    protocol: u8,
    is_later_fragment: bool,
    length: u64,
    (mut from, mut to): (End, End),
    mut hasher: DefaultHasher,
) -> Packet<'_> {
    const SYN: u8 = 0x02;
    const ACK: u8 = 0x10;
    content[..content.len().min(COMPARED)].hash(&mut hasher);
    let fingerprint = hasher.finish();
    let (mut sequence, mut is_start) = (0, false);
    let mut payload: &[u8] = &[];
    if !is_later_fragment
        && matches!(protocol, TCP | UDP)
        && let (Some(source), Some(target)) = (u16_at(content, 0), u16_at(content, 2))
    {
        (from.port, to.port) = (source, target);
        if protocol == UDP {
            payload = content.get(8..).unwrap_or_default();
        } else if let (Some(number), Some(&offset), Some(&flags)) =
            (bytes(content, 4), content.get(12), content.get(13))
        {
            sequence = u32::from_be_bytes(number);
            is_start = flags & (SYN | ACK) == SYN;
            payload = content.get(usize::from(offset >> 4) * 4..).unwrap_or_default();
        }
    }
    Packet { from, to, protocol, sequence, is_start, length, payload, fingerprint }
}

/// Names and addresses in an answer of a DNS server.
pub fn dns_answer(message: &[u8]) -> Option<(String, Vec<IpAddr>)> {
    let count = |at| u16_at(message, at);
    // An answer to exactly one question.
    if message.get(2)? & 0x80 == 0 || count(4)? != 1 {
        return None;
    }
    let mut labels = vec![];
    let mut at = 12;
    loop {
        let length = usize::from(*message.get(at)?);
        at += 1;
        if length == 0 {
            break;
        }
        if length > 63 || labels.len() > 127 {
            return None;
        }
        labels.push(std::str::from_utf8(message.get(at..at + length)?).ok()?);
        at += length;
    }
    at += 4;
    let mut addresses = vec![];
    for _ in 0..count(6)? {
        // The name is normally a pointer of two bytes.
        loop {
            let length = usize::from(*message.get(at)?);
            at += 1;
            if length == 0 {
                break;
            }
            if length >= 0xC0 {
                at += 1;
                break;
            }
            at += length;
        }
        let (kind, length) = (count(at)?, usize::from(count(at + 8)?));
        at += 10;
        match (kind, length) {
            (1, 4) => addresses.push(IpAddr::from(bytes::<4>(message, at)?)),
            (28, 16) => addresses.push(IpAddr::from(bytes::<16>(message, at)?)),
            _ => {}
        }
        at += length;
    }
    Some((labels.join("."), addresses))
}
