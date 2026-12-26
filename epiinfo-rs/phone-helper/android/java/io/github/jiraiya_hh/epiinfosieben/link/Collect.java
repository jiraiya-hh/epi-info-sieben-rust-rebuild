package io.github.jiraiya_hh.epiinfosieben.link;

import android.content.Context;
import android.content.Intent;
import android.database.Cursor;
import android.net.Uri;
import android.os.SystemClock;
import android.util.Log;

/** What this app asks of ODK Collect, by the ways it keeps open for others. */
final class Collect {
	static final String APP = "org.odk.collect.android";
	private static final Uri FORMS =
		Uri.parse("content://org.odk.collect.android.provider.odk.forms/forms");
	private static final Uri RECORDS =
		Uri.parse("content://org.odk.collect.android.provider.odk.instances/instances");

	private Collect() {}

	static Intent start(Context context) {
		return context.getPackageManager().getLaunchIntentForPackage(APP);
	}

	/** Its number for this version of the form; -1 when it does not have it. */
	static long form(Context context, String id, String hash) {
		long[] found = query(context, FORMS,
			"jrFormId = ? AND md5Hash = ? AND deleted_date IS NULL", id, hash);
		return found.length == 0 ? -1 : found[0];
	}

	/** Finished records that it has not handed over. */
	static long[] finished(Context context, String form) {
		return query(context, RECORDS,
			"jrFormId = ? AND status IN ('complete', 'submissionFailed')"
				+ " AND deletedDate IS NULL", form);
	}

	/** Fails with a RuntimeException when Collect was never set up. Right after
	 *  it starts it answers with an error too, so it is asked again. */
	private static long[] query(Context context, Uri where, String which, String... values) {
		for (int i = 0; i < 3; i++) {
			try {
				return once(context, where, which, values);
			} catch (IllegalStateException e) {
				Log.w("SiebenLink", "collect is starting", e);
				SystemClock.sleep(400);
			}
		}
		return once(context, where, which, values);
	}

	private static long[] once(Context context, Uri where, String which, String[] values) {
		String[] columns = {"_id"};
		try (Cursor rows = context.getContentResolver()
				.query(where, columns, which, values, "_id DESC")) {
			if (rows == null) throw new UnsupportedOperationException("no project");
			long[] ids = new long[rows.getCount()];
			for (int i = 0; rows.moveToNext(); i++) ids[i] = rows.getLong(0);
			return ids;
		}
	}

	/** Collect fetches the form from this address, whatever server it has. */
	static Intent fetch(String form, String address) {
		return new Intent(APP + ".FORM_DOWNLOAD")
			.setPackage(APP)
			.setType("vnd.android.cursor.dir/vnd.odk.form")
			.putExtra("FORM_IDS", new String[] {form})
			.putExtra("URL", address);
	}

	/** Collect sends these records to this address, and shows how it went. */
	static Intent handOver(long[] records, String address) {
		return new Intent(APP + ".INSTANCE_UPLOAD")
			.setPackage(APP)
			.setType("vnd.android.cursor.dir/vnd.odk.instance")
			.putExtra("instances", records)
			.putExtra("URL", address);
	}

	static Intent fillIn(long form) {
		return new Intent(Intent.ACTION_EDIT, Uri.withAppendedPath(FORMS, "" + form))
			.setPackage(APP);
	}
}
