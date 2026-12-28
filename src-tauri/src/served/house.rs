//! Where this computer is reached from the house.

use std::net::{IpAddr, Ipv4Addr, SocketAddr, UdpSocket};

/// Addresses the system is asked its way to, for the address of this computer on that way: one of
/// each kind of network a house has, then one of the Web (kept for examples: nobody's). Nothing is
/// sent to any.
const TOWARDS: [Ipv4Addr; 5] = [Ipv4Addr::new(192, 0, 2, 1), Ipv4Addr::new(192, 168, 1, 1), Ipv4Addr::new(192, 168, 0, 1), Ipv4Addr::new(10, 0, 0, 1), Ipv4Addr::new(172, 16, 0, 1)];

/// The addresses to type in a reading application, the likeliest first.
pub fn addresses(listens: SocketAddr) -> Vec<String> {
    let mut known: Vec<Ipv4Addr> = Vec::new();
    match listens.ip() {
        IpAddr::V4(v4) if v4.is_unspecified() => {
            for own in TOWARDS.iter().filter_map(|to| own_address(*to)) {
                if !known.contains(&own) {
                    known.push(own);
                }
            }
            known.sort_by_key(|own| likely(*own));
        }
        IpAddr::V4(v4) => known.push(v4),
        IpAddr::V6(v6) => return vec![format!("http://[{v6}]:{}", listens.port())],
    }
    known.iter().map(|own| format!("http://{own}:{}", listens.port())).collect()
}

/// The address this computer has on its way there. (A UDP socket "connected" sends nothing: the
/// system only chooses the way.)
fn own_address(to: Ipv4Addr) -> Option<Ipv4Addr> {
    let socket = UdpSocket::bind((Ipv4Addr::UNSPECIFIED, 0)).ok()?;
    socket.connect((to, 9)).ok()?;
    match socket.local_addr().ok()?.ip() {
        IpAddr::V4(own) if !own.is_loopback() && !own.is_unspecified() && super::guard::of_the_house(IpAddr::V4(own)) => Some(own),
        _ => None,
    }
}

/// Most boxes give 192.168, some 10; the rest is more often a virtual computer's or a private
/// network's over the Web.
fn likely(own: Ipv4Addr) -> u8 {
    match own.octets() {
        [192, 168, ..] => 0,
        [10, ..] => 1,
        [172, ..] => 2,
        _ => 3,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_house_s_own_address_comes_first() {
        let mut some = [Ipv4Addr::new(100, 64, 0, 3), Ipv4Addr::new(172, 20, 0, 1), Ipv4Addr::new(192, 168, 1, 20), Ipv4Addr::new(10, 8, 0, 2)];
        some.sort_by_key(|own| likely(*own));
        assert_eq!(some[0], Ipv4Addr::new(192, 168, 1, 20));
        assert_eq!(addresses("127.0.0.1:8380".parse().unwrap()), ["http://127.0.0.1:8380"]);
        // (whatever this computer is on, what is given is of a house, and never this computer alone)
        for given in addresses("0.0.0.0:8380".parse().unwrap()) {
            let ip: IpAddr = given.trim_start_matches("http://").trim_end_matches(":8380").parse().unwrap();
            assert!(super::super::guard::of_the_house(ip) && !ip.is_loopback(), "{given}");
        }
    }
}
