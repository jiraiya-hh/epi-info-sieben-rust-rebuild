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

	/** Opens the forms kept in this folder, and lets ODK Collect come. */
	static native String serve(String folder);

	/** Whether it is this app that listens where ODK Collect is sent. */
	static native boolean serving();

	/** JSON: the forms, or "wrong" and why. */
	static native String forms();

	/** Opens a file from the base. JSON: "form", "arrived", or "wrong". */
	static native String open(byte[] file);

	/** Locks the waiting records. JSON: "files" and "records", or "wrong". */
	static native String make(String form, String folder, String stamp);

	/** The base lost its records: its receipts no longer count. */
	static native String again(String form);

	/** Keeps the name of the person or place. */
	static native String call(String name);

	/** Removes a form and its records. */
	static native String forget(String form);
}
