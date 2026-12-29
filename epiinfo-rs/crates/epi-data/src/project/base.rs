//! Provision a project database on the PostgreSQL server on this computer.

mod interfaces;

use super::{q, Project};
use crate::db::Db;
use crate::postgres_security::{is_tailscale_ip, stored_address};
use crate::{vals, DataError};
use percent_encoding::{utf8_percent_encode, AsciiSet, NON_ALPHANUMERIC};
use std::net::IpAddr;
use std::path::Path;

pub struct BaseSetup<'a> {
	pub host: &'a str,
	pub port: &'a str,
	pub database: &'a str,
	/// The project to share: its forms and records are copied to the server.
	pub project: &'a Project,
	pub admin: &'a str,
	pub admin_password: &'a str,
	pub clinic: &'a str,
	pub clinic_password: &'a str,
}

pub struct BaseAddress {
	/// The address of the chosen way.
	pub address: String,
	/// Empty when this computer is on no network.
	pub ways: Vec<Way>,
	pub chosen: usize,
	pub already_set_up: bool,
	pub loopback_only: bool,
}

/// One way for others to reach the base.
pub struct Way {
	pub address: String,
	pub tailscale: bool,
	pub needs_tls: bool,
	/// The line of pg_hba.conf that lets the others in this way.
	pub access: String,
}

impl BaseAddress {
	pub fn choose(&mut self, way: usize) {
		if let Some(chosen) = self.ways.get(way) {
			self.address.clone_from(&chosen.address);
			self.chosen = way;
		}
	}

	pub fn way(&self) -> Option<&Way> {
		self.ways.get(self.chosen)
	}
}

/// `samenet` is every address on the server's own network. A Tailscale
/// address is a network of one, so its whole range is written out.
fn access_line(database: &str, login: &str, tailscale: bool) -> String {
	let (kind, from) =
		if tailscale { ("host", "100.64.0.0/10") } else { ("hostssl", "samenet") };
	format!("{kind} {} {} {from} scram-sha-256", q(database), q(login))
}

/// This computer's IPv4 addresses that others can reach, the one it uses
/// to reach other networks first.
pub fn local_addresses() -> Vec<IpAddr> {
	interfaces::reachable_ipv4()
}

pub fn is_local_host(host: &str) -> bool {
	let host = host.trim().trim_matches(['[', ']']);
	host.is_empty()
		|| host.eq_ignore_ascii_case("localhost")
		|| host.parse::<IpAddr>().is_ok_and(|ip| ip.is_loopback())
}

impl BaseSetup<'_> {
	pub fn run(&self) -> Result<BaseAddress, DataError> {
		self.validate()?;
		let host = self.host.trim().trim_matches(['[', ']']);
		let host = if host.is_empty() || host.eq_ignore_ascii_case("localhost") {
			"127.0.0.1"
		} else {
			host
		};
		let port = if self.port.trim().is_empty() {
			5432
		} else {
			self.port.trim().parse::<u16>().ok().filter(|p| *p != 0).ok_or_else(
				|| format_error("Enter a PostgreSQL port between 1 and 65535."),
			)?
		};
		let maintenance = self.admin_address(host, port, "postgres");
		let admin = Db::postgres(&maintenance)?;
		// CREATE DATABASE runs outside a transaction. Serialize setup attempts
		// for this database while the maintenance connection is open.
		admin.rows(
			"SELECT pg_advisory_lock(hashtext(?1)::bigint)::text",
			&vals![format!("Sieben base {}", self.database)],
		)?;
		let project_url = self.admin_address(host, port, self.database);
		let exists = admin
			.row("SELECT 1 FROM pg_database WHERE datname = ?1", &vals![self.database])?
			.is_some();
		if exists {
			let db = Db::postgres(&project_url)?;
			if clinic_role(&db)?.as_deref() != Some(self.clinic) {
				return Err(format_error("This database already exists. Use a new database name, or the login for others already set up for this base."));
			}
		} else {
			self.create_project(&admin, &project_url)?;
		}
		base_address(&admin, self.database, self.clinic, port, exists)
	}

	fn validate(&self) -> Result<(), DataError> {
		if !is_local_host(self.host) {
			return Err(format_error(
				"Set up the base on the computer where PostgreSQL runs.",
			));
		}
		if [self.database, self.admin, self.clinic].iter().any(|name| {
			name.trim().is_empty() || name.len() > 63 || name.contains('\0')
		}) {
			return Err(format_error("Enter a database name, an administrator name and a login for others of up to 63 bytes each."));
		}
		if self.clinic_password.is_empty() || self.clinic_password.contains('\0') {
			return Err(format_error("Enter a password for others."));
		}
		if self.project.is_shared() || self.project.offline_source()?.is_some() {
			return Err(format_error(
				"Share the base's own project file, not someone's copy.",
			));
		}
		if self.project.form_names()?.is_empty() {
			return Err(format_error("Make a form first."));
		}
		Ok(())
	}

	fn admin_address(&self, host: &str, port: u16, database: &str) -> String {
		let url = address(host, port, self.admin, database);
		let password = escaped(self.admin_password);
		format!("{url}?sslmode=disable&options=-csearch_path%3Dpublic&password={password}")
	}

	fn create_project(&self, admin: &Db, url: &str) -> Result<(), DataError> {
		if admin.row("SELECT 1 FROM pg_roles WHERE rolname = ?1", &vals![self.clinic])?
			.is_some()
		{
			return Err(format_error(
				"That PostgreSQL login already exists. Choose a new login for others.",
			));
		}
		let database = q(self.database);
		admin.pg_batch(&format!("CREATE DATABASE {database} TEMPLATE template0"))?;
		let created = Project::create_with(Path::new(url), self.database, |project| {
			self.install_role(project)
		});
		if let Err(error) = created {
			admin.pg_batch(&format!("DROP DATABASE {database} WITH (FORCE)"))?;
			return Err(error);
		}
		Ok(())
	}

	fn install_role(&self, project: &mut Project) -> Result<(), DataError> {
		let role = q(self.clinic);
		let database = q(self.database);
		let password = project
			.db
			.value("SELECT quote_literal(?1::text)", &vals![self.clinic_password])?
			.text()
			.ok_or_else(|| format_error("Enter a password for others."))?;
		project.db.pg_batch(&format!("SET LOCAL password_encryption = 'scram-sha-256';
			CREATE ROLE {role} LOGIN NOSUPERUSER NOCREATEDB NOCREATEROLE NOREPLICATION NOBYPASSRLS PASSWORD {password}"))?;
		project.db.exec(
			"INSERT INTO SiebenSettings (Name, Value) VALUES ('ClinicRole', ?1)",
			&vals![self.clinic],
		)?;
		project.db.pg_batch(&format!("REVOKE ALL ON DATABASE {database} FROM PUBLIC;
			GRANT CONNECT ON DATABASE {database} TO {role};
			REVOKE CREATE ON SCHEMA public FROM PUBLIC;
			GRANT USAGE ON SCHEMA public TO {role};
			GRANT SELECT ON ALL TABLES IN SCHEMA public TO {role};
			ALTER DEFAULT PRIVILEGES IN SCHEMA public GRANT SELECT ON TABLES TO {role};
			GRANT INSERT, UPDATE, DELETE ON SiebenConflicts TO {role};"))?;
		// the transaction is create_with's: all of the project comes, or none
		merge_for_base(project, self.project)
	}
}

fn merge_for_base(project: &Project, source: &Project) -> Result<(), DataError> {
	let report = project.merge_all(source, true)?;
	let mut lost = report.forms_left_out;
	for form in report.forms {
		lost.extend(form
			.fields_left_out
			.into_iter()
			.chain(form.clashes)
			.map(|name| format!("{}.{}", form.form, name)));
	}
	if !lost.is_empty() {
		return Err(DataError::BaseWouldLeaveOut(lost.join(", ")));
	}
	Ok(())
}

fn format_error(description: &str) -> DataError {
	DataError::Format(description.into())
}

fn clinic_role(db: &Db) -> Result<Option<String>, DataError> {
	if !db.is_pg() || !db.has_table("SiebenSettings")? {
		return Ok(None);
	}
	Ok(db.value("SELECT Value FROM SiebenSettings WHERE Name = 'ClinicRole'", &[])?.text())
}

impl Project {
	/// The address clinics use for this shared project; None when it was not
	/// set up as a base.
	pub fn clinic_address(&self) -> Result<Option<BaseAddress>, DataError> {
		let Some(clinic) = clinic_role(&self.db)? else { return Ok(None) };
		let database = self.db.value("SELECT current_database()::text", &[])?;
		let port = self.db.value("SHOW port", &[])?.text().and_then(|p| p.parse().ok());
		base_address(
			&self.db,
			&database.text().unwrap_or_default(),
			&clinic,
			port.unwrap_or(5432),
			true,
		)
		.map(Some)
	}

	/// Sign in as the clinics do, so a mistyped password is found at the base
	/// and not at every clinic.
	pub fn check_clinic_password(&self, password: &str) -> Result<(), DataError> {
		let Some(clinic) = self.clinic_address()? else { return Ok(()) };
		let own = config(&self.path.to_string_lossy())?;
		let Some(postgres::config::Host::Tcp(host)) = own.get_hosts().first() else {
			return Ok(());
		};
		if !is_local_host(host) {
			return Ok(());
		}
		// "localhost" may mean two places with two rules; clinics come here
		let host = if host.eq_ignore_ascii_case("localhost") { "127.0.0.1" } else { host };
		let clinic = config(&clinic.address)?;
		let url = address(
			host,
			own.get_ports().first().copied().unwrap_or(5432),
			clinic.get_user().unwrap_or_default(),
			clinic.get_dbname().unwrap_or_default(),
		);
		let password = escaped(password);
		Db::postgres(&format!("{url}?sslmode=disable&password={password}")).map(drop)
	}

	pub(super) fn grant_clinic_record_access(
		&self,
		table: &str,
		main: bool,
	) -> Result<(), DataError> {
		let Some(role) = clinic_role(&self.db)? else { return Ok(()) };
		let role = q(&role);
		let table = q(table);
		self.db.pg_batch(&format!("GRANT INSERT, UPDATE ON {table} TO {role}"))?;
		if main {
			self.grant_clinic_sequence(&table, &role)?;
		}
		Ok(())
	}

	/// Let the clinics replace rows of a grid. They cannot change one in place.
	pub(super) fn grant_clinic_grid_access(&self, table: &str) -> Result<(), DataError> {
		let Some(role) = clinic_role(&self.db)? else { return Ok(()) };
		let (table, role) = (q(table), q(&role));
		self.db.pg_batch(&format!("GRANT INSERT, DELETE ON {table} TO {role}"))?;
		self.grant_clinic_sequence(&table, &role)
	}

	fn grant_clinic_sequence(&self, table: &str, role: &str) -> Result<(), DataError> {
		let sequence = self
			.db
			.value("SELECT pg_get_serial_sequence(?1, 'uniquekey')", &vals![table])?;
		if let Some(sequence) = sequence.text() {
			self.db.pg_batch(&format!(
				"GRANT USAGE, SELECT ON SEQUENCE {sequence} TO {role}"
			))?;
		}
		Ok(())
	}
}

/// The parts of a server address, without its options.
fn config(address: &str) -> Result<postgres::Config, DataError> {
	let plain = address.split('?').next().unwrap_or_default();
	plain.parse().map_err(|e: postgres::Error| format_error(&e.to_string()))
}

fn escaped(value: &str) -> String {
	const SIGNS: &AsciiSet = &NON_ALPHANUMERIC.remove(b'_').remove(b'-');
	utf8_percent_encode(value, SIGNS).to_string()
}

fn address(host: &str, port: u16, user: &str, database: &str) -> String {
	let host = if host.contains(':') { format!("[{host}]") } else { host.to_owned() };
	format!("postgresql://{}@{host}:{port}/{}", escaped(user), escaped(database))
}

fn base_address(
	admin: &Db,
	database: &str,
	clinic: &str,
	port: u16,
	already_set_up: bool,
) -> Result<BaseAddress, DataError> {
	let listening = admin.value("SHOW listen_addresses", &[])?.text().unwrap_or_default();
	let ssl = admin.value("SHOW ssl", &[])?.text().as_deref() == Some("on");
	let at = |host: &str| stored_address(&address(host, port, clinic, database));
	let ways: Vec<_> = interfaces::ways()
		.into_iter()
		.map(|ip| {
			let tailscale = is_tailscale_ip(ip);
			Way {
				address: at(&ip.to_string()),
				tailscale,
				needs_tls: !tailscale && !ssl,
				access: access_line(database, clinic, tailscale),
			}
		})
		.collect();
	Ok(BaseAddress {
		address: ways.first().map_or_else(|| at("127.0.0.1"), |way| way.address.clone()),
		ways,
		chosen: 0,
		already_set_up,
		loopback_only: listening.split(',').all(is_local_host),
	})
}

#[cfg(test)]
mod tests;
