use std::{net::Ipv4Addr, time::Duration};

use tokio::{net::UdpSocket, time::timeout};

use super::clean;

const ANSWER_WITHIN: Duration = Duration::from_secs(1);

/// Node status request for the wildcard name (RFC 1002, section 4.2.17).
const REQUEST: [u8; 50] = {
    let mut packet = [0_u8; 50];
    packet[0] = 0x4e; // transaction id
    packet[1] = 0x53;
    packet[5] = 1; // one question
    packet[12] = 32; // encoded name: '*' and 15 zero bytes, each as two letters
    packet[13] = b'C';
    packet[14] = b'K';
    let mut i = 15;
    while i < 45 {
        packet[i] = b'A';
        i += 1;
    }
    packet[47] = 0x21; // type NBSTAT
    packet[49] = 1; // class IN
    packet
};

pub async fn name(source: Ipv4Addr, ip: Ipv4Addr) -> Option<String> {
    let socket = UdpSocket::bind((source, 0)).await.ok()?;
    socket.connect((ip, 137)).await.ok()?;
    socket.send(&REQUEST).await.ok()?;
    let mut buffer = [0_u8; 1024];
    let length = timeout(ANSWER_WITHIN, socket.recv(&mut buffer)).await.ok()?.ok()?;
    parse(buffer.get(..length)?)
}

fn parse(packet: &[u8]) -> Option<String> {
    const COUNT: usize = 56;
    const GROUP: u8 = 0x80;
    if packet.get(..2)? != &REQUEST[..2] {
        return None;
    }
    let count = usize::from(*packet.get(COUNT)?);
    packet.get(COUNT + 1..)?.as_chunks::<18>().0.iter().take(count).find_map(|entry| {
        let is_computer_name = entry[15] == 0 && entry[16] & GROUP == 0;
        is_computer_name.then(|| clean(&String::from_utf8_lossy(&entry[..15]))).flatten()
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn response(names: &[(&str, u8, u8)]) -> Vec<u8> {
        let mut packet = vec![0; 56];
        packet[..2].copy_from_slice(&REQUEST[..2]);
        packet.push(names.len() as u8);
        for (name, suffix, flags) in names {
            packet.extend(format!("{name:<15}").bytes());
            packet.extend([*suffix, *flags, 0]);
        }
        packet
    }

    #[test]
    fn picks_the_computer_name_and_not_the_workgroup() {
        let packet = response(&[("WORKGROUP", 0, 0x84), ("OFFICE-PC", 0x20, 4), ("OFFICE-PC", 0, 4)]);
        assert_eq!(parse(&packet).as_deref(), Some("OFFICE-PC"));
    }

    #[test]
    fn survives_broken_packets() {
        let packet = response(&[("OFFICE-PC", 0, 4)]);
        for length in 0..packet.len() {
            assert_eq!(parse(&packet[..length]), None, "{length}");
        }
        let mut lying = packet;
        lying[56] = 255;
        assert_eq!(parse(&lying).as_deref(), Some("OFFICE-PC"));
    }
}
