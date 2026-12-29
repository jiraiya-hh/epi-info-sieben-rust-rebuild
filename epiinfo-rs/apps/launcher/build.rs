//! On Windows, put the little egret on the .exe file (Explorer, taskbar
//! pin), and the name that Windows shows when it asks whether the program may
//! use the network. Other systems take the icon from the window or their app bundle.
fn main() {
	#[cfg(windows)]
	{
		println!("cargo:rerun-if-changed=../../packaging/windows/epi-info-sieben.ico");
		let mut res = winresource::WindowsResource::new();
		res.set_icon("../../packaging/windows/epi-info-sieben.ico");
		res.set("FileDescription", "Epi Info Sieben");
		res.set("ProductName", "Epi Info Sieben");
		res.compile().expect("embedding the Windows icon");
	}
}
