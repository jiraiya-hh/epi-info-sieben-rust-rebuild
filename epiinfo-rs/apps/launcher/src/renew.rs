//! Loads a new version and puts it in place of this one, when the person says
//! so. Only where Sieben itself chose the place: the Linux install script's
//! folder. Elsewhere the person unpacked it by hand and does so again.

use crate::news::{answer_of, shown, Version};
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::Duration;

const PUBLISHED: &str = concat!(env!("CARGO_PKG_REPOSITORY"), "/releases/download/");
/// More than any version so far; a wrong answer does not fill the disk.
const LIMIT: u64 = 1024 * 1024 * 1024;

/// A file of a release, as GitHub describes it.
#[derive(Debug, PartialEq)]
struct Package {
	url: String,
	size: u64,
	sha256: String,
}

/// Whether this program runs from the folder the install script fills.
pub fn possible() -> bool {
	let here = std::env::current_exe().ok();
	let installed = home().map(|home| home.join(".local/bin/epi-info"));
	cfg!(all(target_os = "linux", target_arch = "x86_64"))
		&& here.is_some()
		&& here == installed
}

fn home() -> Option<PathBuf> {
	std::env::var_os("HOME").map(PathBuf::from)
}

/// Load `version`, check it and install it. `percent` tells how far it is.
/// Nothing is replaced before the whole file has come and is the right one.
pub fn renew(version: Version, percent: &AtomicU64) -> Result<(), String> {
	let package = package_in(&answer_of(&format!("tags/v{}", shown(version)))?, version)?;
	let home = home().ok_or("no home folder")?;
	// beside the programs: when it fits here, it fits there
	let work = tempfile::Builder::new()
		.prefix("sieben-update-")
		.tempdir_in(home.join(".local"))
		.map_err(|e| e.to_string())?;
	let archive = work.path().join("sieben.tar.gz");
	load(&package, &archive, percent)?;
	install(&archive, work.path(), version)
}

fn package_in(answer: &str, version: Version) -> Result<Package, String> {
	let release: serde_json::Value = serde_json::from_str(answer).map_err(|e| e.to_string())?;
	let name = format!("EpiInfoSieben-{}-linux-x86_64.tar.gz", shown(version));
	let find = || {
		let files = release["assets"].as_array()?;
		let file = files.iter().find(|file| file["name"] == name.as_str())?;
		Some(Package {
			url: file["browser_download_url"].as_str()?.to_string(),
			size: file["size"].as_u64()?,
			sha256: file["digest"].as_str()?.strip_prefix("sha256:")?.to_string(),
		})
	};
	find().filter(|p| p.url.starts_with(PUBLISHED) && p.size <= LIMIT)
		.ok_or_else(|| "the new version has no package for this computer yet".into())
}

fn load(package: &Package, to: &Path, percent: &AtomicU64) -> Result<(), String> {
	let agent = ureq::AgentBuilder::new()
		.timeout_connect(Duration::from_secs(15))
		.timeout_read(Duration::from_secs(30))
		.build();
	let answer = agent
		.get(&package.url)
		.set("User-Agent", "EpiInfoSieben")
		.call()
		.map_err(|e| e.to_string())?;
	keep(&mut answer.into_reader(), package, to, percent)
}

/// Write what comes to `to`; an error when it is not exactly the package.
fn keep(
	from: &mut dyn Read,
	package: &Package,
	to: &Path,
	percent: &AtomicU64,
) -> Result<(), String> {
	use sha2::Digest;
	let mut file = std::fs::File::create(to).map_err(|e| e.to_string())?;
	let mut sum = sha2::Sha256::new();
	let mut part = vec![0; 256 * 1024];
	let mut come = 0;
	loop {
		let n = from.read(&mut part).map_err(|e| e.to_string())?;
		if n == 0 {
			break;
		}
		come += n as u64;
		if come > package.size {
			break;
		}
		sum.update(&part[..n]);
		file.write_all(&part[..n]).map_err(|e| e.to_string())?;
		percent.store(come * 100 / package.size.max(1), Ordering::Relaxed);
	}
	let sum: String = sum.finalize().iter().map(|byte| format!("{byte:02x}")).collect();
	if come != package.size || sum != package.sha256 {
		return Err("the file did not arrive whole".into());
	}
	Ok(())
}

/// Unpack and run the install script that came with the new version.
fn install(archive: &Path, work: &Path, version: Version) -> Result<(), String> {
	run(Command::new("tar").arg("-xzf").arg(archive).arg("-C").arg(work))?;
	let folder = work.join(format!("epiinfo-sieben-{}", shown(version)));
	run(Command::new("sh").arg(folder.join("install.sh")))
}

fn run(command: &mut Command) -> Result<(), String> {
	let done = command.output().map_err(|e| e.to_string())?;
	if done.status.success() {
		return Ok(());
	}
	let said = String::from_utf8_lossy(&done.stderr);
	Err(said.lines().last().unwrap_or("it stopped without a reason").to_string())
}

#[cfg(test)]
mod tests {
	use super::*;

	fn release(url: &str) -> String {
		format!(
			r#"{{"assets":[{{"name":"sieben-link.apk"}},{{"name":"EpiInfoSieben-9.8.7-linux-x86_64.tar.gz","size":3,"digest":"sha256:ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad","browser_download_url":"{url}"}}]}}"#
		)
	}

	#[test]
	fn only_a_package_from_our_own_page_is_taken() {
		let good = format!("{PUBLISHED}v9.8.7/x.tar.gz");
		assert_eq!(package_in(&release(&good), [9, 8, 7]).unwrap().size, 3);
		assert!(package_in(&release(&good), [9, 8, 8]).is_err());
		assert!(package_in(&release("https://example.org/x"), [9, 8, 7]).is_err());
		assert!(package_in(r#"{"message":"rate limit"}"#, [9, 8, 7]).is_err());
	}

	#[test]
	fn a_torn_or_changed_file_is_refused() {
		let dir = tempfile::tempdir().unwrap();
		let url = format!("{PUBLISHED}v9.8.7/x.tar.gz");
		let package = package_in(&release(&url), [9, 8, 7]).unwrap();
		let percent = AtomicU64::new(0);
		let try_with = |text: &str| {
			keep(&mut text.as_bytes(), &package, &dir.path().join("x"), &percent)
		};
		assert_eq!(try_with("abc"), Ok(()));
		assert_eq!(percent.load(Ordering::Relaxed), 100);
		for wrong in ["ab", "abd", "abcd", ""] {
			assert!(try_with(wrong).is_err(), "{wrong:?}");
		}
	}

	#[test]
	#[cfg(target_os = "linux")]
	fn the_install_script_of_the_package_is_run_and_its_error_is_said() {
		let dir = tempfile::tempdir().unwrap();
		let folder = dir.path().join("epiinfo-sieben-9.8.7");
		std::fs::create_dir(&folder).unwrap();
		let pack = |script: &str| {
			std::fs::write(folder.join("install.sh"), script).unwrap();
			let archive = dir.path().join("x.tar.gz");
			let mut tar = Command::new("tar");
			tar.arg("-czf").arg(&archive).arg("-C").arg(dir.path());
			run(tar.arg("epiinfo-sieben-9.8.7")).unwrap();
			let work = tempfile::tempdir().unwrap();
			install(&archive, work.path(), [9, 8, 7])
		};
		assert_eq!(pack("echo fine"), Ok(()));
		assert_eq!(pack("echo no room >&2; exit 1"), Err("no room".into()));
	}
}
