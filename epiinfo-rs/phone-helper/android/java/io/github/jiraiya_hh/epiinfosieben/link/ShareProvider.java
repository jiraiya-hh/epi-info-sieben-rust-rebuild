package io.github.jiraiya_hh.epiinfosieben.link;

import android.content.ContentProvider;
import android.content.ContentValues;
import android.content.Context;
import android.database.Cursor;
import android.database.MatrixCursor;
import android.net.Uri;
import android.os.ParcelFileDescriptor;
import android.provider.OpenableColumns;
import java.io.File;
import java.io.FileNotFoundException;

/** Gives the locked files to the app the person chooses to send them with. */
public class ShareProvider extends ContentProvider {
	private static final String PLACE = "io.github.jiraiya_hh.epiinfosieben.link.files";

	static File folder(Context context) {
		return new File(context.getCacheDir(), "to-send");
	}

	static Uri address(String name) {
		return new Uri.Builder().scheme("content").authority(PLACE).appendPath(name).build();
	}

	/** Only a file right inside the folder. */
	private File file(Uri uri) throws FileNotFoundException {
		String name = uri.getLastPathSegment();
		if (name == null || name.contains("/") || name.startsWith(".")) {
			throw new FileNotFoundException();
		}
		File file = new File(folder(getContext()), name);
		if (!file.isFile()) throw new FileNotFoundException(name);
		return file;
	}

	@Override
	public ParcelFileDescriptor openFile(Uri uri, String mode) throws FileNotFoundException {
		return ParcelFileDescriptor.open(file(uri), ParcelFileDescriptor.MODE_READ_ONLY);
	}

	/** Messengers ask for the name and the size. */
	@Override
	public Cursor query(Uri uri, String[] wanted, String b, String[] c, String d) {
		String[] all = {OpenableColumns.DISPLAY_NAME, OpenableColumns.SIZE};
		String[] columns = wanted == null ? all : wanted;
		MatrixCursor answer = new MatrixCursor(columns);
		try {
			File file = file(uri);
			Object[] row = new Object[columns.length];
			for (int i = 0; i < row.length; i++) {
				if (columns[i].equals(all[0])) row[i] = file.getName();
				if (columns[i].equals(all[1])) row[i] = file.length();
			}
			answer.addRow(row);
		} catch (FileNotFoundException e) {
			// made again since: an empty answer says that it is gone
			return answer;
		}
		return answer;
	}

	@Override
	public boolean onCreate() {
		return true;
	}

	@Override
	public String getType(Uri uri) {
		return "application/octet-stream";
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
