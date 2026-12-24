use crate::postgres_security::is_tailscale_ip;
use std::net::{IpAddr, Ipv4Addr, Ipv6Addr};

pub(super) fn network_address() -> Option<IpAddr> {
	let addresses = interface_addresses();
	addresses
		.into_iter()
		.filter(|ip| !ip.is_loopback() && !ip.is_unspecified() && !ip.is_multicast())
		.filter(|ip| match ip {
			IpAddr::V4(ip) => !ip.is_link_local(),
			IpAddr::V6(ip) => !ip.is_unicast_link_local(),
		})
		.min_by_key(|&ip| (!is_tailscale_ip(ip), ip.is_ipv6()))
}

#[cfg(unix)]
fn interface_addresses() -> Vec<IpAddr> {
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
			match i32::from(addr.sa_family) {
				libc::AF_INET => {
					let addr = &*interface.ifa_addr.cast::<libc::sockaddr_in>();
					addresses.push(Ipv4Addr::from(
						addr.sin_addr.s_addr.to_ne_bytes(),
					)
					.into());
				}
				libc::AF_INET6 => {
					let addr =
						&*interface.ifa_addr.cast::<libc::sockaddr_in6>();
					addresses
						.push(Ipv6Addr::from(addr.sin6_addr.s6_addr)
							.into());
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
fn interface_addresses() -> Vec<IpAddr> {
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
				let mut unicast = interface.FirstUnicastAddress;
				while let Some(node) = unicast.as_ref() {
					unicast = node.Next;
					let socket = node.Address.lpSockaddr;
					let Some(addr) = socket.as_ref() else { continue };
					match addr.sa_family {
						AF_INET => {
							let addr = &*socket.cast::<SOCKADDR_IN>();
							addresses.push(Ipv4Addr::from(
								addr.sin_addr
									.S_un
									.S_addr
									.to_ne_bytes(),
							)
							.into());
						}
						AF_INET6 => {
							let addr = &*socket.cast::<SOCKADDR_IN6>();
							addresses.push(Ipv6Addr::from(
								addr.sin6_addr.u.Byte,
							)
							.into());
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
