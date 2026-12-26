package io.github.jiraiya_hh.epiinfosieben.link;

import android.content.ContentProvider;
import android.content.ContentValues;
import android.content.Context;
import android.database.Cursor;
import android.net.Uri;
import android.os.ParcelFileDescriptor;
import java.io.File;
import java.io.FileNotFoundException;

/** One place in this app where the camera app may put one photo. */
public class PhotoProvider extends ContentProvider {
	static final Uri PHOTO = Uri.parse("content://io.github.jiraiya_hh.epiinfosieben.link.photo/code.jpg");

	static File file(Context context) {
		return new File(context.getCacheDir(), "code.jpg");
	}

	@Override
	public ParcelFileDescriptor openFile(Uri uri, String mode) throws FileNotFoundException {
		return ParcelFileDescriptor.open(
			file(getContext()), ParcelFileDescriptor.parseMode(mode));
	}

	@Override
	public boolean onCreate() {
		return true;
	}

	@Override
	public String getType(Uri uri) {
		return "image/jpeg";
	}

	@Override
	public Cursor query(Uri uri, String[] a, String b, String[] c, String d) {
		return null;
	}

	@Override
	public Uri insert(Uri uri, ContentValues values) {
		return null;
	}

	@Override
	public int delete(Uri uri, String a, String[] b) {
		return 0;
	}

	@Override
	public int update(Uri uri, ContentValues values, String a, String[] b) {
		return 0;
	}
}
