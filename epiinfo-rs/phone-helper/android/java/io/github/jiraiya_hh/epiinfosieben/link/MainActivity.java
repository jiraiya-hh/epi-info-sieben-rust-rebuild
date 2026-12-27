package io.github.jiraiya_hh.epiinfosieben.link;

import android.Manifest;
import android.app.Activity;
import android.app.AlertDialog;
import android.content.ActivityNotFoundException;
import android.content.ClipData;
import android.content.ClipboardManager;
import android.content.Intent;
import android.graphics.Color;
import android.net.Uri;
import android.os.Build;
import android.os.Bundle;
import android.os.Handler;
import android.os.Looper;
import android.provider.MediaStore;
import android.util.Log;
import android.view.View;
import android.widget.Button;
import android.widget.LinearLayout;
import android.widget.ScrollView;
import android.widget.TextView;
import android.widget.Toast;
import java.io.ByteArrayOutputStream;
import java.io.IOException;
import java.io.InputStream;
import org.json.JSONArray;
import org.json.JSONException;
import org.json.JSONObject;

/** The one screen: the forms, and below them the computers reached directly. */
public class MainActivity extends Activity {
	private static final String TAG = "SiebenLink";
	private static final int PHOTO = 1, PICTURE = 2, FILE = 5;
	private static final int TRY_EVERY = 15, LARGEST = 30 * 1024 * 1024;
	private final Handler clock = new Handler(Looper.getMainLooper());
	private FormCards forms;
	private LinearLayout computers, direct;
	private Button power;
	private String shown;
	private int seconds;

	@Override
	protected void onCreate(Bundle saved) {
		super.onCreate(saved);
		LinkService.start(this);
		forms = new FormCards(this, saved);
		setContentView(page());
		if (Build.VERSION.SDK_INT >= 33) {
			String[] notes = {Manifest.permission.POST_NOTIFICATIONS};
			requestPermissions(notes, 1);
		}
		if (saved == null) openShared(getIntent());
	}

	@Override
	protected void onNewIntent(Intent intent) {
		super.onNewIntent(intent);
		openShared(intent);
	}

	@Override
	protected void onResume() {
		super.onResume();
		forms.lookAgain();
		clock.post(this::tick);
	}

	@Override
	protected void onPause() {
		clock.removeCallbacksAndMessages(null);
		super.onPause();
	}

	@Override
	protected void onSaveInstanceState(Bundle state) {
		super.onSaveInstanceState(state);
		forms.save(state);
	}

	private View page() {
		LinearLayout page = Look.column(this);
		int edge = Look.points(this, 20);
		page.setPadding(edge, edge, edge, edge);
		page.addView(text(getString(R.string.app), 26, Color.BLACK));
		page.addView(text(getString(R.string.what), 16, Color.DKGRAY));
		Button help = button(R.string.help, v -> forms.tell(getString(R.string.how)));
		help.setBackground(null);
		page.addView(help);
		page.addView(button(R.string.open_file, v -> chooseFile()));
		page.addView(forms.view());
		Button other = button(R.string.other_way, v -> direct.setVisibility(
			direct.getVisibility() == View.VISIBLE ? View.GONE : View.VISIBLE));
		other.setBackground(null);
		page.addView(other);
		page.addView(directly());
		power = button(R.string.turn_off, v -> switchPower());
		page.addView(power);
		ScrollView scroll = new ScrollView(this);
		scroll.setBackgroundColor(Color.WHITE);
		scroll.setFitsSystemWindows(true);
		scroll.addView(page);
		return scroll;
	}

	/** Straight to a computer that is receiving: closed until it is used. */
	private View directly() {
		direct = Look.column(this);
		computers = Look.column(this);
		direct.addView(computers);
		direct.addView(button(R.string.scan, v -> photograph()));
		direct.addView(button(R.string.choose, v -> choose()));
		direct.addView(button(R.string.paste, v -> paste()));
		direct.addView(text(getString(R.string.steps), 16, Color.DKGRAY));
		direct.addView(button(R.string.collect, v -> openCollect()));
		direct.setVisibility(View.GONE);
		return direct;
	}

	private TextView text(String words, int size, int colour) {
		return Look.text(this, words, size, colour);
	}

	private Button button(int words, View.OnClickListener action) {
		return Look.button(this, words, action);
	}

	/** Each second: show the computers, and look again for those not found. */
	private void tick() {
		forms.refresh();
		String state = LinkService.running ? Native.state() : "";
		power.setText(LinkService.running ? R.string.turn_off : R.string.turn_on);
		String now = state + LinkService.trouble;
		if (!now.equals(shown)) {
			shown = now;
			show(state);
		}
		if (seconds++ % TRY_EVERY == 0) LinkService.ORDER.execute(Native::tryAll);
		clock.postDelayed(this::tick, 1000);
	}

	private void show(String state) {
		computers.removeAllViews();
		if (!LinkService.trouble.isEmpty()) {
			computers.addView(text(LinkService.trouble, 16, Color.RED));
		}
		if (state.length() > 2) direct.setVisibility(View.VISIBLE);
		if (state.isEmpty()) {
			int words = LinkService.running ? R.string.starting : R.string.is_off;
			computers.addView(text(getString(words), 18, Color.BLACK));
			return;
		}
		try {
			JSONArray list = new JSONArray(state);
			if (list.length() == 0) {
				computers.addView(text(getString(R.string.none), 18, Color.BLACK));
			}
			for (int i = 0; i < list.length(); i++) computer(list.getJSONObject(i));
		} catch (JSONException e) {
			Log.e(TAG, "state", e);
		}
	}

	private void computer(JSONObject one) throws JSONException {
		String name = one.getString("name"), key = one.getString("key");
		TextView title = text(name, 20, Color.BLACK);
		title.setOnLongClickListener(v -> {
			askToForget(name, key);
			return true;
		});
		computers.addView(title);
		int words, colour = Color.DKGRAY;
		String detail = one.getString("detail");
		switch (one.getString("state")) {
			case "connected":
				colour = Look.GOOD;
				words = detail.equals("direct")
					? R.string.receiving_direct : R.string.receiving_relay;
				break;
			case "no":
				colour = Look.WARN;
				words = R.string.not_receiving;
				break;
			default:
				words = R.string.looking;
		}
		computers.addView(text(getString(words), 16, colour));
		if (words == R.string.not_receiving) {
			computers.addView(text(detail, 13, Color.GRAY));
		}
	}

	private void askToForget(String name, String key) {
		new AlertDialog.Builder(this)
			.setMessage(getString(R.string.forget, name))
			.setPositiveButton(
				R.string.remove, (d, w) -> work(() -> Native.remove(key)))
			.setNegativeButton(android.R.string.cancel, null)
			.show();
	}

	private void switchPower() {
		if (LinkService.running) {
			stopService(new Intent(this, LinkService.class));
		} else {
			LinkService.start(this);
		}
		shown = null;
	}

	private void photograph() {
		Intent ask = new Intent(MediaStore.ACTION_IMAGE_CAPTURE)
			.putExtra(MediaStore.EXTRA_OUTPUT, PhotoProvider.PHOTO)
			.addFlags(Intent.FLAG_GRANT_WRITE_URI_PERMISSION);
		ask.setClipData(ClipData.newRawUri("", PhotoProvider.PHOTO));
		ask(ask, PHOTO);
	}

	private void choose() {
		ask(new Intent(Intent.ACTION_GET_CONTENT)
			.addCategory(Intent.CATEGORY_OPENABLE).setType("image/*"), PICTURE);
	}

	private void chooseFile() {
		ask(new Intent(Intent.ACTION_GET_CONTENT)
			.addCategory(Intent.CATEGORY_OPENABLE).setType("*/*"), FILE);
	}

	private void ask(Intent intent, int request) {
		try {
			startActivityForResult(intent, request);
		} catch (ActivityNotFoundException e) {
			say(getString(R.string.no_app));
		}
	}

	@Override
	protected void onActivityResult(int request, int result, Intent data) {
		if (request == FormCards.FETCH || request == FormCards.HAND_OVER) {
			forms.back(request);
			return;
		}
		if (result != RESULT_OK) return;
		if (request == PHOTO) open(Uri.fromFile(PhotoProvider.file(this)));
		Uri picture = data == null ? null : data.getData();
		if (request == PICTURE && picture != null) open(picture);
		if (request == FILE && picture != null) openFile(picture);
	}

	/** Shared from a messaging app: a picture of a code, or the base's file. */
	@SuppressWarnings("deprecation")
	private void openShared(Intent intent) {
		Uri shared = null;
		if (Intent.ACTION_SEND.equals(intent.getAction())) {
			shared = intent.getParcelableExtra(Intent.EXTRA_STREAM);
		} else if (Intent.ACTION_VIEW.equals(intent.getAction())) {
			shared = intent.getData();
		}
		if (shared == null) return;
		String type = intent.getType();
		if (type != null && type.startsWith("image/")) {
			open(shared);
		} else {
			openFile(shared);
		}
	}

	/** A form or a receipt from the base. */
	private void openFile(Uri file) {
		new Thread(() -> {
			waitForStart();
			byte[] bytes = read(file);
			String answer = bytes == null ? null : Native.open(bytes);
			runOnUiThread(() -> {
				if (answer == null) {
					say(getString(R.string.no_file));
				} else {
					forms.opened(answer);
				}
			});
		}, "file").start();
	}

	/** The whole file; null when it cannot be read, or is far too large. */
	private byte[] read(Uri file) {
		ByteArrayOutputStream all = new ByteArrayOutputStream();
		try (InputStream in = getContentResolver().openInputStream(file)) {
			byte[] piece = new byte[65536];
			for (int n = in.read(piece); n >= 0; n = in.read(piece)) {
				all.write(piece, 0, n);
				if (all.size() > LARGEST) return null;
			}
			return all.toByteArray();
		} catch (IOException | RuntimeException e) {
			Log.w(TAG, "file", e);
			return null;
		}
	}

	private void open(Uri picture) {
		work(() -> {
			try {
				String code = CodePicture.read(getContentResolver(), picture);
				return code.isEmpty() ? getString(R.string.no_code) : add(code);
			} catch (IOException | SecurityException e) {
				Log.w(TAG, "picture", e);
				return getString(R.string.no_picture);
			} finally {
				// the password of the computer is in it
				boolean gone = PhotoProvider.file(this).delete();
				Log.d(TAG, gone ? "photo deleted" : "no photo to delete");
			}
		});
	}

	private void paste() {
		ClipData clip = getSystemService(ClipboardManager.class).getPrimaryClip();
		boolean empty = clip == null || clip.getItemCount() == 0;
		CharSequence words = empty ? null : clip.getItemAt(0).getText();
		if (words == null) {
			say(getString(R.string.nothing_copied));
		} else {
			work(() -> add(words.toString()));
		}
	}

	private String add(String code) {
		waitForStart();
		return Native.add(code);
	}

	/** The app may have been opened only now. */
	private static void waitForStart() {
		for (int i = 0; i < 50 && Native.state().isEmpty(); i++) {
			try {
				Thread.sleep(100);
			} catch (InterruptedException e) {
				Thread.currentThread().interrupt();
			}
		}
	}

	private interface Work {
		/** What went wrong, for the person; empty when all is well. */
		String run();
	}

	private void work(Work work) {
		new Thread(() -> {
			String wrong = work.run();
			String words = wrong.isEmpty() ? getString(R.string.done) : wrong;
			runOnUiThread(() -> say(words));
		}, "work").start();
	}

	private void say(String words) {
		Toast.makeText(this, words, Toast.LENGTH_LONG).show();
	}

	void openCollect() {
		Intent collect = Collect.start(this);
		if (collect == null) {
			say(getString(R.string.no_collect));
		} else {
			startActivity(collect);
		}
	}
}
