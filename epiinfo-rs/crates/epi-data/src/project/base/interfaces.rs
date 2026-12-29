use crate::postgres_security::is_tailscale_ip;
use std::net::{IpAddr, Ipv4Addr, Ipv6Addr};

/// Where others can reach this computer: Tailscale first, then its network.
pub(super) fn ways() -> Vec<IpAddr> {
	let all = reachable_ipv4();
	let tailscale = all.iter().find(|ip| is_tailscale_ip(**ip));
	let network = all.iter().find(|ip| !is_tailscale_ip(**ip));
	let mut found: Vec<_> = tailscale.into_iter().chain(network).copied().collect();
	if found.is_empty() {
		found.extend(network_address());
	}
	found
}

fn network_address() -> Option<IpAddr> {
	let addresses = interface_addresses();
	addresses
		.into_iter()
		.map(|found| found.ip)
		.filter(|ip| !ip.is_loopback() && !ip.is_unspecified() && !ip.is_multicast())
		.filter(|ip| match ip {
			IpAddr::V4(ip) => !ip.is_link_local(),
			IpAddr::V6(ip) => !ip.is_unicast_link_local(),
		})
		.min_by_key(|&ip| (!is_tailscale_ip(ip), ip.is_ipv6()))
}

/// See [`super::local_addresses`].
pub(super) fn reachable_ipv4() -> Vec<IpAddr> {
	sort_out(interface_addresses(), main_address())
}

/// One address of this computer.
struct Found {
	ip: IpAddr,
	/// Only the virtual machines and containers inside this computer use it.
	inside: bool,
}

/// The address used towards other networks first. The inner ones go, since
/// nobody else gets there. But a virtual switch can also carry the real
/// address: so the main one always stays, and all of them when there is none.
fn sort_out(all: Vec<Found>, main: Option<IpAddr>) -> Vec<IpAddr> {
	let known = all.iter().any(|found| Some(found.ip) == main);
	let mut found: Vec<IpAddr> = all
		.into_iter()
		.filter(|found| !known || !found.inside || Some(found.ip) == main)
		.map(|found| found.ip)
		.filter(
			|ip| matches!(ip, IpAddr::V4(v4) if !v4.is_loopback() && !v4.is_link_local()),
		)
		.collect();
	found.sort_by_key(|ip| (Some(*ip) != main, is_tailscale_ip(*ip)));
	found.dedup();
	found
}

/// Whether a network card belongs to Docker or a virtual machine. `name` is
/// the short name on Linux and Mac, the description on Windows. A hotspot of
/// this computer is not among them: others do come in there.
fn is_inside(name: &str) -> bool {
	const SHORT: [&str; 10] = [
		"docker", "br-", "veth", "virbr", "vmnet", "vboxnet", "lxdbr", "lxcbr", "podman",
		"vnic",
	];
	const LONG: [&str; 3] = ["Hyper-V", "VirtualBox", "VMware"];
	SHORT.iter().any(|start| name.starts_with(start))
		|| LONG.iter().any(|part| name.contains(part))
}

/// The address used towards other networks. Nothing is sent: connecting a
/// UDP socket only chooses the network card (192.0.2.1 is kept for examples).
fn main_address() -> Option<IpAddr> {
	let socket = std::net::UdpSocket::bind("0.0.0.0:0").ok()?;
	socket.connect("192.0.2.1:9").ok()?;
	Some(socket.local_addr().ok()?.ip())
}

#[cfg(unix)]
fn interface_addresses() -> Vec<Found> {
	let mut addresses = Vec::new();
	let mut head = std::ptr::null_mut();
	// getifaddrs owns the nodes and their sockaddr values until freeifaddrs.
	unsafe {
		if libc::getifaddrs(&mut head) != 0 {
			return addresses;
		}
		let mut cursor = head;
		while let Some(interface) = cursor.as_ref() {
			cursor = interface.ifa_next;
			if interface.ifa_flags & libc::IFF_UP as libc::c_uint == 0 {
				continue;
			}
			let Some(addr) = interface.ifa_addr.as_ref() else { continue };
			let name = std::ffi::CStr::from_ptr(interface.ifa_name);
			let inside = is_inside(&name.to_string_lossy());
			match i32::from(addr.sa_family) {
				libc::AF_INET => {
					let addr = &*interface.ifa_addr.cast::<libc::sockaddr_in>();
					let ip = Ipv4Addr::from(addr.sin_addr.s_addr.to_ne_bytes());
					addresses.push(Found { ip: ip.into(), inside });
				}
				libc::AF_INET6 => {
					let addr =
						&*interface.ifa_addr.cast::<libc::sockaddr_in6>();
					let ip = Ipv6Addr::from(addr.sin6_addr.s6_addr);
					addresses.push(Found { ip: ip.into(), inside });
				}
				_ => {}
			}
		}
		libc::freeifaddrs(head);
	}
	addresses
}

/// The addresses of this computer's network connections that are up, asked of
/// Windows. Empty when Windows does not answer.
#[cfg(windows)]
fn interface_addresses() -> Vec<Found> {
	use windows_sys::Win32::NetworkManagement::{IpHelper::*, Ndis::IfOperStatusUp};
	use windows_sys::Win32::Networking::WinSock::{
		AF_INET, AF_INET6, AF_UNSPEC, SOCKADDR_IN, SOCKADDR_IN6,
	};
	let mut size = 15_000;
	let flags = GAA_FLAG_SKIP_ANYCAST | GAA_FLAG_SKIP_MULTICAST | GAA_FLAG_SKIP_DNS_SERVER;
	let mut addresses = Vec::new();
	for _ in 0..2 {
		let mut buffer = vec![0u64; (size as usize).div_ceil(8)];
		let head = buffer.as_mut_ptr().cast::<IP_ADAPTER_ADDRESSES_LH>();
		// Windows writes aligned linked lists into this buffer. Their
		// pointers are used only while the buffer is alive.
		unsafe {
			let result = GetAdaptersAddresses(
				u32::from(AF_UNSPEC),
				flags,
				std::ptr::null(),
				head,
				&mut size,
			);
			match result {
				windows_sys::Win32::Foundation::ERROR_BUFFER_OVERFLOW => continue,
				0 => {}
				_ => break,
			}
			let mut cursor = head;
			while let Some(interface) = cursor.as_ref() {
				cursor = interface.Next;
				if interface.OperStatus != IfOperStatusUp {
					continue;
				}
				let inside = is_inside(&wide_text(interface.Description));
				let mut unicast = interface.FirstUnicastAddress;
				while let Some(node) = unicast.as_ref() {
					unicast = node.Next;
					let socket = node.Address.lpSockaddr;
					let Some(addr) = socket.as_ref() else { continue };
					match addr.sa_family {
						AF_INET => {
							let addr = &*socket.cast::<SOCKADDR_IN>();
							let ip = addr.sin_addr.S_un.S_addr;
							let ip = Ipv4Addr::from(ip.to_ne_bytes());
							addresses.push(Found {
								ip: ip.into(),
								inside,
							});
						}
						AF_INET6 => {
							let addr = &*socket.cast::<SOCKADDR_IN6>();
							let ip = Ipv6Addr::from(
								addr.sin6_addr.u.Byte,
							);
							addresses.push(Found {
								ip: ip.into(),
								inside,
							});
						}
						_ => {}
					}
				}
			}
		}
		break;
	}
	addresses
}

/// A text Windows gave, up to its closing zero.
///
/// # Safety
/// `text` is null or points to a text that ends with a zero.
#[cfg(windows)]
unsafe fn wide_text(text: *const u16) -> String {
	if text.is_null() {
		return String::new();
	}
	let mut length = 0;
	while *text.add(length) != 0 {
		length += 1;
	}
	String::from_utf16_lossy(std::slice::from_raw_parts(text, length))
}

#[cfg(test)]
mod tests {
	use super::*;

	fn found(ip: &str, card: &str) -> Found {
		Found { ip: ip.parse().unwrap(), inside: is_inside(card) }
	}

	fn sorted(all: Vec<Found>, main: Option<&str>) -> Vec<String> {
		let main = main.map(|ip| ip.parse().unwrap());
		sort_out(all, main).iter().map(IpAddr::to_string).collect()
	}

	#[test]
	fn others_get_no_address_that_leads_nowhere() {
		let all = vec![
			found("127.0.0.1", "lo"),
			found("172.17.0.1", "docker0"),
			found("100.81.0.7", "tailscale0"),
			found("192.168.1.20", "wlp1s0"),
		];
		assert_eq!(sorted(all, Some("192.168.1.20")), ["192.168.1.20", "100.81.0.7"]);
	}

	/// With a virtual switch in between, Windows gives the real address to it.
	#[test]
	fn the_main_address_stays_on_a_virtual_card() {
		let all = vec![
			found("172.20.0.1", "Hyper-V Virtual Ethernet Adapter"),
			found("192.168.1.9", "Hyper-V Virtual Ethernet Adapter #2"),
			found("192.168.137.1", "Microsoft Wi-Fi Direct Virtual Adapter"),
		];
		assert_eq!(sorted(all, Some("192.168.1.9")), ["192.168.1.9", "192.168.137.1"]);
	}

	#[test]
	fn all_stay_when_the_main_one_is_not_known() {
		let all = vec![found("192.168.56.1", "VirtualBox Host-Only Ethernet Adapter")];
		assert_eq!(sorted(all, None), ["192.168.56.1"]);
	}
}
