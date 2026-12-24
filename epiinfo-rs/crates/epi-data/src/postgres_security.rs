//! PostgreSQL address options and TLS policy.

use crate::DataError;
use percent_encoding::{percent_decode_str, utf8_percent_encode, NON_ALPHANUMERIC};
use postgres::config::{Host, SslMode};
use rustls::client::danger::{HandshakeSignatureValid, ServerCertVerified, ServerCertVerifier};
use rustls::crypto::{verify_tls12_signature, verify_tls13_signature, WebPkiSupportedAlgorithms};
use rustls::pki_types::{CertificateDer, ServerName, UnixTime};
use rustls::{ClientConfig, DigitallySignedStruct, RootCertStore, SignatureScheme};
use std::collections::HashMap;
use std::net::{IpAddr, ToSocketAddrs};
use std::sync::{LazyLock, Mutex, PoisonError};
use std::time::{Duration, Instant};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Mode {
	Disable,
	Tailscale,
	Require,
	VerifyFull,
}

impl Mode {
	fn value(self) -> &'static str {
		match self {
			Self::Disable => "disable",
			Self::Tailscale => "tailscale",
			Self::Require => "require",
			Self::VerifyFull => "verify-full",
		}
	}
}

pub struct Security {
	pub mode: Mode,
	pub local: bool,
	pub tailscale: bool,
	pub certificate: Option<String>,
}

fn query(address: &str) -> (&str, impl Iterator<Item = &str>) {
	let (base, options) = address.trim().split_once('?').unwrap_or((address.trim(), ""));
	(base, options.split('&').filter(|part| !part.is_empty()))
}

fn key(part: &str) -> String {
	percent_decode_str(part.split_once('=').map_or(part, |(key, _)| key))
		.decode_utf8_lossy()
		.into_owned()
}

fn with_query(base: &str, options: impl Iterator<Item = impl AsRef<str>>) -> String {
	let options = options.map(|part| part.as_ref().to_owned()).collect::<Vec<_>>();
	if options.is_empty() {
		base.to_owned()
	} else {
		format!("{base}?{}", options.join("&"))
	}
}

/// Remove both URI user-info passwords and libpq password query options.
pub fn saved_address(address: &str) -> String {
	if !crate::db::is_url(address) {
		return address.to_owned();
	}
	let (base, options) = query(address);
	let mut base = base.to_owned();
	if let Some((scheme, rest)) = base.split_once("://") {
		let end = rest.find('/').unwrap_or(rest.len());
		if let Some((info, host)) = rest[..end].rsplit_once('@') {
			if let Some((user, _)) = info.split_once(':') {
				base = format!("{scheme}://{user}@{host}{}", &rest[end..]);
			}
		}
	}
	with_query(&base, options.filter(|part| key(part) != "password"))
}

/// Format an address for persistence, recording the effective security mode.
/// One whose security cannot be read is kept as written: opening it says why.
pub fn stored_address(address: &str) -> String {
	let address = saved_address(address);
	if crate::db::is_url(&address) {
		if let Ok(options) = security(&address) {
			return address_with_security(
				&address,
				options.mode,
				options.certificate.as_deref(),
			);
		}
	}
	address
}

/// Read a password for the current connection without keeping it in the address.
pub fn uri_password(address: &str) -> Option<String> {
	let (config, _) = parse_with(address, |_| Vec::new()).ok()?;
	config.get_password().map(|bytes| String::from_utf8_lossy(bytes).into_owned())
}

pub fn address_with_security(address: &str, mode: Mode, certificate: Option<&str>) -> String {
	let (base, options) = query(address);
	let mode_option = format!("sslmode={}", mode.value());
	let certificate_option = certificate
		.filter(|path| !path.is_empty())
		.map(|path| format!("sslrootcert={}", utf8_percent_encode(path, NON_ALPHANUMERIC)));
	with_query(
		base,
		options.filter(|part| !matches!(key(part).as_str(), "sslmode" | "sslrootcert"))
			.chain(std::iter::once(mode_option.as_str()))
			.chain(certificate_option.as_deref()),
	)
}

fn sql(message: impl Into<String>) -> DataError {
	DataError::Sql(message.into())
}

/// Read an address into the driver's settings and the security to use. Without
/// `sslmode` that is no encryption on this computer or over Tailscale, and
/// encryption for any other server. `resolve` looks up host names.
fn parse_with(
	address: &str,
	resolve: impl FnMut(&str) -> Vec<IpAddr>,
) -> Result<(postgres::Config, Security), DataError> {
	let mut mode = None;
	let mut certificate = None;
	let (base, options) = query(address);
	let mut connection_options = Vec::new();
	for part in options {
		let value = part.split_once('=').map_or("", |(_, value)| value);
		match key(part).as_str() {
			"sslmode" => {
				mode = Some(match percent_decode_str(value).decode_utf8_lossy().as_ref() {
					"disable" => Mode::Disable,
					"tailscale" => Mode::Tailscale,
					"require" => Mode::Require,
					"verify-full" => Mode::VerifyFull,
					_ => return Err(sql("Choose disable, require, verify-full, or tailscale for sslmode.")),
				});
			}
			"sslrootcert" => {
				certificate = Some(percent_decode_str(value)
					.decode_utf8_lossy()
					.into_owned())
				.filter(|path| !path.is_empty());
			}
			_ => connection_options.push(part),
		}
	}
	let mut cfg: postgres::Config = with_query(base, connection_options.into_iter())
		.parse()
		.map_err(|_| sql("Check the PostgreSQL address, database name, and port."))?;
	let local = cfg.get_hosts().iter().all(|host| match host {
		Host::Tcp(name) => name.eq_ignore_ascii_case("localhost") || is_local_ip(name),
		#[cfg(unix)]
		Host::Unix(_) => true,
	}) && cfg.get_hostaddrs().iter().all(|addr| is_local_ip(&addr.to_string()));
	let validated = if local { None } else { tailnet_hosts(&cfg, resolve) };
	let tailscale = validated.is_some();
	let default = if local {
		Mode::Disable
	} else if tailscale {
		Mode::Tailscale
	} else {
		Mode::Require
	};
	let mut mode = mode.unwrap_or(default);
	if mode == Mode::Tailscale {
		if let Some(pinned) = validated {
			// The driver must connect to the addresses we checked, even if
			// DNS changes between this check and opening the connection.
			for ip in pinned {
				cfg.hostaddr(ip);
			}
		} else if cfg.get_hosts().iter().any(|host| matches!(host, Host::Tcp(name) if name.parse::<IpAddr>().is_err() && !name.eq_ignore_ascii_case("localhost"))) {
			mode = Mode::Require;
		} else {
			return Err(sql("Use Tailscale security with a Tailscale IP address."));
		}
	}
	let ssl = match mode {
		Mode::Disable | Mode::Tailscale => SslMode::Disable,
		Mode::Require | Mode::VerifyFull => SslMode::Require,
	};
	cfg.ssl_mode(ssl);
	Ok((cfg, Security { mode, local, tailscale, certificate }))
}

fn tailnet_hosts(
	cfg: &postgres::Config,
	mut resolve: impl FnMut(&str) -> Vec<IpAddr>,
) -> Option<Vec<IpAddr>> {
	let overrides = cfg.get_hostaddrs();
	if (cfg.get_hosts().is_empty() && overrides.is_empty())
		|| !overrides.iter().copied().all(is_tailscale_ip)
	{
		return None;
	}
	let pinned: Option<Vec<_>> = cfg
		.get_hosts()
		.iter()
		.map(|host| match host {
			Host::Tcp(name) => {
				let addresses =
					name.parse().map_or_else(|_| resolve(name), |ip| vec![ip]);
				let first = addresses.first().copied()?;
				addresses.into_iter().all(is_tailscale_ip).then_some(first)
			}
			#[cfg(unix)]
			Host::Unix(_) => None,
		})
		.collect();
	pinned.map(|addresses| if overrides.is_empty() { addresses } else { Vec::new() })
}

fn resolve_host(name: &str) -> Vec<IpAddr> {
	(name, 5432)
		.to_socket_addrs()
		.map(|addresses| addresses.map(|address| address.ip()).collect())
		.unwrap_or_default()
}

type HostLookups = HashMap<String, (Instant, Vec<IpAddr>)>;

// Address controls redraw often. The connection itself uses a fresh lookup.
fn cached_host(name: &str) -> Vec<IpAddr> {
	static LOOKUPS: LazyLock<Mutex<HostLookups>> = LazyLock::new(Default::default);
	// a lookup that stopped half-way leaves the cache usable
	let cache = || LOOKUPS.lock().unwrap_or_else(PoisonError::into_inner);
	{
		let mut known = cache();
		known.retain(|_, (at, _)| at.elapsed() < Duration::from_secs(15));
		if let Some((_, addresses)) = known.get(name) {
			return addresses.clone();
		}
	}
	let addresses = resolve_host(name);
	cache().insert(name.to_owned(), (Instant::now(), addresses.clone()));
	addresses
}

pub fn is_tailscale_ip(address: IpAddr) -> bool {
	match address {
		IpAddr::V4(address) => matches!(address.octets(), [100, 64..=127, _, _]),
		IpAddr::V6(address) => address.segments().starts_with(&[0xfd7a, 0x115c, 0xa1e0]),
	}
}

fn is_local_ip(host: &str) -> bool {
	matches!(host, "127.0.0.1" | "::1")
}

pub fn security(address: &str) -> Result<Security, DataError> {
	parse_with(address, cached_host).map(|(_, security)| security)
}

pub(crate) fn connect(address: &str) -> Result<postgres::Client, DataError> {
	let (mut cfg, security) = parse_with(address, resolve_host)?;
	if cfg.get_hosts().is_empty() && cfg.get_hostaddrs().is_empty() {
		#[cfg(unix)]
		for dir in ["/var/run/postgresql", "/tmp"] {
			if std::path::Path::new(dir).exists() {
				cfg.host_path(dir);
			}
		}
		cfg.host("localhost");
	}
	if cfg.get_user().is_none() {
		if let Some(user) =
			std::env::var_os("USER").or_else(|| std::env::var_os("USERNAME"))
		{
			cfg.user(&user.to_string_lossy());
		}
	}
	if cfg.get_password().is_none() {
		if let Some(password) = std::env::var_os("PGPASSWORD") {
			cfg.password(password.to_string_lossy().as_bytes());
		}
	}
	cfg.connect_timeout(std::time::Duration::from_secs(10));
	cfg.application_name("Epi Info Sieben");
	let result = match security.mode {
		Mode::Disable | Mode::Tailscale => cfg.connect(postgres::NoTls),
		_ => cfg.connect(tokio_postgres_rustls::MakeRustlsConnect::new(tls_config(
			&security,
		)?)),
	};
	result.map_err(|error| connection_error(&cfg, &error))
}

/// What went wrong with a connection, in words that say what to change.
fn connection_error(cfg: &postgres::Config, error: &postgres::Error) -> DataError {
	if let Some(problem) = error.as_db_error() {
		// pg_hba "hostnossl ... reject" also answers 28000; its message ends "no encryption".
		if problem.code().code().starts_with("28")
			&& problem.message().contains("no encryption")
		{
			return sql("The server accepts only encrypted connections. Under Security, choose Encrypted (recommended).");
		}
		if problem.code().code().starts_with("28") {
			return DataError::ServerSignIn;
		}
		if problem.code().code() == "3D000" {
			return sql(
				"The server could not find that database. Check the database name.",
			);
		}
		return if matches!(problem.code().code(), "57P01" | "57P02" | "57P03") {
			DataError::ServerNotReachable
		} else {
			sql(problem.message())
		};
	}
	let mut source = std::error::Error::source(error);
	while let Some(cause) = source {
		let message = cause.to_string();
		if message == "password missing" {
			return DataError::ServerSignIn;
		}
		if message == "server does not support TLS" {
			return sql("The server does not accept encrypted connections. Ask its manager to turn on SSL, or under Security choose Not encrypted, only on a trusted local network.");
		}
		if is_certificate_error(cause) {
			let hosts = cfg
				.get_hosts()
				.iter()
				.filter_map(|host| match host {
					Host::Tcp(name) => Some(name.as_str()),
					#[cfg(unix)]
					Host::Unix(_) => None,
				})
				.collect::<Vec<_>>();
			return sql(format!("Could not check the server certificate for {}. Check the server name and certificate file.", hosts.join(", ")));
		}
		source = cause.source();
	}
	DataError::ServerNotReachable
}

fn is_certificate_error(cause: &(dyn std::error::Error + 'static)) -> bool {
	let cause = cause
		.downcast_ref::<std::io::Error>()
		.and_then(std::io::Error::get_ref)
		.map_or(cause, |inner| inner);
	matches!(
		cause.downcast_ref::<rustls::Error>(),
		Some(rustls::Error::InvalidCertificate(_) | rustls::Error::NoCertificatesPresented)
	)
}

fn tls_config(security: &Security) -> Result<ClientConfig, DataError> {
	let provider = rustls::crypto::ring::default_provider();
	let algorithms = provider.signature_verification_algorithms;
	let builder = ClientConfig::builder_with_provider(std::sync::Arc::new(provider))
		.with_safe_default_protocol_versions()
		.map_err(|_| sql("Could not set up an encrypted connection."))?;
	if security.mode == Mode::Require {
		return Ok(builder
			.dangerous()
			.with_custom_certificate_verifier(std::sync::Arc::new(EncryptionOnly(
				algorithms,
			)))
			.with_no_client_auth());
	}
	let mut roots = RootCertStore::empty();
	if let Some(path) = &security.certificate {
		use rustls::pki_types::pem::PemObject as _;
		let certificates = CertificateDer::pem_file_iter(path).map_err(|_| {
			sql("Could not read the certificate file. Choose a readable PEM file.")
		})?;
		for cert in certificates {
			roots.add(cert.map_err(|_| {
				sql("The certificate file is not a valid PEM file.")
			})?)
			.map_err(|_| {
				sql("The certificate file contains an invalid certificate.")
			})?;
		}
		if roots.is_empty() {
			return Err(sql("The certificate file contains no certificates."));
		}
	} else {
		roots.extend(webpki_roots::TLS_SERVER_ROOTS.iter().cloned());
	}
	Ok(builder.with_root_certificates(roots).with_no_client_auth())
}

/// Like libpq's require mode, encrypt without authenticating the server name
/// or its certificate chain. Rustls still verifies the handshake signature.
#[derive(Debug)]
struct EncryptionOnly(WebPkiSupportedAlgorithms);

impl ServerCertVerifier for EncryptionOnly {
	fn verify_server_cert(
		&self,
		_end_entity: &CertificateDer<'_>,
		_intermediates: &[CertificateDer<'_>],
		_server_name: &ServerName<'_>,
		_ocsp_response: &[u8],
		_now: UnixTime,
	) -> Result<ServerCertVerified, rustls::Error> {
		Ok(ServerCertVerified::assertion())
	}

	fn verify_tls12_signature(
		&self,
		message: &[u8],
		cert: &CertificateDer<'_>,
		signature: &DigitallySignedStruct,
	) -> Result<HandshakeSignatureValid, rustls::Error> {
		verify_tls12_signature(message, cert, signature, &self.0)
	}

	fn verify_tls13_signature(
		&self,
		message: &[u8],
		cert: &CertificateDer<'_>,
		signature: &DigitallySignedStruct,
	) -> Result<HandshakeSignatureValid, rustls::Error> {
		verify_tls13_signature(message, cert, signature, &self.0)
	}

	fn supported_verify_schemes(&self) -> Vec<SignatureScheme> {
		self.0.supported_schemes()
	}
}

#[cfg(test)]
mod tests {
	use super::*;

	fn parse(address: &str) -> Result<(postgres::Config, Security), DataError> {
		parse_with(address, |_| Vec::new())
	}

	#[test]
	fn recognizes_certificate_failure_from_bridge() {
		let error = std::io::Error::new(
			std::io::ErrorKind::InvalidData,
			rustls::Error::InvalidCertificate(rustls::CertificateError::UnknownIssuer),
		);
		assert!(is_certificate_error(&error));
	}

	#[test]
	fn modes_and_defaults() {
		for (host, expected) in [
			("", Mode::Disable),
			("localhost", Mode::Disable),
			("127.0.0.1", Mode::Disable),
			("[::1]", Mode::Disable),
			("clinic.example", Mode::Require),
			("localhost,clinic.example", Mode::Require),
		] {
			let (cfg, security) =
				parse(&format!("postgresql://{host}/survey")).unwrap();
			assert_eq!(security.mode, expected);
			assert_eq!(
				cfg.get_ssl_mode(),
				if expected == Mode::Disable {
					SslMode::Disable
				} else {
					SslMode::Require
				}
			);
		}
		#[cfg(unix)]
		assert_eq!(security("postgresql://%2Ftmp/survey").unwrap().mode, Mode::Disable);
		assert_eq!(
			security("postgresql:///survey?hostaddr=192.0.2.1").unwrap().mode,
			Mode::Require
		);
		for mode in [Mode::Disable, Mode::Require, Mode::VerifyFull] {
			let (cfg, security) = parse(&address_with_security(
				"postgresql://localhost/survey",
				mode,
				None,
			))
			.unwrap();
			assert_eq!(security.mode, mode);
			if mode != Mode::Disable {
				assert_eq!(cfg.get_ssl_mode(), SslMode::Require);
				assert!(tls_config(&security).is_ok());
			}
		}
		assert!(parse("postgresql://clinic.example/survey?sslmode=prefer").is_err());
	}

	#[test]
	fn defaults_to_tailscale_only_inside_its_address_ranges() {
		for (host, expected) in [
			("100.63.255.255", Mode::Require),
			("100.64.0.0", Mode::Tailscale),
			("100.127.255.255", Mode::Tailscale),
			("100.128.0.0", Mode::Require),
			("[fd7a:115c:a1df:ffff:ffff:ffff:ffff:ffff]", Mode::Require),
			("[fd7a:115c:a1e0::]", Mode::Tailscale),
			("[fd7a:115c:a1e0:ffff:ffff:ffff:ffff:ffff]", Mode::Tailscale),
			("[fd7a:115c:a1e1::]", Mode::Require),
			("100.64.0.1,10.0.0.2", Mode::Require),
			("100.64.0.1,100.127.0.2", Mode::Tailscale),
		] {
			let address = format!("postgresql://{host}/survey");
			let (cfg, choice) = parse(&address).unwrap();
			assert_eq!(choice.mode, expected, "{host}");
			assert_eq!(
				cfg.get_ssl_mode() == SslMode::Disable,
				expected == Mode::Tailscale
			);
			assert_eq!(security(&stored_address(&address)).unwrap().mode, expected);
		}
		assert!(security(
			"postgresql://100.64.0.1/survey?hostaddr=10.0.0.2&sslmode=tailscale"
		)
		.is_err());
		let tls = security("postgresql://100.64.0.1/survey?sslmode=verify-full").unwrap();
		assert!(tls.tailscale);
		assert_eq!(tls.mode, Mode::VerifyFull);
	}

	#[test]
	fn checks_every_dns_answer_and_pins_the_validated_address() {
		let address = "postgresql://base.example-tailnet.ts.net/survey";
		for (answers, expected) in [
			(vec!["100.64.1.10", "fd7a:115c:a1e0::1"], Mode::Tailscale),
			(vec!["100.64.1.10", "192.0.2.1"], Mode::Require),
			(vec!["192.0.2.1"], Mode::Require),
			(vec![], Mode::Require),
		] {
			let (cfg, choice) = parse_with(address, |name| {
				assert_eq!(name, "base.example-tailnet.ts.net");
				answers.iter().map(|ip| ip.parse().unwrap()).collect()
			})
			.unwrap();
			assert_eq!(choice.mode, expected);
			if expected == Mode::Tailscale {
				assert_eq!(
					cfg.get_hostaddrs(),
					&["100.64.1.10".parse::<IpAddr>().unwrap()]
				);
			} else {
				assert!(cfg.get_hostaddrs().is_empty());
			}
		}
		let (_, fallback) = parse(&format!("{address}?sslmode=tailscale")).unwrap();
		assert_eq!(fallback.mode, Mode::Require);
	}

	#[test]
	fn address_options_round_trip_without_saved_password() {
		let url = "postgresql://staff:secret@clinic.example/survey?%70assword=secret&port=5432";
		let address = address_with_security(
			&saved_address(url),
			Mode::VerifyFull,
			Some("/tmp/a & b.pem"),
		);
		assert_eq!(address, "postgresql://staff@clinic.example/survey?port=5432&sslmode=verify-full&sslrootcert=%2Ftmp%2Fa%20%26%20b%2Epem");
		let (cfg, security) = parse(&address).unwrap();
		assert!(cfg.get_password().is_none());
		assert_eq!(security.certificate.as_deref(), Some("/tmp/a & b.pem"));
	}
}
