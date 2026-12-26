package io.github.jiraiya_hh.epiinfosieben.link;

import android.content.ContentResolver;
import android.graphics.Bitmap;
import android.graphics.BitmapFactory;
import android.net.Uri;
import java.io.IOException;
import java.io.InputStream;

/** Reads the QR code in a photo or a saved picture. */
final class CodePicture {
	/** Large photos are easier to read when made smaller; small ones are not. */
	private static final int[] SIDES = {1600, 1000, 600, 2600};

	private CodePicture() {}

	/** The text of the code; empty when none is found. */
	static String read(ContentResolver files, Uri picture) throws IOException {
		int side = side(files, picture);
		for (int wanted : SIDES) {
			int smaller = Math.max(1, Math.round((float) side / wanted));
			Bitmap bitmap = load(files, picture, smaller);
			String text = Native.picture(grey(bitmap), bitmap.getWidth());
			bitmap.recycle();
			if (!text.isEmpty()) return text;
		}
		return "";
	}

	private static int side(ContentResolver files, Uri picture) throws IOException {
		BitmapFactory.Options size = new BitmapFactory.Options();
		size.inJustDecodeBounds = true;
		try (InputStream in = files.openInputStream(picture)) {
			BitmapFactory.decodeStream(in, null, size);
		}
		return Math.max(size.outWidth, size.outHeight);
	}

	private static Bitmap load(ContentResolver files, Uri picture, int smaller)
			throws IOException {
		BitmapFactory.Options how = new BitmapFactory.Options();
		how.inSampleSize = smaller;
		try (InputStream in = files.openInputStream(picture)) {
			Bitmap bitmap = BitmapFactory.decodeStream(in, null, how);
			if (bitmap == null) throw new IOException("not a picture");
			return bitmap;
		}
	}

	private static byte[] grey(Bitmap bitmap) {
		int width = bitmap.getWidth(), height = bitmap.getHeight();
		int[] colours = new int[width * height];
		bitmap.getPixels(colours, 0, width, 0, 0, width, height);
		byte[] grey = new byte[colours.length];
		for (int i = 0; i < grey.length; i++) {
			int c = colours[i];
			// a see-through background counts as white
			if (c >>> 24 < 128) c = 0xffffff;
			int red = c >> 16 & 255, green = c >> 8 & 255, blue = c & 255;
			grey[i] = (byte) ((red * 3 + green * 6 + blue) / 10);
		}
		return grey;
	}
}
