//! Who sent a request, as far as the rate limit needs to know.

use std::net::{IpAddr, Ipv4Addr, Ipv6Addr};

use axum::http::HeaderMap;

/// One sender to the rate limit. It is only ever kept in memory and has no
/// text form, so it can't be logged.
#[derive(Clone, Copy, PartialEq, Eq, Hash)]
pub enum Sender {
    V4(Ipv4Addr),
    /// The first 64 bits: one customer usually has all of the rest.
    V6Network(u64),
    /// Everyone whose address can't be read shares one limit, so hiding it
    /// gains nothing.
    Unreadable,
}

impl Sender {
    pub fn of(headers: &HeaderMap) -> Self {
        match entry_added_by_google(headers).map(|address| address.to_canonical()) {
            Some(IpAddr::V4(address)) => Self::V4(address),
            Some(IpAddr::V6(address)) => Self::V6Network(network(address)),
            None => Self::Unreadable,
        }
    }
}

/// The one place that decides which `X-Forwarded-For` entry is trusted: the
/// last. A service on Cloud Run called at its own address has Google's front
/// end append the caller's address to whatever the caller wrote. Behind a
/// load balancer it would be another entry.
///
/// Split as bytes: a sender may write what isn't text before the last comma.
fn entry_added_by_google(headers: &HeaderMap) -> Option<IpAddr> {
    let last_line = headers.get_all("x-forwarded-for").iter().next_back()?.as_bytes();
    let last_entry = last_line.rsplit(|byte| *byte == b',').next()?;
    std::str::from_utf8(last_entry).ok()?.trim().parse().ok()
}

fn network(address: Ipv6Addr) -> u64 {
    (address.to_bits() >> 64) as u64
}

#[cfg(test)]
mod tests {
    use axum::http::HeaderValue;

    use super::*;

    fn sender(lines: &[&[u8]]) -> Sender {
        let mut headers = HeaderMap::new();
        for line in lines {
            headers.append("x-forwarded-for", HeaderValue::from_bytes(line).unwrap());
        }
        Sender::of(&headers)
    }

    #[test]
    fn what_the_sender_wrote_first_changes_nothing() {
        let honest = sender(&[b"203.0.113.7"]);
        assert!(honest == Sender::V4(Ipv4Addr::new(203, 0, 113, 7)));
        assert!(sender(&[b"198.51.100.1, 203.0.113.7"]) == honest);
        assert!(sender(&[b"198.51.100.1,198.51.100.2,203.0.113.7"]) == honest);
        assert!(sender(&[b"\xff\xfe, 203.0.113.7"]) == honest);
        assert!(sender(&[b"198.51.100.1", b"203.0.113.7"]) == honest);
        assert!(sender(&[b"203.0.113.7, 198.51.100.1"]) != honest);
    }

    #[test]
    fn an_ipv6_sender_is_its_network() {
        assert!(sender(&[b"2001:db8:1:2::1"]) == sender(&[b"2001:db8:1:2:ffff::9"]));
        assert!(sender(&[b"2001:db8:1:2::1"]) != sender(&[b"2001:db8:1:3::1"]));
        assert!(sender(&[b"::ffff:203.0.113.7"]) == sender(&[b"203.0.113.7"]));
    }

    #[test]
    fn unreadable_addresses_are_one_sender() {
        assert!(sender(&[]) == Sender::Unreadable);
        assert!(sender(&[b"203.0.113.7, unknown"]) == Sender::Unreadable);
        assert!(sender(&[b"203.0.113.7, \xff"]) == Sender::Unreadable);
    }
}
