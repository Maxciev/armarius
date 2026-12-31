//! Which networks this computer is on, and where it is reached from each (docs/NETWORK.md,
//! decision 3): the library is given on the networks the user said, and on no other.
//!
//! A network is known by its box: the hardware address of the gateway, and the address it has. No
//! name of a network is asked (systems want a leave for that), and two houses whose boxes both say
//! 192.168.1.1 are two networks. What has no such box is no network of a house: a private network
//! laid over the Web's (a VPN's tunnel has no hardware address), a virtual computer's.

use sha2::{Digest, Sha256};
use std::net::{IpAddr, Ipv4Addr, SocketAddr};

/// A network this computer is on.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Network {
    /// A print of its box: what the settings keep.
    pub id: String,
    /// The address this computer has there.
    pub address: Ipv4Addr,
}

/// The way out of this computer through one of its addresses.
#[derive(Clone, Debug, PartialEq, Eq)]
struct Way {
    address: Ipv4Addr,
    gateway: Ipv4Addr,
    /// The gateway's hardware address; empty when there is none, or when it does not answer.
    hardware: Vec<u8>,
}

/// The networks of a house this computer is on now, the likeliest to be its own first. It may take
/// a few seconds, when a box does not answer.
pub fn networks() -> Vec<Network> {
    of_the_ways(ways())
}

fn of_the_ways(ways: Vec<Way>) -> Vec<Network> {
    let mut known: Vec<Network> = Vec::new();
    for way in ways {
        let own = way.address;
        if own.is_loopback() || own.is_unspecified() || !crate::net::of_the_house(IpAddr::V4(own)) || known.iter().any(|network| network.address == own) {
            continue;
        }
        if let Some(id) = print_of(&way) {
            known.push(Network { id, address: own });
        }
    }
    known.sort_by_key(|network| likely(network.address));
    known
}

/// None for a gateway without a hardware address: nothing would tell this network from another.
fn print_of(way: &Way) -> Option<String> {
    let hardware = &way.hardware;
    if hardware.len() < 6 || hardware.iter().all(|byte| *byte == 0) || hardware.iter().all(|byte| *byte == 0xFF) {
        return None;
    }
    let print = Sha256::digest([b"armarius network ".as_slice(), hardware, &way.gateway.octets()].concat());
    Some(print.iter().take(16).map(|byte| format!("{byte:02x}")).collect())
}

/// The addresses to type in a reading application, the likeliest first: this computer's own on the
/// networks the library is given on, or the one address listened at.
pub fn addresses(listens: SocketAddr, given_on: &[Ipv4Addr]) -> Vec<String> {
    match listens.ip() {
        IpAddr::V4(v4) if v4.is_unspecified() => given_on.iter().map(|own| format!("http://{own}:{}", listens.port())).collect(),
        IpAddr::V4(v4) => vec![format!("http://{v4}:{}", listens.port())],
        IpAddr::V6(v6) => vec![format!("http://[{v6}]:{}", listens.port())],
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

// ---------------------------------------------------------------- Windows

#[cfg(windows)]
fn ways() -> Vec<Way> {
    use windows_sys::Win32::Foundation::{ERROR_BUFFER_OVERFLOW, NO_ERROR};
    use windows_sys::Win32::NetworkManagement::IpHelper::{
        GAA_FLAG_INCLUDE_GATEWAYS, GAA_FLAG_SKIP_ANYCAST, GAA_FLAG_SKIP_DNS_SERVER, GAA_FLAG_SKIP_FRIENDLY_NAME, GAA_FLAG_SKIP_MULTICAST, GetAdaptersAddresses, IP_ADAPTER_ADDRESSES_LH,
    };
    use windows_sys::Win32::NetworkManagement::Ndis::IfOperStatusUp;
    use windows_sys::Win32::Networking::WinSock::AF_INET;

    let flags = GAA_FLAG_INCLUDE_GATEWAYS | GAA_FLAG_SKIP_ANYCAST | GAA_FLAG_SKIP_MULTICAST | GAA_FLAG_SKIP_DNS_SERVER | GAA_FLAG_SKIP_FRIENDLY_NAME;
    let mut size: u32 = 16 << 10;
    let mut held: Vec<u64> = Vec::new();
    let mut read = false;
    // (the list may grow between two questions)
    for _ in 0..4 {
        held = vec![0; (size as usize).div_ceil(8)];
        // SAFETY: the buffer is at least as long as said, and aligned for the structures put in it
        let answered = unsafe { GetAdaptersAddresses(u32::from(AF_INET), flags, std::ptr::null(), held.as_mut_ptr().cast(), &mut size) };
        read = answered == NO_ERROR;
        if answered != ERROR_BUFFER_OVERFLOW {
            break;
        }
    }
    let mut ways = Vec::new();
    let mut next: *const IP_ADAPTER_ADDRESSES_LH = if read { held.as_ptr().cast() } else { std::ptr::null() };
    // SAFETY: the system wrote these lists in `held`, which outlives the walk; each ends in a null
    unsafe {
        while let Some(adapter) = next.as_ref() {
            next = adapter.Next;
            if adapter.OperStatus != IfOperStatusUp {
                continue;
            }
            let index = adapter.Anonymous1.Anonymous.IfIndex;
            let mut own = Vec::new();
            let mut unicast = adapter.FirstUnicastAddress;
            while let Some(one) = unicast.as_ref() {
                own.extend(v4_of(&one.Address));
                unicast = one.Next;
            }
            let mut gateway = adapter.FirstGatewayAddress;
            while let Some(one) = gateway.as_ref() {
                if let Some(gateway) = v4_of(&one.Address).filter(|gateway| !gateway.is_unspecified()) {
                    let hardware = hardware_of(index, gateway);
                    ways.extend(own.iter().map(|address| Way { address: *address, gateway, hardware: hardware.clone() }));
                }
                gateway = one.Next;
            }
        }
    }
    ways
}

/// SAFETY: `address` is one the system gave, with what it leads to still there.
#[cfg(windows)]
unsafe fn v4_of(address: &windows_sys::Win32::Networking::WinSock::SOCKET_ADDRESS) -> Option<Ipv4Addr> {
    use windows_sys::Win32::Networking::WinSock::{AF_INET, SOCKADDR_IN};
    if address.lpSockaddr.is_null() || (address.iSockaddrLength as usize) < size_of::<SOCKADDR_IN>() {
        return None;
    }
    // SAFETY: said above, and long enough; the family is read first
    unsafe { ((*address.lpSockaddr).sa_family == AF_INET).then(|| Ipv4Addr::from((*address.lpSockaddr.cast::<SOCKADDR_IN>()).sin_addr.S_un.S_addr.to_ne_bytes())) }
}

/// A neighbour's hardware address: the one the system has just heard from, else asked anew. (One
/// kept from before may be another network's, whose box has the same address.)
#[cfg(windows)]
fn hardware_of(interface: u32, neighbour: Ipv4Addr) -> Vec<u8> {
    use windows_sys::Win32::Foundation::NO_ERROR;
    use windows_sys::Win32::NetworkManagement::IpHelper::{GetIpNetEntry2, MIB_IPNET_ROW2, ResolveIpNetEntry2};
    use windows_sys::Win32::Networking::WinSock::{AF_INET, NlnsReachable};
    // SAFETY: a row of zeros is a valid one, filled as the two calls ask (the interface, the address)
    unsafe {
        let mut row: MIB_IPNET_ROW2 = std::mem::zeroed();
        row.InterfaceIndex = interface;
        row.Address.Ipv4.sin_family = AF_INET;
        row.Address.Ipv4.sin_addr.S_un.S_addr = u32::from_ne_bytes(neighbour.octets());
        let asked = row;
        let heard = GetIpNetEntry2(&mut row) == NO_ERROR && row.State == NlnsReachable;
        if !heard {
            row = asked;
            if ResolveIpNetEntry2(&mut row, std::ptr::null()) != NO_ERROR {
                return Vec::new();
            }
        }
        row.PhysicalAddress[..(row.PhysicalAddressLength as usize).min(row.PhysicalAddress.len())].to_vec()
    }
}

// ---------------------------------------------------------------- Mac and Linux

/// The IPv4 addresses of this computer, each with its interface's name.
#[cfg(unix)]
fn own_addresses() -> Vec<(String, Ipv4Addr)> {
    let mut first: *mut libc::ifaddrs = std::ptr::null_mut();
    // SAFETY: the list is the system's until it is given back below; each entry leads to the next
    unsafe {
        if libc::getifaddrs(&mut first) != 0 {
            return Vec::new();
        }
        let mut own = Vec::new();
        let mut next = first;
        while let Some(one) = next.as_ref() {
            next = one.ifa_next;
            if one.ifa_addr.is_null() || i32::from((*one.ifa_addr).sa_family) != libc::AF_INET || one.ifa_flags as i32 & libc::IFF_UP == 0 {
                continue;
            }
            let address = Ipv4Addr::from((*one.ifa_addr.cast::<libc::sockaddr_in>()).sin_addr.s_addr.to_ne_bytes());
            own.push((std::ffi::CStr::from_ptr(one.ifa_name).to_string_lossy().into_owned(), address));
        }
        libc::freeifaddrs(first);
        own
    }
}

/// The ways out, from the gateways and the neighbours the system lists, by interface.
#[cfg(any(unix, test))]
fn joined(own: &[(String, Ipv4Addr)], gateways: &[(String, Ipv4Addr)], hardware: impl Fn(&str, Ipv4Addr) -> Vec<u8>) -> Vec<Way> {
    let mut ways = Vec::new();
    for (interface, gateway) in gateways {
        let known = hardware(interface, *gateway);
        ways.extend(own.iter().filter(|(of, _)| of == interface).map(|(_, address)| Way { address: *address, gateway: *gateway, hardware: known.clone() }));
    }
    ways
}

/// "a4:5e:60:1:2:3", as the systems write it (a Mac leaves out the zeros at the beginning).
#[cfg(any(unix, test))]
fn hardware_said(text: &str) -> Vec<u8> {
    text.split(':').map(|part| u8::from_str_radix(part, 16)).collect::<Result<_, _>>().unwrap_or_default()
}

/// The system asks a neighbour its hardware address when something is sent to it: a byte, to the
/// port that throws all away.
#[cfg(unix)]
fn wake(neighbour: Ipv4Addr) {
    if let Ok(socket) = std::net::UdpSocket::bind((Ipv4Addr::UNSPECIFIED, 0)) {
        let _ = socket.send_to(&[0], (neighbour, 9));
    }
}

/// Asked again a few times, when the system does not have it yet.
#[cfg(unix)]
fn waited_for(neighbour: Ipv4Addr, ask: impl Fn() -> Vec<u8>) -> Vec<u8> {
    wake(neighbour);
    for _ in 0..5 {
        let known = ask();
        if !known.is_empty() {
            return known;
        }
        std::thread::sleep(std::time::Duration::from_millis(200));
    }
    Vec::new()
}

#[cfg(target_os = "macos")]
fn ways() -> Vec<Way> {
    let said = |program: &str, words: &[&str]| std::process::Command::new(program).args(words).output().map(|out| String::from_utf8_lossy(&out.stdout).into_owned()).unwrap_or_default();
    let gateways = mac_gateways(&said("/usr/sbin/netstat", &["-rn", "-f", "inet"]));
    joined(&own_addresses(), &gateways, |interface, gateway| waited_for(gateway, || mac_neighbour(&said("/usr/sbin/arp", &["-n", &gateway.to_string()]), interface)))
}

/// The lines "default  192.168.1.1  UGScg  en0" of `netstat -rn`.
#[cfg(any(target_os = "macos", test))]
fn mac_gateways(table: &str) -> Vec<(String, Ipv4Addr)> {
    let of = |line: &str| {
        let words: Vec<&str> = line.split_whitespace().collect();
        (words.first() == Some(&"default")).then(|| Some((words.get(3)?.to_string(), words.get(1)?.parse().ok()?)))?
    };
    table.lines().filter_map(of).collect()
}

/// "? (192.168.1.1) at a4:5e:60:1:2:3 on en0 ifscope [ethernet]", of this interface.
#[cfg(any(target_os = "macos", test))]
fn mac_neighbour(said: &str, interface: &str) -> Vec<u8> {
    let of = |line: &str| {
        let words: Vec<&str> = line.split_whitespace().collect();
        let after = |word: &str| words.iter().position(|one| *one == word).and_then(|at| words.get(at + 1)).copied();
        (after("on") == Some(interface)).then(|| hardware_said(after("at").unwrap_or_default()))
    };
    said.lines().filter_map(of).find(|hardware| !hardware.is_empty()).unwrap_or_default()
}

#[cfg(all(unix, not(target_os = "macos")))]
fn ways() -> Vec<Way> {
    let read = |path: &str| std::fs::read_to_string(path).unwrap_or_default();
    let gateways = linux_gateways(&read("/proc/net/route"));
    joined(&own_addresses(), &gateways, |interface, gateway| waited_for(gateway, || linux_neighbour(&read("/proc/net/arp"), interface, gateway)))
}

/// The lines of `/proc/net/route` that lead anywhere (destination and mask 0) through a gateway.
#[cfg(any(all(unix, not(target_os = "macos")), test))]
fn linux_gateways(table: &str) -> Vec<(String, Ipv4Addr)> {
    let of = |line: &str| {
        let words: Vec<&str> = line.split_whitespace().collect();
        let gateway = u32::from_str_radix(words.get(2)?, 16).ok()?;
        // (the number as it stands in memory: the first byte of the address first)
        let whole = words.get(1) == Some(&"00000000") && words.get(7) == Some(&"00000000");
        (whole && gateway != 0).then(|| (words[0].to_string(), Ipv4Addr::from(gateway.to_ne_bytes())))
    };
    table.lines().filter_map(of).collect()
}

/// The line of `/proc/net/arp` of this neighbour, on this interface, once it answered.
#[cfg(any(all(unix, not(target_os = "macos")), test))]
fn linux_neighbour(table: &str, interface: &str, neighbour: Ipv4Addr) -> Vec<u8> {
    let of = |line: &str| {
        let words: Vec<&str> = line.split_whitespace().collect();
        let (&[address, _, flags, hardware, _, on], true) = (words.first_chunk::<6>()?, words.len() == 6) else { return None };
        let answered = u32::from_str_radix(flags.trim_start_matches("0x"), 16).ok()? & 2 != 0;
        (address.parse() == Ok(neighbour) && on == interface && answered).then(|| hardware_said(hardware))
    };
    table.lines().find_map(of).unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn way(address: [u8; 4], gateway: [u8; 4], hardware: &[u8]) -> Way {
        Way { address: address.into(), gateway: gateway.into(), hardware: hardware.to_vec() }
    }

    const BOX: [u8; 6] = [0xA4, 0x5E, 0x60, 1, 2, 3];

    #[test]
    fn a_network_is_known_by_its_box() {
        let one = |way: Way| of_the_ways(vec![way]).pop();
        let home = one(way([192, 168, 1, 20], [192, 168, 1, 1], &BOX)).unwrap();
        // another address of this computer on it: the same network
        assert_eq!(one(way([192, 168, 1, 77], [192, 168, 1, 1], &BOX)).unwrap().id, home.id);
        // a café's, whose addresses are the very same: another
        assert_ne!(one(way([192, 168, 1, 20], [192, 168, 1, 1], &[0xA4, 0x5E, 0x60, 1, 2, 4])).unwrap().id, home.id);
        // the hardware address is not said
        assert!(!home.id.contains("a45e60") && home.id.len() == 32);
        // what has no box of its own is no network of a house: a tunnel, a box that does not answer
        for nothing in [&[][..], &[0; 6], &[0xFF; 6], &[1, 2, 3, 4]] {
            assert_eq!(one(way([10, 5, 0, 2], [10, 5, 0, 1], nothing)), None);
        }
        // nor is an address of the Web, or this computer alone
        assert_eq!(one(way([8, 8, 8, 9], [8, 8, 8, 8], &BOX)), None);
        assert_eq!(one(way([127, 0, 0, 1], [127, 0, 0, 1], &BOX)), None);
    }

    #[test]
    fn the_house_s_own_address_comes_first() {
        let on = |address: [u8; 4], last: u8| way(address, [address[0], address[1], address[2], 1], &[2, 0, 0, 0, 0, last]);
        let known = of_the_ways(vec![on([172, 20, 0, 7], 1), on([10, 8, 0, 2], 2), on([192, 168, 1, 20], 3), on([192, 168, 1, 20], 4)]);
        let own: Vec<Ipv4Addr> = known.iter().map(|network| network.address).collect();
        assert_eq!(own, [Ipv4Addr::new(192, 168, 1, 20), Ipv4Addr::new(10, 8, 0, 2), Ipv4Addr::new(172, 20, 0, 7)]);
        assert_eq!(addresses("0.0.0.0:8380".parse().unwrap(), &own[..2]), ["http://192.168.1.20:8380", "http://10.8.0.2:8380"]);
        assert_eq!(addresses("127.0.0.1:8380".parse().unwrap(), &own), ["http://127.0.0.1:8380"]);
    }

    /// This computer's own: whatever it is on, what is found is of a house.
    #[test]
    fn this_computer_s_networks_are_read() {
        for network in networks() {
            assert!(crate::net::of_the_house(IpAddr::V4(network.address)) && !network.address.is_loopback() && network.id.len() == 32, "{network:?}");
        }
    }

    #[test]
    fn a_mac_s_lists_are_read() {
        let table = "Routing tables\n\nInternet:\nDestination        Gateway            Flags               Netif Expire\ndefault            192.168.1.1        UGScg                 en0       \ndefault            link#22            UCSIg               utun4       \n127                127.0.0.1          UCS                   lo0       \n192.168.1          link#11            UCS                   en0      !\n";
        assert_eq!(mac_gateways(table), [("en0".to_string(), Ipv4Addr::new(192, 168, 1, 1))]);
        assert_eq!(mac_neighbour("? (192.168.1.1) at a4:5e:60:1:2:3 on en0 ifscope [ethernet]\n", "en0"), BOX);
        for none in ["? (192.168.1.1) at a4:5e:60:1:2:3 on en1 ifscope [ethernet]", "? (192.168.1.1) at (incomplete) on en0 ifscope [ethernet]", "192.168.1.1 (192.168.1.1) -- no entry", ""] {
            assert!(mac_neighbour(none, "en0").is_empty(), "{none}");
        }
    }

    #[test]
    fn a_linux_s_lists_are_read() {
        let gateway = format!("{:08X}", u32::from_ne_bytes([192, 168, 1, 1]));
        let table = format!(
            "Iface\tDestination\tGateway \tFlags\tRefCnt\tUse\tMetric\tMask\t\tMTU\tWindow\tIRTT\nwlan0\t00000000\t{gateway}\t0003\t0\t0\t600\t00000000\t0\t0\t0\ntun0\t00000000\t00000000\t0001\t0\t0\t50\t00000000\t0\t0\t0\nwlan0\t0001A8C0\t00000000\t0001\t0\t0\t600\t00FFFFFF\t0\t0\t0\n"
        );
        let to = Ipv4Addr::new(192, 168, 1, 1);
        assert_eq!(linux_gateways(&table), [("wlan0".to_string(), to)]);
        let arp = "IP address       HW type     Flags       HW address            Mask     Device\n192.168.1.1      0x1         0x2         a4:5e:60:01:02:03     *        wlan0\n192.168.1.9      0x1         0x0         00:00:00:00:00:00     *        wlan0\n";
        assert_eq!(linux_neighbour(arp, "wlan0", to), BOX);
        assert!(linux_neighbour(arp, "eth0", to).is_empty() && linux_neighbour(arp, "wlan0", Ipv4Addr::new(192, 168, 1, 9)).is_empty());
        let own = [("wlan0".to_string(), Ipv4Addr::new(192, 168, 1, 20)), ("lo".to_string(), Ipv4Addr::LOCALHOST)];
        assert_eq!(joined(&own, &linux_gateways(&table), |interface, gateway| linux_neighbour(arp, interface, gateway)), [way([192, 168, 1, 20], [192, 168, 1, 1], &BOX)]);
    }
}
