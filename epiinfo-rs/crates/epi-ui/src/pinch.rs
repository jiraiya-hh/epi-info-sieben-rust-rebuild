//! Zooming with two fingers on a touchpad. The Mac and Windows send it; under
//! Linux the window library (winit 0.30) leaves it out, so Sieben asks the
//! Wayland desktop itself. Everywhere it then reads as egui's own zoom.

/// Hear pinches in this window. Without Wayland nothing changes.
pub fn listen(cc: &eframe::CreationContext<'_>) {
	#[cfg(target_os = "linux")]
	wayland::listen(cc);
	#[cfg(not(target_os = "linux"))]
	let _ = cc;
}

#[cfg(target_os = "linux")]
mod wayland {
	use eframe::egui;
	use raw_window_handle::{HasDisplayHandle as _, RawDisplayHandle};
	use std::io::Write as _;
	use std::os::fd::{AsFd as _, AsRawFd as _};
	use std::os::unix::net::UnixStream;
	use std::sync::{Arc, Mutex};
	use std::thread::JoinHandle;
	use wayland_client::backend::Backend;
	use wayland_client::globals::{registry_queue_init, GlobalListContents};
	use wayland_client::protocol::{wl_pointer, wl_registry, wl_seat};
	use wayland_client::{Connection, Dispatch, EventQueue, QueueHandle, WEnum};
	use wayland_protocols::wp::pointer_gestures::zv1::client::{
		zwp_pointer_gesture_pinch_v1 as pinch, zwp_pointer_gestures_v1 as gestures,
	};

	/// How much closer the fingers went since the last frame: 1 is not at all.
	type Zoomed = Arc<Mutex<f32>>;

	struct Fingers {
		ctx: egui::Context,
		zoomed: Zoomed,
		gestures: gestures::ZwpPointerGesturesV1,
		/// The scale last told; each pinch starts at 1.
		scale: f64,
	}

	/// The step from one scale to the next. A desktop that tells nonsense
	/// zooms nothing.
	pub(super) fn step(before: f64, now: f64) -> f32 {
		let by = (now / before) as f32;
		if by.is_finite() && by > 0.0 {
			by.clamp(0.2, 5.0)
		} else {
			1.0
		}
	}

	/// The listening thread. It has to end before the window's connection does.
	struct Pinch {
		zoomed: Zoomed,
		stop: UnixStream,
		thread: Option<JoinHandle<()>>,
	}

	impl egui::Plugin for Pinch {
		fn debug_name(&self) -> &'static str {
			"pinch"
		}

		fn input_hook(&mut self, _: &egui::Context, input: &mut egui::RawInput) {
			let Ok(mut zoomed) = self.zoomed.lock() else { return };
			let by = std::mem::replace(&mut *zoomed, 1.0);
			if by != 1.0 {
				input.events.push(egui::Event::Zoom(by));
			}
		}

		fn on_exit(&mut self, _: &egui::Context) {
			// a thread that is gone already needs no word
			self.stop.write_all(b"stop").ok();
			if let Some(thread) = self.thread.take() {
				thread.join().ok();
			}
		}
	}

	pub(super) fn listen(cc: &eframe::CreationContext<'_>) {
		let Ok(handle) = cc.display_handle() else { return };
		let RawDisplayHandle::Wayland(handle) = handle.as_raw() else { return };
		// SAFETY: the window's connection lives until after `on_exit`, which
		// ends the only thread that uses this one
		let backend =
			unsafe { Backend::from_foreign_display(handle.display.as_ptr().cast()) };
		let connection = Connection::from_backend(backend);
		let Some((queue, fingers)) = ask(&connection, &cc.egui_ctx) else { return };
		let zoomed = fingers.zoomed.clone();
		let Ok((stop, stopped)) = UnixStream::pair() else { return };
		let thread =
			std::thread::spawn(move || hear(&connection, queue, fingers, &stopped));
		cc.egui_ctx.add_plugin(Pinch { zoomed, stop, thread: Some(thread) });
	}

	/// Ask for the pinches of every mouse and touchpad. None when the desktop
	/// has no such thing.
	fn ask(
		connection: &Connection,
		ctx: &egui::Context,
	) -> Option<(EventQueue<Fingers>, Fingers)> {
		let (globals, mut queue) = registry_queue_init::<Fingers>(connection).ok()?;
		let handle = queue.handle();
		let gestures = globals.bind(&handle, 1..=1, ()).ok()?;
		let _seat: wl_seat::WlSeat = globals.bind(&handle, 1..=5, ()).ok()?;
		let mut fingers = Fingers {
			ctx: ctx.clone(),
			zoomed: Arc::new(Mutex::new(1.0)),
			gestures,
			scale: 1.0,
		};
		queue.roundtrip(&mut fingers).ok()?;
		Some((queue, fingers))
	}

	/// Wait for pinches until the window closes.
	fn hear(
		connection: &Connection,
		mut queue: EventQueue<Fingers>,
		mut fingers: Fingers,
		stopped: &UnixStream,
	) {
		loop {
			if queue.dispatch_pending(&mut fingers).is_err()
				|| connection.flush().is_err()
			{
				return;
			}
			let Some(reading) = connection.prepare_read() else { continue };
			let wait = |fd| libc::pollfd { fd, events: libc::POLLIN, revents: 0 };
			let mut ready = [
				wait(reading.connection_fd().as_raw_fd()),
				wait(stopped.as_fd().as_raw_fd()),
			];
			// SAFETY: two valid entries, both files open for the whole call
			let n = unsafe { libc::poll(ready.as_mut_ptr(), 2, -1) };
			if ready[1].revents != 0 {
				return;
			}
			if n > 0 && reading.read().is_err() {
				return;
			}
		}
	}

	impl Dispatch<wl_seat::WlSeat, ()> for Fingers {
		fn event(
			fingers: &mut Self,
			seat: &wl_seat::WlSeat,
			event: wl_seat::Event,
			(): &(),
			_: &Connection,
			handle: &QueueHandle<Self>,
		) {
			if let wl_seat::Event::Capabilities { capabilities: WEnum::Value(has) } =
				event
			{
				if has.contains(wl_seat::Capability::Pointer) {
					let pointer = seat.get_pointer(handle, ());
					fingers.gestures.get_pinch_gesture(&pointer, handle, ());
				}
			}
		}
	}

	impl Dispatch<pinch::ZwpPointerGesturePinchV1, ()> for Fingers {
		fn event(
			fingers: &mut Self,
			_: &pinch::ZwpPointerGesturePinchV1,
			event: pinch::Event,
			(): &(),
			_: &Connection,
			_: &QueueHandle<Self>,
		) {
			match event {
				pinch::Event::Begin { .. } => fingers.scale = 1.0,
				pinch::Event::Update { scale, .. } => {
					if let Ok(mut zoomed) = fingers.zoomed.lock() {
						*zoomed *= step(fingers.scale, scale);
					}
					fingers.scale = scale;
					fingers.ctx.request_repaint();
				}
				_ => {}
			}
		}
	}

	// the window itself hears where the pointer is
	wayland_client::delegate_noop!(Fingers: ignore wl_pointer::WlPointer);
	wayland_client::delegate_noop!(Fingers: ignore gestures::ZwpPointerGesturesV1);

	impl Dispatch<wl_registry::WlRegistry, GlobalListContents> for Fingers {
		fn event(
			_: &mut Self,
			_: &wl_registry::WlRegistry,
			_: wl_registry::Event,
			_: &GlobalListContents,
			_: &Connection,
			_: &QueueHandle<Self>,
		) {
		}
	}
}

#[cfg(all(test, target_os = "linux"))]
#[test]
fn a_pinch_is_told_in_steps() {
	let told = [1.1, 1.3, 1.25, 2.0];
	let mut before = 1.0;
	let mut all = 1.0;
	for now in told {
		all *= wayland::step(before, now);
		before = now;
	}
	assert!((all - 2.0).abs() < 1e-5);
	assert_eq!(wayland::step(0.0, 1.0), 1.0);
	assert_eq!(wayland::step(1.0, 0.0), 1.0);
}
