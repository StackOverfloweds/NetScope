//! The name of the server at the start of a connection. Devices send it before the encryption begins;
//! nothing that is encrypted for the server alone is opened.

use std::collections::BTreeMap;

use aws_lc_rs::{
    aead::{AES_128_GCM, Aad, LessSafeKey, Nonce, UnboundKey, quic},
    hkdf,
};

/// Large keys make the first message long, and a few packets may carry it.
const MOST_BYTES: usize = 16 * 1024;
const MOST_PIECES: usize = 64;

#[derive(Debug, PartialEq, Eq)]
pub enum Found {
    Name(String),
    /// More packets are needed.
    Incomplete,
    /// There is no name, or this is something else.
    Nothing,
}

/// Collects the start of one connection, whatever order its pieces arrive in.
#[derive(Default)]
pub struct Opening {
    pieces: BTreeMap<u64, Vec<u8>>,
    size: usize,
    /// Position of the first byte, for TCP.
    first: Option<u32>,
    keys: Option<QuicKeys>,
}

impl Opening {
    pub fn is_empty(&self) -> bool {
        self.pieces.is_empty()
    }

    fn keep(&mut self, at: u64, data: &[u8]) -> bool {
        if data.is_empty() || self.pieces.contains_key(&at) {
            return true;
        }
        self.size += data.len();
        self.pieces.insert(at, data.to_vec());
        self.size <= MOST_BYTES && self.pieces.len() <= MOST_PIECES
    }

    /// Everything from the beginning up to the first gap.
    fn start(&self) -> Vec<u8> {
        let mut whole: Vec<u8> = vec![];
        for (at, piece) in &self.pieces {
            let Some(known) = usize::try_from(*at).ok().and_then(|at| whole.len().checked_sub(at)) else {
                break;
            };
            whole.extend(piece.get(known..).unwrap_or_default());
        }
        whole
    }

    /// What a device sent over TCP.
    pub fn tcp(&mut self, sequence: u32, payload: &[u8]) -> Found {
        if payload.is_empty() {
            return Found::Incomplete;
        }
        let first = *self.first.get_or_insert(sequence);
        let at = sequence.wrapping_sub(first);
        // Before the beginning, or far behind it.
        if at as usize > MOST_BYTES || !self.keep(at.into(), payload) {
            return Found::Nothing;
        }
        let stream = self.start();
        match stream.first() {
            Some(0x16) => {
                let (message, is_damaged) = handshake(&stream);
                match server_name(&message) {
                    Found::Incomplete if is_damaged => Found::Nothing,
                    found => found,
                }
            }
            Some(letter) if letter.is_ascii_uppercase() => http_host(&stream),
            Some(_) => Found::Nothing,
            None => Found::Incomplete,
        }
    }

    /// What a device sent over UDP, in case it is QUIC.
    pub fn quic(&mut self, datagram: &[u8]) -> Found {
        let mut rest = datagram;
        let mut has_initial = false;
        while let Some((packet, next)) = Initial::parse(rest) {
            rest = next;
            let Some(packet) = packet else { continue };
            has_initial = true;
            if self.keys.is_none() {
                self.keys = QuicKeys::of(packet.version, packet.destination);
            }
            let Some(content) = self.keys.as_ref().and_then(|keys| keys.open(&packet)) else { continue };
            for (at, data) in crypto_frames(&content) {
                if !self.keep(at, data) {
                    return Found::Nothing;
                }
            }
        }
        if !has_initial && self.keys.is_none() {
            return Found::Nothing;
        }
        server_name(&self.start())
    }
}

/// The handshake inside the TLS records, and whether something else follows it.
fn handshake(stream: &[u8]) -> (Vec<u8>, bool) {
    let mut message = vec![];
    let mut rest = stream;
    while let [kind, major, _, high, low, after @ ..] = rest {
        if (*kind, *major) != (0x16, 3) {
            return (message, true);
        }
        let length = usize::from(u16::from_be_bytes([*high, *low]));
        let (record, next) = after.split_at(length.min(after.len()));
        message.extend(record);
        rest = next;
    }
    (message, false)
}

struct Reader<'a>(&'a [u8]);

impl<'a> Reader<'a> {
    fn take(&mut self, length: usize) -> Option<&'a [u8]> {
        let (taken, rest) = self.0.split_at_checked(length)?;
        self.0 = rest;
        Some(taken)
    }

    /// A number of up to four bytes.
    fn number(&mut self, length: usize) -> Option<usize> {
        Some(self.take(length)?.iter().fold(0, |number, byte| number << 8 | usize::from(*byte)))
    }

    /// A number whose first two bits tell its length.
    fn variable(&mut self) -> Option<u64> {
        let first = *self.0.first()?;
        let bytes = self.take(1 << (first >> 6))?;
        Some(bytes[1..].iter().fold(u64::from(first & 0x3F), |number, byte| number << 8 | u64::from(*byte)))
    }
}

/// Finds the name in a "client hello", also if its end is missing.
fn server_name(message: &[u8]) -> Found {
    match message.first() {
        None => return Found::Incomplete,
        Some(1) => {}
        Some(_) => return Found::Nothing,
    }
    let search = || {
        let mut reader = Reader(message);
        reader.take(1)?;
        let end = reader.number(3)? + 4;
        reader.take(2 + 32)?;
        for size in [1, 2, 1] {
            let length = reader.number(size)?;
            reader.take(length)?;
        }
        reader.take(2)?;
        // Behind the whole message there is nothing to wait for.
        while message.len() - reader.0.len() < end {
            let (kind, length) = (reader.number(2)?, reader.number(2)?);
            let content = reader.take(length)?;
            if kind == 0 {
                let mut list = Reader(content);
                list.take(3)?;
                let length = list.number(2)?;
                return Some(std::str::from_utf8(list.take(length)?).ok().map(str::to_owned));
            }
        }
        Some(None)
    };
    match search() {
        Some(Some(name)) => Found::Name(name),
        Some(None) => Found::Nothing,
        None => Found::Incomplete,
    }
}

const METHODS: [&str; 7] = ["GET ", "POST ", "HEAD ", "PUT ", "OPTIONS ", "DELETE ", "PATCH "];

/// The name in a request without encryption.
fn http_host(stream: &[u8]) -> Found {
    let text = String::from_utf8_lossy(stream);
    let is_request = METHODS.iter().any(|method| {
        let length = method.len().min(stream.len());
        method.as_bytes()[..length] == stream[..length]
    });
    if !is_request {
        return Found::Nothing;
    }
    let mut lines = text.split("\r\n");
    if !lines.next().is_some_and(|line| !text.contains("\r\n") || line.contains(" HTTP/1.")) {
        return Found::Nothing;
    }
    for line in lines {
        if line.is_empty() {
            return Found::Nothing;
        }
        if let Some((name, value)) = line.split_once(':')
            && name.eq_ignore_ascii_case("host")
            // The line is complete only when another one follows.
            && text.contains(&format!("{line}\r\n"))
        {
            let host = value.trim();
            return Found::Name(host.split(':').next().unwrap_or(host).to_owned());
        }
    }
    Found::Incomplete
}

/// The first packets of QUIC. Their keys are public: RFC 9001 derives them from the packet itself.
struct Initial<'a> {
    version: u32,
    destination: &'a [u8],
    whole: &'a [u8],
    /// Where the protected packet number begins.
    number_at: usize,
}

impl<'a> Initial<'a> {
    /// The packet, if it is an initial one, and what follows in the same datagram.
    fn parse(datagram: &'a [u8]) -> Option<(Option<Self>, &'a [u8])> {
        let first = *datagram.first()?;
        if first & 0xC0 != 0xC0 {
            return None;
        }
        let mut reader = Reader(datagram);
        reader.take(1)?;
        let version = u32::try_from(reader.number(4)?).ok()?;
        let kind = first >> 4 & 3;
        let is_initial = match version {
            V1 => kind == 0,
            V2 => kind == 1,
            _ => return None,
        };
        let length = reader.number(1)?;
        let destination = reader.take(length)?;
        let length = reader.number(1)?;
        reader.take(length)?;
        if is_initial {
            let token = usize::try_from(reader.variable()?).ok()?;
            reader.take(token)?;
        }
        let length = usize::try_from(reader.variable()?).ok()?;
        let number_at = datagram.len() - reader.0.len();
        reader.take(length)?;
        let (whole, rest) = datagram.split_at(number_at + length);
        Some((is_initial.then_some(Self { version, destination, whole, number_at }), rest))
    }
}

const V1: u32 = 1;
const V2: u32 = 0x6B33_43CF;
const SALT_V1: [u8; 20] = [
    0x38, 0x76, 0x2c, 0xf7, 0xf5, 0x59, 0x34, 0xb3, 0x4d, 0x17, 0x9a, 0xe6, 0xa4, 0xc8, 0x0c, 0xad, 0xcc,
    0xbb, 0x7f, 0x0a,
];
const SALT_V2: [u8; 20] = [
    0x0d, 0xed, 0xe3, 0xde, 0xf7, 0x00, 0xa6, 0xdb, 0x81, 0x93, 0x81, 0xbe, 0x6e, 0x26, 0x9d, 0xcb, 0xf9,
    0xbd, 0x2e, 0xd9,
];

struct QuicKeys {
    key: LessSafeKey,
    iv: [u8; 12],
    header: quic::HeaderProtectionKey,
}

struct Length(usize);

impl hkdf::KeyType for Length {
    fn len(&self) -> usize {
        self.0
    }
}

fn expand<const N: usize>(secret: &hkdf::Prk, label: &str) -> Option<[u8; N]> {
    let label = format!("tls13 {label}");
    let size = u16::try_from(N).ok()?.to_be_bytes();
    let info: [&[u8]; 4] = [&size, &[u8::try_from(label.len()).ok()?], label.as_bytes(), &[0]];
    let mut output = [0; N];
    secret.expand(&info, Length(N)).ok()?.fill(&mut output).ok()?;
    Some(output)
}

impl QuicKeys {
    fn of(version: u32, destination: &[u8]) -> Option<Self> {
        let (salt, prefix) = if version == V2 { (SALT_V2, "quicv2") } else { (SALT_V1, "quic") };
        let initial = hkdf::Salt::new(hkdf::HKDF_SHA256, &salt).extract(destination);
        let client: [u8; 32] = expand(&initial, "client in")?;
        let client = hkdf::Prk::new_less_safe(hkdf::HKDF_SHA256, &client);
        let key: [u8; 16] = expand(&client, &format!("{prefix} key"))?;
        let header: [u8; 16] = expand(&client, &format!("{prefix} hp"))?;
        Some(Self {
            key: LessSafeKey::new(UnboundKey::new(&AES_128_GCM, &key).ok()?),
            iv: expand(&client, &format!("{prefix} iv"))?,
            header: quic::HeaderProtectionKey::new(&quic::AES_128, &header).ok()?,
        })
    }

    fn open(&self, packet: &Initial<'_>) -> Option<Vec<u8>> {
        let at = packet.number_at;
        let sample = packet.whole.get(at + 4..at + 20)?;
        let mask = self.header.new_mask(sample).ok()?;
        let mut whole = packet.whole.to_vec();
        whole[0] ^= mask[0] & 0x0F;
        let size = usize::from(whole[0] & 3) + 1;
        let mut nonce = self.iv;
        for index in 0..size {
            whole[at + index] ^= mask[1 + index];
            nonce[12 - size + index] ^= whole[at + index];
        }
        let (header, content) = whole.split_at_mut(at + size);
        let nonce = Nonce::assume_unique_for_key(nonce);
        let content = self.key.open_in_place(nonce, Aad::from(&*header), content).ok()?;
        Some(content.to_vec())
    }
}

fn crypto_frames(content: &[u8]) -> Vec<(u64, &[u8])> {
    let mut found = vec![];
    let mut reader = Reader(content);
    let mut read = || {
        loop {
            match reader.variable()? {
                // Padding and "are you there".
                0 | 1 => {}
                kind @ (2 | 3) => {
                    reader.variable()?;
                    reader.variable()?;
                    let ranges = reader.variable()?;
                    reader.variable()?;
                    for _ in 0..ranges * 2 + if kind == 3 { 3 } else { 0 } {
                        reader.variable()?;
                    }
                }
                6 => {
                    let at = reader.variable()?;
                    let length = usize::try_from(reader.variable()?).ok()?;
                    found.push((at, reader.take(length)?));
                }
                _ => return None::<()>,
            }
        }
    };
    read();
    found
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
pub mod tests {
    use super::*;

    pub fn client_hello(name: &str, padding: usize) -> Vec<u8> {
        let mut extensions = vec![0x00, 0x15];
        extensions.extend(u16::try_from(padding).unwrap().to_be_bytes());
        extensions.extend(vec![0; padding]);
        let length = u16::try_from(name.len()).unwrap();
        extensions.extend([0, 0]);
        extensions.extend((length + 5).to_be_bytes());
        extensions.extend((length + 3).to_be_bytes());
        extensions.push(0);
        extensions.extend(length.to_be_bytes());
        extensions.extend(name.as_bytes());
        let mut body = vec![3, 3];
        body.extend([7; 32]);
        body.extend([0, 0, 2, 0x13, 0x01, 1, 0]);
        body.extend(u16::try_from(extensions.len()).unwrap().to_be_bytes());
        body.extend(extensions);
        let mut message = vec![1];
        message.extend(&u32::try_from(body.len()).unwrap().to_be_bytes()[1..]);
        message.extend(body);
        message
    }

    pub fn record(message: &[u8]) -> Vec<u8> {
        let mut record = vec![0x16, 3, 1];
        record.extend(u16::try_from(message.len()).unwrap().to_be_bytes());
        record.extend(message);
        record
    }

    #[test]
    fn finds_the_name_in_tls() {
        let stream = record(&client_hello("www.example.com", 2000));
        let (first, rest) = stream.split_at(1400);
        let mut opening = Opening::default();
        assert_eq!(opening.tcp(u32::MAX - 5, first), Found::Incomplete);
        assert_eq!(opening.tcp(u32::MAX - 5, first), Found::Incomplete);
        assert_eq!(
            opening.tcp((u32::MAX - 5).wrapping_add(1400), rest),
            Found::Name("www.example.com".into())
        );
    }

    #[test]
    fn other_connections_have_no_name() {
        for start in ["SSH-2.0-OpenSSH", "\x13BitTorrent protocol", "GET / HTTP/1.1\r\n\r\n", "HELLO\r\n"] {
            assert_eq!(Opening::default().tcp(1, start.as_bytes()), Found::Nothing, "{start}");
        }
        assert_eq!(Opening::default().quic(b"\x00\x01 a game"), Found::Nothing);
    }

    #[test]
    fn finds_the_name_without_encryption() {
        let mut opening = Opening::default();
        assert_eq!(opening.tcp(1, b"GET /a HTTP/1.1\r\nHost: cdn.exa"), Found::Incomplete);
        assert_eq!(opening.tcp(31, b"mple.com:80\r\nA"), Found::Name("cdn.example.com".into()));
    }

    /// The example in RFC 9001, appendix A.2.
    #[test]
    fn opens_the_example_of_the_standard() {
        let text = include_str!("rfc9001_a2.hex");
        let digits: Vec<u8> = text.bytes().filter(u8::is_ascii_hexdigit).collect();
        let packet: Vec<u8> = digits
            .chunks(2)
            .map(|pair| u8::from_str_radix(std::str::from_utf8(pair).unwrap(), 16).unwrap())
            .collect();
        assert_eq!(packet.len(), 1200);
        assert_eq!(Opening::default().quic(&packet), Found::Name("example.com".into()));
        for length in 0..packet.len() {
            assert_ne!(Opening::default().quic(&packet[..length]), Found::Name("example.com".into()));
        }
    }

    #[test]
    fn damaged_messages_do_no_harm() {
        let whole = record(&client_hello("www.example.com", 10));
        for length in 0..whole.len() {
            for value in [0, 1, 0x7F, 0xFF] {
                let mut damaged = whole.clone();
                damaged[length] = value;
                Opening::default().tcp(1, &damaged);
                Opening::default().quic(&damaged);
            }
            assert_eq!(Opening::default().tcp(1, &whole[..length]), Found::Incomplete, "{length}");
        }
    }
}
