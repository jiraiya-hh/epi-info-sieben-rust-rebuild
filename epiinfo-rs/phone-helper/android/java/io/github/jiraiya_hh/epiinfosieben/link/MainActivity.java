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
import java.io.IOException;
import org.json.JSONArray;
import org.json.JSONException;
import org.json.JSONObject;

/** The one screen: the computers this phone sends to, and adding one. */
public class MainActivity extends Activity {
	private static final String TAG = "SiebenLink", COLLECT = "org.odk.collect.android";
	private static final int PHOTO = 1, PICTURE = 2;
	private static final int TRY_EVERY = 15;
	private final Handler clock = new Handler(Looper.getMainLooper());
	private LinearLayout computers;
	private Button power;
	private String shown;
	private int seconds;

	@Override
	protected void onCreate(Bundle saved) {
		super.onCreate(saved);
		LinkService.start(this);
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
		clock.post(this::tick);
	}

	@Override
	protected void onPause() {
		clock.removeCallbacksAndMessages(null);
		super.onPause();
	}

	private View page() {
		LinearLayout page = new LinearLayout(this);
		page.setOrientation(LinearLayout.VERTICAL);
		int edge = points(20);
		page.setPadding(edge, edge, edge, edge);
		page.addView(text(getString(R.string.app), 26, Color.BLACK));
		page.addView(text(getString(R.string.what), 16, Color.DKGRAY));
		computers = new LinearLayout(this);
		computers.setOrientation(LinearLayout.VERTICAL);
		page.addView(computers);
		page.addView(button(R.string.scan, v -> photograph()));
		page.addView(button(R.string.choose, v -> choose()));
		page.addView(button(R.string.paste, v -> paste()));
		page.addView(text(getString(R.string.steps), 16, Color.DKGRAY));
		page.addView(button(R.string.collect, v -> openCollect()));
		power = button(R.string.turn_off, v -> switchPower());
		page.addView(power);
		ScrollView scroll = new ScrollView(this);
		scroll.setBackgroundColor(Color.WHITE);
		scroll.setFitsSystemWindows(true);
		scroll.addView(page);
		return scroll;
	}

	private int points(int n) {
		return Math.round(n * getResources().getDisplayMetrics().density);
	}

	private TextView text(String words, int size, int colour) {
		TextView view = new TextView(this);
		view.setText(words);
		view.setTextSize(size);
		view.setTextColor(colour);
		view.setPadding(0, points(8), 0, points(8));
		return view;
	}

	private Button button(int words, View.OnClickListener action) {
		Button view = new Button(this);
		view.setText(words);
		view.setTextSize(17);
		view.setAllCaps(false);
		view.setOnClickListener(action);
		return view;
	}

	/** Each second: show the computers, and look again for those not found. */
	private void tick() {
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
				colour = Color.rgb(0, 110, 50);
				words = detail.equals("direct")
					? R.string.receiving_direct : R.string.receiving_relay;
				break;
			case "no":
				colour = Color.rgb(170, 60, 0);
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

	private void ask(Intent intent, int request) {
		try {
			startActivityForResult(intent, request);
		} catch (ActivityNotFoundException e) {
			say(getString(R.string.no_app));
		}
	}

	@Override
	protected void onActivityResult(int request, int result, Intent data) {
		if (result != RESULT_OK) return;
		if (request == PHOTO) open(Uri.fromFile(PhotoProvider.file(this)));
		Uri picture = data == null ? null : data.getData();
		if (request == PICTURE && picture != null) open(picture);
	}

	/** A picture of the code, shared from a messaging app. */
	@SuppressWarnings("deprecation")
	private void openShared(Intent intent) {
		if (!Intent.ACTION_SEND.equals(intent.getAction())) return;
		Uri picture = intent.getParcelableExtra(Intent.EXTRA_STREAM);
		if (picture != null) open(picture);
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

	/** Adds a code; the app may have been opened only now, so wait for it. */
	private String add(String code) {
		for (int i = 0; i < 50 && Native.state().isEmpty(); i++) {
			try {
				Thread.sleep(100);
			} catch (InterruptedException e) {
				Thread.currentThread().interrupt();
			}
		}
		return Native.add(code);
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

	private void openCollect() {
		Intent collect = getPackageManager().getLaunchIntentForPackage(COLLECT);
		if (collect == null) {
			say(getString(R.string.no_collect));
		} else {
			startActivity(collect);
		}
	}
}
