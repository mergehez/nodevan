use std::net::UdpSocket;

use crate::state::AppState;

#[derive(Default)]
pub struct DnsRuntime {
    pub port: u16,
    pub running: bool,
    pub error: Option<String>,
    pub handle: Option<tauri::async_runtime::JoinHandle<()>>,
}

pub fn start(state: &AppState) -> Result<(), String> {
    let port = {
        let mut inner = state.inner.lock();
        if let Some(handle) = inner.dns.handle.take() {
            handle.abort();
        }
        inner.dns.running = false;
        inner.dns.error = None;
        inner.settings.dns_port
    };

    let socket = match UdpSocket::bind(("127.0.0.1", port)) {
        Ok(socket) => socket,
        Err(err) => {
            let message = format!("Could not bind local DNS on 127.0.0.1:{port}: {err}");
            let mut inner = state.inner.lock();
            inner.dns.port = port;
            inner.dns.error = Some(message.clone());
            inner.dns.running = false;
            return Err(message);
        }
    };
    if let Err(err) = socket.set_nonblocking(true) {
        return Err(format!("Could not configure DNS socket: {err}"));
    }

    let handle = tauri::async_runtime::spawn(async move {
        let socket = match tokio::net::UdpSocket::from_std(socket) {
            Ok(socket) => socket,
            Err(err) => {
                eprintln!("[dns] could not start listener: {err}");
                return;
            }
        };
        let mut buf = [0u8; 1500];
        loop {
            let (len, peer) = match socket.recv_from(&mut buf).await {
                Ok(value) => value,
                Err(err) => {
                    eprintln!("[dns] receive error: {err}");
                    tokio::time::sleep(std::time::Duration::from_millis(100)).await;
                    continue;
                }
            };
            if let Some(response) = response_for(&buf[..len]) {
                let _ = socket.send_to(&response, peer).await;
            }
        }
    });

    {
        let mut inner = state.inner.lock();
        inner.dns.port = port;
        inner.dns.running = true;
        inner.dns.error = None;
        inner.dns.handle = Some(handle);
    }
    Ok(())
}

pub fn restart(state: &AppState) -> Result<(), String> {
    let result = start(state);
    state.emit();
    result
}

fn response_for(query: &[u8]) -> Option<Vec<u8>> {
    if query.len() < 12 {
        return None;
    }
    let flags = u16::from_be_bytes([query[2], query[3]]);
    if flags & 0x8000 != 0 {
        return None; // A response, not a query.
    }
    let qdcount = u16::from_be_bytes([query[4], query[5]]);
    if qdcount == 0 {
        return None;
    }

    let mut position = 12;
    let mut labels: Vec<String> = Vec::new();
    loop {
        if position >= query.len() {
            return None;
        }
        let length = query[position] as usize;
        if length == 0 {
            position += 1;
            break;
        }
        if length & 0xC0 != 0 || length > 63 {
            return None;
        }
        position += 1;
        if position + length > query.len() {
            return None;
        }
        let label = &query[position..position + length];
        let label = String::from_utf8_lossy(label).to_ascii_lowercase();
        labels.push(label);
        position += length;
        if labels.len() > 32 {
            return None;
        }
    }
    if position + 4 > query.len() {
        return None;
    }
    let question_end = position + 4;
    let qtype = u16::from_be_bytes([query[position], query[position + 1]]);
    let qclass = u16::from_be_bytes([query[position + 2], query[position + 3]]);
    let name = labels.join(".");

    let is_test = name == "test" || name.ends_with(".test");
    let wants_a = qtype == 1 && is_test && qclass == 1 && !name.is_empty();
    let wants_aaaa = qtype == 28 && is_test && qclass == 1 && !name.is_empty();

    let mut response = Vec::with_capacity(question_end + 32);
    response.extend_from_slice(&query[0..2]); // transaction id
    let rcode = if is_test && !name.is_empty() {
        0u16
    } else {
        3u16
    };
    let response_flags: u16 = 0x8180 | rcode; // QR, RD, RA
    response.extend_from_slice(&response_flags.to_be_bytes());
    response.extend_from_slice(&1u16.to_be_bytes()); // qdcount
    let answer_count = u16::from(wants_a || wants_aaaa);
    response.extend_from_slice(&answer_count.to_be_bytes());
    response.extend_from_slice(&0u16.to_be_bytes()); // nscount
    response.extend_from_slice(&0u16.to_be_bytes()); // arcount
    response.extend_from_slice(&query[12..question_end]);

    if wants_a || wants_aaaa {
        response.extend_from_slice(&[0xC0, 0x0C]); // pointer to the question name
        response.extend_from_slice(&qtype.to_be_bytes());
        response.extend_from_slice(&1u16.to_be_bytes()); // class IN
        response.extend_from_slice(&5u32.to_be_bytes()); // ttl
        if wants_a {
            response.extend_from_slice(&4u16.to_be_bytes());
            response.extend_from_slice(&[127, 0, 0, 1]);
        } else {
            response.extend_from_slice(&16u16.to_be_bytes());
            response.extend_from_slice(&[0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 1]);
        }
    }

    Some(response)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn query(name: &str, qtype: u16) -> Vec<u8> {
        let mut packet = vec![0x12, 0x34, 0x01, 0x00, 0x00, 0x01, 0, 0, 0, 0, 0, 0];
        for label in name.trim_end_matches('.').split('.') {
            packet.push(label.len() as u8);
            packet.extend_from_slice(label.as_bytes());
        }
        packet.push(0);
        packet.extend_from_slice(&qtype.to_be_bytes());
        packet.extend_from_slice(&1u16.to_be_bytes());
        packet
    }

    fn answer_count(response: &[u8]) -> u16 {
        u16::from_be_bytes([response[6], response[7]])
    }

    #[test]
    fn answers_a_records_with_loopback() {
        let response = response_for(&query("api.test", 1)).unwrap();
        assert_eq!(answer_count(&response), 1);
        assert_eq!(&response[response.len() - 4..], &[127, 0, 0, 1]);
    }

    #[test]
    fn answers_aaaa_records_with_loopback() {
        let response = response_for(&query("api.test", 28)).unwrap();
        assert_eq!(answer_count(&response), 1);
        assert_eq!(response.last().copied(), Some(1));
    }

    #[test]
    fn rejects_non_test_domains_with_nxdomain() {
        let response = response_for(&query("example.com", 1)).unwrap();
        assert_eq!(answer_count(&response), 0);
        assert_eq!(response[3] & 0x0F, 3);
    }

    #[test]
    fn ignores_responses_and_truncated_packets() {
        let mut packet = query("api.test", 1);
        packet[2] |= 0x80;
        assert!(response_for(&packet).is_none());
        assert!(response_for(&[0, 1, 2]).is_none());
    }
}
