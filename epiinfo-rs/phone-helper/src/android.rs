//! What the Java side calls. Every answer is text: empty when all is well,
//! else words for the person.

use crate::code::{read_picture, Base};
use crate::{Link, Reach};
use jni::objects::{JByteArray, JClass, JObject, JString};
use jni::sys::jint;
use jni::JNIEnv;
use std::path::PathBuf;
use std::sync::{Mutex, MutexGuard, Once};

/// The lines, and the file that keeps the codes.
static LINK: Mutex<Option<(Link, PathBuf)>> = Mutex::new(None);

fn link() -> MutexGuard<'static, Option<(Link, PathBuf)>> {
	LINK.lock().unwrap_or_else(|e| e.into_inner())
}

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

fn save(link: &Link, file: &PathBuf) -> Result<(), String> {
	let new = file.with_extension("new");
	std::fs::write(&new, serde_json::json!(link.codes()).to_string())
		.and_then(|()| std::fs::rename(&new, file))
		.map_err(|e| format!("The code could not be kept: {e}"))
}

fn start(env: &mut JNIEnv, context: &JObject, file: &JString) -> Result<(), String> {
	let mut place = link();
	if place.is_some() {
		return Ok(());
	}
	introduce(env, context)?;
	let file = PathBuf::from(read(env, file)?);
	let new = Link::start(Reach::Internet)?;
	let kept = std::fs::read_to_string(&file).unwrap_or_default();
	let codes: Vec<String> = serde_json::from_str(&kept).unwrap_or_default();
	let added: Result<(), String> =
		codes.iter().try_for_each(|text| new.add(Base::read(text)?));
	*place = Some((new, file));
	added
}

#[no_mangle]
extern "system" fn Java_org_sieben_link_Native_start<'a>(
	mut env: JNIEnv<'a>,
	_: JClass<'a>,
	context: JObject<'a>,
	file: JString<'a>,
) -> JString<'a> {
	let result = start(&mut env, &context, &file);
	told(&env, result)
}

#[no_mangle]
extern "system" fn Java_org_sieben_link_Native_stop(_: JNIEnv, _: JClass) {
	*link() = None;
}

#[no_mangle]
extern "system" fn Java_org_sieben_link_Native_add<'a>(
	mut env: JNIEnv<'a>,
	_: JClass<'a>,
	text: JString<'a>,
) -> JString<'a> {
	let result = read(&mut env, &text).and_then(|text| Base::read(&text)).and_then(|base| {
		let place = link();
		let (link, file) = place.as_ref().ok_or("Sieben Link is turned off")?;
		link.add(base)?;
		link.try_all();
		save(link, file)
	});
	told(&env, result)
}

#[no_mangle]
extern "system" fn Java_org_sieben_link_Native_remove<'a>(
	mut env: JNIEnv<'a>,
	_: JClass<'a>,
	key: JString<'a>,
) -> JString<'a> {
	let result = read(&mut env, &key).and_then(|key| match link().as_ref() {
		Some((link, file)) => {
			link.remove(&key);
			save(link, file)
		}
		None => Err("Sieben Link is turned off".into()),
	});
	told(&env, result)
}

/// The text of a code in a grey picture; empty when there is none.
#[no_mangle]
extern "system" fn Java_org_sieben_link_Native_picture<'a>(
	env: JNIEnv<'a>,
	_: JClass<'a>,
	grey: JByteArray<'a>,
	width: jint,
) -> JString<'a> {
	let grey = env.convert_byte_array(&grey).unwrap_or_default();
	let width = usize::try_from(width).unwrap_or_default();
	answer(&env, &read_picture(&grey, width).unwrap_or_default())
}

#[no_mangle]
extern "system" fn Java_org_sieben_link_Native_state<'a>(
	env: JNIEnv<'a>,
	_: JClass<'a>,
) -> JString<'a> {
	let state = link().as_ref().map_or_else(String::new, |(link, _)| link.state().to_string());
	answer(&env, &state)
}

#[no_mangle]
extern "system" fn Java_org_sieben_link_Native_tryAll(_: JNIEnv, _: JClass) {
	if let Some((link, _)) = link().as_ref() {
		link.try_all();
	}
}

#[no_mangle]
extern "system" fn Java_org_sieben_link_Native_networkChanged(_: JNIEnv, _: JClass) {
	if let Some((link, _)) = link().as_ref() {
		link.network_changed();
	}
}
