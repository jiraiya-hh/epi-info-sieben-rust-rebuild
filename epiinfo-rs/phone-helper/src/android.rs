//! What the Java side calls. Every answer is text: empty when all is well,
//! else words for the person.

use crate::code::{read_picture, Base};
use crate::forms::{Forms, Opened};
use crate::serve::{Server, PORT};
use crate::{Link, Reach};
use jni::objects::{JByteArray, JClass, JObject, JString};
use jni::sys::jint;
use jni::JNIEnv;
use std::io::ErrorKind;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, MutexGuard, Once};

/// The lines, and the file that keeps the codes.
struct Lines {
	file: PathBuf,
	/// Opened with the first code: who only sends files needs no line, and
	/// then nothing outside hears of this phone.
	link: Option<Link>,
}

static LINES: Mutex<Option<Lines>> = Mutex::new(None);
/// The forms, and what ODK Collect talks to. The forms stay when the server
/// is turned off.
static FORMS: Mutex<Option<(Arc<Forms>, Option<Server>)>> = Mutex::new(None);

fn held<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
	m.lock().unwrap_or_else(|e| e.into_inner())
}

const OFF: &str = "EpiInfoSieben Link is turned off";

fn read(env: &mut JNIEnv, text: &JString) -> Result<String, String> {
	env.get_string(text).map(String::from).map_err(|e| e.to_string())
}

fn answer<'a>(env: &JNIEnv<'a>, text: &str) -> JString<'a> {
	// only fails when memory is out, and then Java throws by itself
	env.new_string(text).unwrap_or_else(|_| JObject::null().into())
}

fn told<'a>(env: &JNIEnv<'a>, result: Result<(), String>) -> JString<'a> {
	answer(env, &result.err().unwrap_or_default())
}

/// iroh asks Android for its name servers through this.
fn introduce(env: &JNIEnv, context: &JObject) -> Result<(), String> {
	static ONCE: Once = Once::new();
	let vm = env.get_java_vm().map_err(|e| e.to_string())?;
	let context = env.new_global_ref(context).map_err(|e| e.to_string())?;
	ONCE.call_once(|| {
		// SAFETY: the VM lives as long as the process, and the reference to
		// the application is never given back.
		unsafe {
			iroh::dns::install_android_jni_context(
				vm.get_java_vm_pointer().cast(),
				context.as_obj().as_raw().cast(),
			);
		}
		std::mem::forget(context);
	});
	Ok(())
}

/// The codes kept from last time. A damaged list is put aside, not written
/// over, and said.
fn kept(file: &Path) -> Result<Vec<String>, String> {
	let text = match std::fs::read_to_string(file) {
		Ok(text) => text,
		Err(e) if e.kind() == ErrorKind::NotFound => return Ok(Vec::new()),
		Err(e) => return Err(format!("The list of computers cannot be read: {e}")),
	};
	serde_json::from_str(&text).map_err(|e| {
		let aside = std::fs::rename(file, file.with_extension("damaged"));
		let aside = aside.err().map(|e| format!("; {e}")).unwrap_or_default();
		format!("The list of computers was damaged: add their codes again ({e}{aside})")
	})
}

fn save(link: &Link, file: &Path) -> Result<(), String> {
	let new = file.with_extension("new");
	std::fs::write(&new, serde_json::json!(link.codes()).to_string())
		.and_then(|()| std::fs::rename(&new, file))
		.map_err(|e| format!("The code could not be kept: {e}"))
}

/// Open the lines to all computers known; when they are open, do nothing.
fn start(env: &mut JNIEnv, context: &JObject, file: &JString) -> Result<(), String> {
	let mut place = held(&LINES);
	if place.is_some() {
		return Ok(());
	}
	introduce(env, context)?;
	let file = PathBuf::from(read(env, file)?);
	let (codes, damaged) = match kept(&file) {
		Ok(codes) => (codes, None),
		Err(why) => (Vec::new(), Some(why)),
	};
	let link = if codes.is_empty() { None } else { Some(Link::start(Reach::Internet)?) };
	// one that fails does not keep the others from their work
	let failed = link.iter().flat_map(|link| {
		codes.iter().filter_map(|t| Base::read(t).and_then(|b| link.add(b)).err())
	});
	let wrong: Vec<String> = damaged.into_iter().chain(failed).collect();
	*place = Some(Lines { file, link });
	if wrong.is_empty() {
		Ok(())
	} else {
		Err(wrong.join("\n"))
	}
}

/// Add a code. The first one opens the lines.
fn add(text: &str) -> Result<(), String> {
	let base = Base::read(text)?;
	let mut place = held(&LINES);
	let lines = place.as_mut().ok_or(OFF)?;
	if lines.link.is_none() {
		lines.link = Some(Link::start(Reach::Internet)?);
	}
	let link = lines.link.as_ref().ok_or(OFF)?;
	let added = link.add(base);
	link.try_all();
	save(link, &lines.file).and(added)
}

/// Do this with the lines, when there are any.
fn with_link(work: impl FnOnce(&Link)) {
	if let Some(link) = held(&LINES).as_ref().and_then(|lines| lines.link.as_ref()) {
		work(link);
	}
}

#[no_mangle]
extern "system" fn Java_io_github_jiraiya_1hh_epiinfosieben_link_Native_start<'a>(
	mut env: JNIEnv<'a>,
	_: JClass<'a>,
	context: JObject<'a>,
	file: JString<'a>,
) -> JString<'a> {
	let result = start(&mut env, &context, &file);
	told(&env, result)
}

#[no_mangle]
extern "system" fn Java_io_github_jiraiya_1hh_epiinfosieben_link_Native_stop(_: JNIEnv, _: JClass) {
	*held(&LINES) = None;
	if let Some((_, server)) = held(&FORMS).as_mut() {
		*server = None;
	}
}

#[no_mangle]
extern "system" fn Java_io_github_jiraiya_1hh_epiinfosieben_link_Native_add<'a>(
	mut env: JNIEnv<'a>,
	_: JClass<'a>,
	text: JString<'a>,
) -> JString<'a> {
	let result = read(&mut env, &text).and_then(|text| add(&text));
	told(&env, result)
}

#[no_mangle]
extern "system" fn Java_io_github_jiraiya_1hh_epiinfosieben_link_Native_remove<'a>(
	mut env: JNIEnv<'a>,
	_: JClass<'a>,
	key: JString<'a>,
) -> JString<'a> {
	let result = read(&mut env, &key).and_then(|key| match held(&LINES).as_ref() {
		Some(Lines { file, link: Some(link) }) => {
			link.remove(&key);
			save(link, file)
		}
		_ => Err(OFF.into()),
	});
	told(&env, result)
}

/// The text of a code in a grey picture; empty when there is none.
#[no_mangle]
extern "system" fn Java_io_github_jiraiya_1hh_epiinfosieben_link_Native_picture<'a>(
	env: JNIEnv<'a>,
	_: JClass<'a>,
	grey: JByteArray<'a>,
	width: jint,
) -> JString<'a> {
	let grey = env.convert_byte_array(&grey).unwrap_or_default();
	let width = usize::try_from(width).unwrap_or_default();
	answer(&env, &read_picture(&grey, width).unwrap_or_default())
}

/// Empty when turned off.
#[no_mangle]
extern "system" fn Java_io_github_jiraiya_1hh_epiinfosieben_link_Native_state<'a>(
	env: JNIEnv<'a>,
	_: JClass<'a>,
) -> JString<'a> {
	let state = held(&LINES).as_ref().map_or_else(String::new, |lines| {
		lines.link.as_ref().map_or_else(|| "[]".into(), |link| link.state().to_string())
	});
	answer(&env, &state)
}

#[no_mangle]
extern "system" fn Java_io_github_jiraiya_1hh_epiinfosieben_link_Native_tryAll(
	_: JNIEnv,
	_: JClass,
) {
	with_link(Link::try_all);
}

#[no_mangle]
extern "system" fn Java_io_github_jiraiya_1hh_epiinfosieben_link_Native_networkChanged(
	_: JNIEnv,
	_: JClass,
) {
	with_link(Link::network_changed);
}

/// The forms, whether or not the server for ODK Collect runs.
fn forms() -> Result<Arc<Forms>, String> {
	held(&FORMS).as_ref().map(|(forms, _)| forms.clone()).ok_or_else(|| OFF.into())
}

/// Open the forms kept in this folder, and let ODK Collect come.
fn serve(env: &mut JNIEnv, dir: &JString) -> Result<(), String> {
	let mut place = held(&FORMS);
	if place.is_none() {
		let forms = Forms::open(Path::new(&read(env, dir)?))?;
		*place = Some((Arc::new(forms), None));
	}
	if let Some((forms, server @ None)) = place.as_mut() {
		*server = Some(Server::start(forms.clone(), PORT)?);
	}
	Ok(())
}

#[no_mangle]
extern "system" fn Java_io_github_jiraiya_1hh_epiinfosieben_link_Native_serve<'a>(
	mut env: JNIEnv<'a>,
	_: JClass<'a>,
	dir: JString<'a>,
) -> JString<'a> {
	let result = serve(&mut env, &dir);
	told(&env, result)
}

/// What a call with more to say answers: this, or `{"wrong": why}`.
fn spoken<'a>(env: &JNIEnv<'a>, result: Result<serde_json::Value, String>) -> JString<'a> {
	let value = result.unwrap_or_else(|why| serde_json::json!({ "wrong": why }));
	answer(env, &value.to_string())
}

#[no_mangle]
extern "system" fn Java_io_github_jiraiya_1hh_epiinfosieben_link_Native_forms<'a>(
	env: JNIEnv<'a>,
	_: JClass<'a>,
) -> JString<'a> {
	let state = forms().and_then(|forms| forms.state(PORT));
	spoken(&env, state.map(|list| serde_json::json!({ "forms": list })))
}

#[no_mangle]
extern "system" fn Java_io_github_jiraiya_1hh_epiinfosieben_link_Native_open<'a>(
	env: JNIEnv<'a>,
	_: JClass<'a>,
	file: JByteArray<'a>,
) -> JString<'a> {
	let bytes = env.convert_byte_array(&file).map_err(|e| e.to_string());
	let opened = bytes.and_then(|bytes| forms()?.open_file(&bytes));
	let opened = opened.map(|opened| match opened {
		Opened::Form { id, title } => serde_json::json!({ "form": id, "title": title }),
		Opened::Receipt { title, arrived } => {
			serde_json::json!({ "arrived": arrived, "title": title })
		}
	});
	spoken(&env, opened)
}

#[no_mangle]
extern "system" fn Java_io_github_jiraiya_1hh_epiinfosieben_link_Native_make<'a>(
	mut env: JNIEnv<'a>,
	_: JClass<'a>,
	form: JString<'a>,
	dir: JString<'a>,
	stamp: JString<'a>,
) -> JString<'a> {
	let mut text = |t: &JString| read(&mut env, t);
	let made = (|| {
		let (form, dir, stamp) = (text(&form)?, text(&dir)?, text(&stamp)?);
		forms()?.make_files(&form, Path::new(&dir), &stamp)
	})();
	let made = made.map(|m| serde_json::json!({ "files": m.files, "records": m.records }));
	spoken(&env, made)
}

#[no_mangle]
extern "system" fn Java_io_github_jiraiya_1hh_epiinfosieben_link_Native_forget<'a>(
	mut env: JNIEnv<'a>,
	_: JClass<'a>,
	form: JString<'a>,
) -> JString<'a> {
	let result = read(&mut env, &form).and_then(|form| forms()?.remove(&form));
	told(&env, result)
}

#[no_mangle]
extern "system" fn Java_io_github_jiraiya_1hh_epiinfosieben_link_Native_again<'a>(
	mut env: JNIEnv<'a>,
	_: JClass<'a>,
	form: JString<'a>,
) -> JString<'a> {
	let result = read(&mut env, &form).and_then(|form| forms()?.again(&form));
	told(&env, result)
}

#[no_mangle]
extern "system" fn Java_io_github_jiraiya_1hh_epiinfosieben_link_Native_call<'a>(
	mut env: JNIEnv<'a>,
	_: JClass<'a>,
	name: JString<'a>,
) -> JString<'a> {
	let result = read(&mut env, &name).and_then(|name| forms()?.call(&name));
	told(&env, result)
}

#[no_mangle]
extern "system" fn Java_io_github_jiraiya_1hh_epiinfosieben_link_Native_serving(
	_: JNIEnv,
	_: JClass,
) -> jni::sys::jboolean {
	matches!(held(&FORMS).as_ref(), Some((_, Some(_)))).into()
}
