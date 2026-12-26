//! The line between two computers (iroh). Every question has a stream of its
//! own: the word that lets it in, the question, and back comes the answer.

use super::key::{read_pass, Invitation, PASS};
use crate::phone::far::Reach;
use epi_data::project::offline::{refusal, Arrived};
use epi_data::project::Project;
use epi_data::DataError;
use iroh::endpoint::{Connection, RecvStream, SendStream};
use iroh::Endpoint;
use std::path::{Path, PathBuf};
use std::sync::mpsc::Sender;
use std::sync::{Arc, PoisonError, RwLock};
use std::time::Duration;
use tokio::time::timeout;

/// What both ends must speak.
pub const LINE: &[u8] = b"sieben/computers/1";
/// How long another computer looks for the base.
const PATIENCE: Duration = Duration::from_secs(20);
/// For one question and its answer on a slow network. A line that breaks is
/// noticed much sooner.
const SLOW: Duration = Duration::from_secs(15 * 60);
/// The largest question or answer.
const LIMIT: usize = 200 * 1024 * 1024;

pub const OLD_KEY: &str = "This key does not open a project at the base now. The base may have stopped receiving for it, or made a new key: ask there.";

/// One project at the base: the word that lets others in, and who is told.
#[derive(Clone)]
pub struct Door {
	pub project: PathBuf,
	pub pass: [u8; PASS],
	pub tell: Sender<(PathBuf, Arrived)>,
	pub wake: Arc<dyn Fn() + Send + Sync>,
}

/// Without the word: this may end up in a log.
impl std::fmt::Debug for Door {
	fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
		write!(f, "Door({})", self.project.display())
	}
}

/// The projects others can reach now. The word they bring picks the one; they
/// learn nothing about the rest.
#[derive(Clone, Debug, Default)]
pub struct Doors(Arc<RwLock<Vec<Door>>>);

impl Doors {
	/// Open a project's door; an older one of the same project is replaced.
	pub fn open(&self, door: Door) {
		self.change(|doors| {
			doors.retain(|d| d.project != door.project);
			doors.push(door);
		});
	}

	/// Close the doors of all other projects.
	pub fn keep(&self, mut wanted: impl FnMut(&Path) -> bool) {
		self.change(|doors| doors.retain(|d| wanted(&d.project)));
	}

	fn change(&self, change: impl FnOnce(&mut Vec<Door>)) {
		change(&mut self.0.write().unwrap_or_else(PoisonError::into_inner));
	}

	fn find(&self, pass: &[u8; PASS]) -> Option<Door> {
		let doors = self.0.read().unwrap_or_else(PoisonError::into_inner);
		doors.iter().find(|door| door.knows(pass)).cloned()
	}

	/// One question of another computer.
	pub async fn admit(self, send: SendStream, mut recv: RecvStream) {
		let mut pass = [0; PASS];
		if !matches!(timeout(PATIENCE, recv.read_exact(&mut pass)).await, Ok(Ok(()))) {
			return;
		}
		let answer = if self.find(&pass).is_some() {
			let Ok(Ok(question)) = timeout(SLOW, recv.read_to_end(LIMIT)).await else {
				return;
			};
			let answering = tokio::task::spawn_blocking(move || {
				// it may have been stopped while a long question came in
				let door = self.find(&pass);
				door.map_or_else(|| refusal(OLD_KEY), |d| d.answer(&question))
			});
			let Ok(answer) = answering.await else { return };
			answer
		} else {
			// what else it has to say is not read
			recv.stop(0u32.into()).unwrap_or_default();
			refusal(OLD_KEY)
		};
		say(send, &answer).await;
	}
}

async fn say(mut send: SendStream, answer: &[u8]) {
	if send.write_all(answer).await.is_err() || send.finish().is_err() {
		eprintln!("A computer left before its answer");
	}
}

impl Door {
	/// The time this takes says nothing about how much was right.
	fn knows(&self, pass: &[u8; PASS]) -> bool {
		self.pass.iter().zip(pass).fold(0, |sum, (a, b)| sum | (a ^ b)) == 0
	}

	fn answer(&self, question: &[u8]) -> Vec<u8> {
		let project = match Project::open(&self.project) {
			Ok(project) => project,
			Err(why) => return refusal(&why.to_string()),
		};
		// another file may have come to this place, or another window may
		// have made a new key
		let word = project.line_pass().ok().flatten();
		if word.and_then(|word| read_pass(&word)) != Some(self.pass) {
			return refusal(OLD_KEY);
		}
		let (answer, arrived) = project.answer(question);
		if let Some(arrived) = arrived {
			// nobody listens when the window closes just now
			self.tell.send((self.project.clone(), arrived)).unwrap_or_default();
			(self.wake)();
		}
		answer
	}
}

/// The other computer's end of the line; dropping it closes it.
pub struct Line {
	runtime: tokio::runtime::Runtime,
	endpoint: Endpoint,
	line: Connection,
	pass: [u8; PASS],
}

impl Line {
	/// Find the base. It takes up to 20 seconds: not for the thread that
	/// draws.
	pub fn open(to: &Invitation, reach: Reach) -> Result<Line, DataError> {
		let gone = |why: String| {
			eprintln!("The base was not found: {why}");
			DataError::ServerNotReachable
		};
		let runtime = tokio::runtime::Builder::new_multi_thread()
			.worker_threads(1)
			.enable_all()
			.build()
			.map_err(DataError::Io)?;
		let (endpoint, line) = runtime.block_on(async {
			let endpoint =
				reach.builder().bind().await.map_err(|e| gone(e.to_string()))?;
			reach.look_around(&endpoint, false);
			let line = timeout(PATIENCE, endpoint.connect(to.place(), LINE)).await;
			let line = line.map_err(|_| gone("no answer".into()))?;
			Ok::<_, DataError>((endpoint, line.map_err(|e| gone(e.to_string()))?))
		})?;
		Ok(Line { runtime, endpoint, line, pass: to.pass })
	}

	/// Carry a question to the base, and its answer back.
	pub fn ask(&self, question: &[u8]) -> Result<Vec<u8>, DataError> {
		if question.len() > LIMIT {
			return Err(DataError::Format(
				"This is too much to send at one time.".into(),
			));
		}
		let asking = async {
			let (mut send, mut recv) = self.line.open_bi().await.ok()?;
			send.write_all(&self.pass).await.ok()?;
			// a base that refuses stops listening before the end
			if send.write_all(question).await.is_ok() {
				send.finish().unwrap_or_default();
			}
			recv.read_to_end(LIMIT).await.ok()
		};
		let answer = self.runtime.block_on(async { timeout(SLOW, asking).await });
		let answer = answer.ok().flatten().filter(|answer| !answer.is_empty());
		answer.ok_or(DataError::ServerNotReachable)
	}
}

impl Drop for Line {
	fn drop(&mut self) {
		let closing = self.endpoint.close();
		self.runtime.block_on(async {
			// a base that does not answer finds out by itself
			timeout(Duration::from_secs(1), closing).await.unwrap_or_default();
		});
	}
}
