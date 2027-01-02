//! Reads the summaries of connections that routers send: NetFlow 5 and 9, and IPFIX.

use std::{
    collections::HashMap,
    net::{IpAddr, Ipv4Addr, Ipv6Addr},
};

/// Protects against a sender that invents templates.
const MOST_TEMPLATES: usize = 1_000;
const MOST_FIELDS: usize = 200;
/// Routers describe their records only now and then. Until then, this many sets are kept.
const MOST_EARLY: usize = 2_000;
const VARIABLE: u16 = 65_535;

/// One direction of a connection, unless `replied` is there too.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct Flow {
    pub from: (IpAddr, u16),
    pub to: (IpAddr, u16),
    /// The same ends behind the address translation of the router.
    pub inner_from: Option<IpAddr>,
    pub inner_to: Option<IpAddr>,
    pub protocol: u8,
    pub sent: u64,
    pub replied: u64,
    /// On the clock of the router. `None` if it does not tell.
    pub started: Option<u64>,
    pub duration_ms: u64,
    /// Seen where it leaves the router, and not where it enters.
    pub is_egress: bool,
}

#[derive(Clone, Copy)]
struct Field {
    /// 0 for fields that only one maker knows.
    id: u16,
    length: u16,
}

#[derive(Default)]
pub struct Decoder {
    /// By the part of the router that sends them, and their number.
    templates: HashMap<(u32, u16), Vec<Field>>,
    /// Records that came before their template.
    early: HashMap<(u32, u16), Vec<Vec<u8>>>,
    early_sets: usize,
}

fn number(bytes: &[u8]) -> u64 {
    bytes.iter().fold(0, |number, byte| number << 8 | u64::from(*byte))
}

fn at<const N: usize>(data: &[u8], place: usize) -> Option<u64> {
    data.get(place..place + N).map(number)
}

impl Decoder {
    pub fn read(&mut self, message: &[u8]) -> Vec<Flow> {
        match at::<2>(message, 0) {
            Some(5) => version_5(message),
            Some(9) => self.sets(message, 20, at::<4>(message, 16), 0),
            Some(10) => {
                let length = at::<2>(message, 2).map_or(0, |length| length as usize);
                self.sets(&message[..length.min(message.len())], 16, at::<4>(message, 12), 2)
            }
            _ => None,
        }
        .unwrap_or_default()
    }

    /// `template_set` is the number of the sets that describe templates.
    fn sets(
        &mut self,
        message: &[u8],
        header: usize,
        part: Option<u64>,
        template_set: u64,
    ) -> Option<Vec<Flow>> {
        let part = u32::try_from(part?).ok()?;
        let mut rest = message.get(header..)?;
        let mut flows = vec![];
        while let (Some(id), Some(length)) = (at::<2>(rest, 0), at::<2>(rest, 2)) {
            let Some(content) = rest.get(4..length as usize) else { break };
            if id == template_set {
                for key in self.learn(part, content, template_set == 2) {
                    flows.extend(self.late(key));
                }
            } else if id >= 256 {
                let key = (part, id as u16);
                if let Some(fields) = self.templates.get(&key) {
                    flows.extend(records(fields, content));
                } else if self.early_sets < MOST_EARLY {
                    self.early_sets += 1;
                    self.early.entry(key).or_default().push(content.to_vec());
                }
            }
            rest = &rest[length as usize..];
        }
        Some(flows)
    }

    /// Reads what came before this template.
    fn late(&mut self, key: (u32, u16)) -> Vec<Flow> {
        let sets = self.early.remove(&key).unwrap_or_default();
        self.early_sets -= sets.len();
        let Some(fields) = self.templates.get(&key) else { return vec![] };
        sets.iter().flat_map(|content| records(fields, content)).collect()
    }

    /// The templates that are known now.
    fn learn(&mut self, part: u32, mut content: &[u8], is_ipfix: bool) -> Vec<(u32, u16)> {
        const MAKER: u64 = 0x8000;
        let mut learned = vec![];
        while let (Some(id), Some(count)) = (at::<2>(content, 0), at::<2>(content, 2)) {
            if id < 256 || count as usize > MOST_FIELDS {
                return learned;
            }
            let mut place = 4;
            let mut fields = vec![];
            for _ in 0..count {
                let (Some(kind), Some(length)) = (at::<2>(content, place), at::<2>(content, place + 2))
                else {
                    return learned;
                };
                let is_of_maker = is_ipfix && kind & MAKER != 0;
                place += if is_of_maker { 8 } else { 4 };
                fields.push(Field { id: if is_of_maker { 0 } else { kind as u16 }, length: length as u16 });
            }
            let key = (part, id as u16);
            if self.templates.len() < MOST_TEMPLATES || self.templates.contains_key(&key) {
                self.templates.insert(key, fields);
                learned.push(key);
            }
            let Some(next) = content.get(place..) else { return learned };
            content = next;
        }
        learned
    }
}

fn records(fields: &[Field], mut content: &[u8]) -> Vec<Flow> {
    let mut flows = vec![];
    while let Some((flow, next)) = record(fields, content) {
        flows.extend(flow);
        content = next;
    }
    flows
}

/// The flow of one record, if it has addresses, and what follows it.
fn record<'a>(fields: &[Field], data: &'a [u8]) -> Option<(Option<Flow>, &'a [u8])> {
    let mut rest = data;
    let mut values: HashMap<u16, &[u8]> = HashMap::new();
    for field in fields {
        let mut length = usize::from(field.length);
        if field.length == VARIABLE {
            length = usize::from(*rest.first()?);
            rest = &rest[1..];
            if length == 255 {
                length = at::<2>(rest, 0)? as usize;
                rest = &rest[2..];
            }
        }
        let (value, next) = rest.split_at_checked(length)?;
        rest = next;
        if field.id != 0 {
            values.insert(field.id, value);
        }
    }
    // Nothing was read, so this would never end.
    if rest.len() == data.len() {
        return None;
    }
    Some((flow(&values), rest))
}

fn flow(values: &HashMap<u16, &[u8]>) -> Option<Flow> {
    let value = |id: u16| values.get(&id).filter(|bytes| bytes.len() <= 8).map(|bytes| number(bytes));
    let address = |v4: u16, v6: u16| {
        let found = |id| values.get(&id).copied();
        let v4 = found(v4)
            .and_then(|bytes| <[u8; 4]>::try_from(bytes).ok())
            .map(|ip| IpAddr::from(Ipv4Addr::from(ip)));
        let v6 = found(v6)
            .and_then(|bytes| <[u8; 16]>::try_from(bytes).ok())
            .map(|ip| IpAddr::from(Ipv6Addr::from(ip)));
        [v4, v6].into_iter().flatten().find(|ip| !ip.is_unspecified())
    };
    let port = |id| value(id).map_or(0, |port| port as u16);
    let between = |start, end| Some(value(end)?.saturating_sub(value(start)?));
    Some(Flow {
        from: (address(8, 27)?, port(7)),
        to: (address(12, 28)?, port(11)),
        inner_from: address(225, 281),
        inner_to: address(226, 282),
        protocol: value(4).map_or(0, |protocol| protocol as u8),
        // Firewalls count what the one who started sent, and what came back.
        sent: value(1).or_else(|| value(231)).or_else(|| value(23)).unwrap_or(0),
        replied: value(232).unwrap_or(0),
        started: value(22).or_else(|| value(152)).or_else(|| value(150)),
        duration_ms: between(22, 21)
            .or_else(|| between(152, 153))
            .or_else(|| between(150, 151).map(|seconds| seconds.saturating_mul(1000)))
            .or_else(|| value(161))
            .unwrap_or(0),
        is_egress: value(61) == Some(1),
    })
}

fn version_5(message: &[u8]) -> Option<Vec<Flow>> {
    const HEADER: usize = 24;
    const RECORD: usize = 48;
    let count = at::<2>(message, 2)? as usize;
    // Some routers count only one of many packets, and say so.
    let one_of = (at::<2>(message, 22)? & 0x3FFF).max(1);
    let records = message.get(HEADER..)?.as_chunks::<RECORD>().0.iter().take(count);
    Some(
        records
            .filter_map(|data| {
                let ip =
                    |place| Some(IpAddr::from(Ipv4Addr::from(u32::try_from(at::<4>(data, place)?).ok()?)));
                let port = |place| at::<2>(data, place).map(|port| port as u16);
                Some(Flow {
                    from: (ip(0)?, port(32)?),
                    to: (ip(4)?, port(34)?),
                    inner_from: None,
                    inner_to: None,
                    protocol: data[38],
                    sent: at::<4>(data, 20)? * one_of,
                    replied: 0,
                    started: at::<4>(data, 24),
                    duration_ms: at::<4>(data, 28)?.saturating_sub(at::<4>(data, 24)?),
                    is_egress: false,
                })
            })
            .collect(),
    )
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
pub mod tests {
    use super::*;

    fn be(values: &[u16]) -> Vec<u8> {
        values.iter().flat_map(|value| value.to_be_bytes()).collect()
    }

    fn set(id: u16, content: &[u8]) -> Vec<u8> {
        let mut set = be(&[id, u16::try_from(content.len() + 4).unwrap()]);
        set.extend(content);
        set
    }

    pub fn ipfix(sets: &[Vec<u8>]) -> Vec<u8> {
        let content = sets.concat();
        let mut message = be(&[10, u16::try_from(content.len() + 16).unwrap()]);
        message.extend([0; 12]);
        message.extend(content);
        message
    }

    /// A download: from the server to the outer address of the router, and behind it to a device.
    pub fn download(server: [u8; 4], outer: [u8; 4], device: [u8; 4], bytes: u32) -> Vec<Vec<u8>> {
        // A field of one maker and one of variable length are in between.
        let template =
            be(&[256, 9, 8, 4, 12, 4, 0x8007, 2, 0, 9, 7, 2, 11, 2, 4, 1, 82, VARIABLE, 1, 4, 226, 4]);
        let mut data = [server, outer].concat();
        data.extend([9, 9]);
        data.extend(be(&[443, 50_000]));
        data.extend([6, 3, b'w', b'a', b'n']);
        data.extend(bytes.to_be_bytes());
        data.extend(device);
        vec![set(2, &template), set(256, &data)]
    }

    #[test]
    fn reads_ipfix_with_the_address_behind_the_router() {
        let sets = download([203, 0, 113, 7], [198, 51, 100, 2], [192, 168, 5, 20], 70_000);
        let mut decoder = Decoder::default();
        // Data that comes before its template has to wait for it.
        assert!(decoder.read(&ipfix(&sets[1..])).is_empty());
        for (message, count) in [(ipfix(&sets), 2), (ipfix(&sets[1..]), 1)] {
            let flows = decoder.read(&message);
            assert_eq!(flows.len(), count);
            assert_eq!(flows[0].from, ([203, 0, 113, 7].into(), 443));
            assert_eq!(flows[0].to, ([198, 51, 100, 2].into(), 50_000));
            assert_eq!(flows[0].inner_to, Some([192, 168, 5, 20].into()));
            assert_eq!((flows[0].protocol, flows[0].sent), (6, 70_000));
        }
    }

    #[test]
    fn reads_version_9_and_its_times() {
        let template = be(&[300, 5, 8, 4, 12, 4, 1, 4, 22, 4, 21, 4]);
        let mut data = vec![192, 168, 5, 20, 203, 0, 113, 7];
        data.extend([1_000_u32, 5_000, 65_000].iter().flat_map(|value| value.to_be_bytes()));
        let two = [data.clone(), data, vec![0, 0]].concat();
        let mut message = be(&[9, 3]);
        message.extend([0; 16]);
        message.extend([set(0, &template), set(300, &two)].concat());
        let flows = Decoder::default().read(&message);
        assert_eq!(flows.len(), 2);
        assert_eq!((flows[1].sent, flows[1].duration_ms), (1_000, 60_000));
    }

    #[test]
    fn reads_version_5_with_sampling() {
        let mut message = be(&[5, 1]);
        message.extend([0; 18]);
        message.extend(be(&[0x4000 | 10]));
        let mut data = vec![0; 48];
        data[..8].copy_from_slice(&[192, 168, 5, 20, 203, 0, 113, 7]);
        data[20..24].copy_from_slice(&500_u32.to_be_bytes());
        data[34..36].copy_from_slice(&443_u16.to_be_bytes());
        data[38] = 17;
        message.extend(data);
        let flows = Decoder::default().read(&message);
        assert_eq!((flows[0].sent, flows[0].to.1, flows[0].protocol), (5_000, 443, 17));
    }

    #[test]
    fn damaged_messages_do_no_harm() {
        let whole = ipfix(&download([203, 0, 113, 7], [198, 51, 100, 2], [192, 168, 5, 20], 1));
        for length in 0..whole.len() {
            Decoder::default().read(&whole[..length]);
            for value in [0, 1, 0x7F, 0xFF] {
                let mut damaged = whole.clone();
                damaged[length] = value;
                let mut decoder = Decoder::default();
                decoder.read(&damaged);
                decoder.read(&whole);
                decoder.read(&damaged);
            }
        }
        // A template whose records are empty.
        let empty = [set(2, &be(&[256, 1, 0x1234, 0])), set(256, &[1, 2, 3, 4])];
        assert!(Decoder::default().read(&ipfix(&empty)).is_empty());
    }
}
