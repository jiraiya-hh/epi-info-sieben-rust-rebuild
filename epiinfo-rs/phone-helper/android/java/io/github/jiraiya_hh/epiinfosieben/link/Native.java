package io.github.jiraiya_hh.epiinfosieben.link;

import android.content.Context;

/** The Rust part (src/android.rs). Text answers are empty when all is well. */
final class Native {
	static {
		System.loadLibrary("sieben_link");
	}

	private Native() {}

	/** Opens the lines to the computers kept in this file. Again: does nothing. */
	static native String start(Context application, String file);

	static native void stop();

	static native String add(String code);

	static native String remove(String key);

	/** The text of the QR code in a picture of grey values, or nothing. */
	static native String picture(byte[] grey, int width);

	/** JSON, a list of computers; empty text when turned off. */
	static native String state();

	static native void tryAll();

	static native void networkChanged();
}
