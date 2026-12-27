package io.github.jiraiya_hh.epiinfosieben.link;

import android.app.AlertDialog;
import android.content.ActivityNotFoundException;
import android.content.ClipData;
import android.content.ComponentName;
import android.content.Intent;
import android.graphics.Color;
import android.graphics.Typeface;
import android.net.Uri;
import android.os.Bundle;
import android.os.SystemClock;
import android.text.InputType;
import android.util.Log;
import android.widget.EditText;
import android.widget.LinearLayout;
import android.widget.TextView;
import java.io.File;
import java.text.SimpleDateFormat;
import java.util.ArrayList;
import java.util.Date;
import java.util.HashMap;
import java.util.Locale;
import org.json.JSONArray;
import org.json.JSONException;
import org.json.JSONObject;

/** The forms whose records go to the base in files. */
final class FormCards {
	static final int FETCH = 3, HAND_OVER = 4;
	private static final String TAG = "SiebenLink", ASKED = "asked";
	private final MainActivity screen;
	private final LinearLayout cards;
	private String shown;
	/** The form ODK Collect is asked about; kept when Android closes the screen. */
	private String asked = "";
	/** Finished records that ODK Collect still has, for each form. */
	private HashMap<String, Integer> inCollect = new HashMap<>();

	FormCards(MainActivity screen, Bundle saved) {
		this.screen = screen;
		cards = Look.column(screen);
		if (saved != null) asked = saved.getString(ASKED, "");
	}

	LinearLayout view() {
		return cards;
	}

	void save(Bundle state) {
		state.putString(ASKED, asked);
	}

	private String words(int id, Object... values) {
		return screen.getString(id, values);
	}

	/** Shows the forms again when something changed. */
	void refresh() {
		String now = Native.forms();
		if (!now.equals(shown)) Reminder.show(screen);
		if (now.equals(shown)) return;
		shown = now;
		cards.removeAllViews();
		ArrayList<JSONObject> forms = list(now);
		if (forms.isEmpty()) {
			cards.addView(Look.text(screen, words(R.string.how), 16, Color.DKGRAY));
		}
		for (JSONObject form : forms) {
			try {
				card(form);
			} catch (JSONException e) {
				Log.e(TAG, "form", e);
			}
		}
	}

	/** ODK Collect may have got or lost a form, or finished records. */
	void lookAgain() {
		shown = null;
		if (Collect.start(screen) == null) return;
		new Thread(() -> {
			HashMap<String, Integer> found = new HashMap<>();
			try {
				for (JSONObject form : list(Native.forms())) {
					String id = form.optString("id");
					found.put(id, Collect.finished(screen, id).length);
				}
			} catch (RuntimeException e) {
				// not set up yet: Fill in a record says what to do
				Log.w(TAG, "finished", e);
			}
			screen.runOnUiThread(() -> {
				inCollect = found;
				shown = null;
			});
		}, "look").start();
	}

	static ArrayList<JSONObject> list(String state) {
		ArrayList<JSONObject> forms = new ArrayList<>();
		try {
			JSONArray all = new JSONObject(state).optJSONArray("forms");
			for (int i = 0; all != null && i < all.length(); i++) {
				forms.add(all.getJSONObject(i));
			}
		} catch (JSONException e) {
			Log.e(TAG, "forms", e);
		}
		return forms;
	}

	private void card(JSONObject form) throws JSONException {
		String id = form.getString("id"), title = form.optString("title", id);
		TextView name = Look.text(screen, title, 20, Color.BLACK);
		name.setTypeface(Typeface.DEFAULT_BOLD);
		name.setOnLongClickListener(v -> {
			askToRemove(id, title);
			return true;
		});
		cards.addView(name);
		if (form.has("wrong")) {
			cards.addView(Look.text(screen, form.getString("wrong"), 16, Look.WARN));
			return;
		}
		int waiting = form.getInt("waiting"), arrived = form.getInt("arrived");
		Integer finished = inCollect.get(id);
		if (finished != null && finished > 0) {
			String there = words(R.string.in_collect, finished);
			cards.addView(Look.text(screen, there, 16, Look.WARN));
		}
		if (waiting > 0) {
			cards.addView(Look.text(screen, words(R.string.waiting, waiting), 16, Look.WARN));
		}
		if (arrived > 0) {
			cards.addView(Look.text(screen, words(R.string.arrived, arrived), 16, Look.GOOD));
		}
		String last = form.getString("last");
		if (waiting > 0 && !last.isEmpty()) {
			String sent = words(R.string.last_file, date(last));
			cards.addView(Look.text(screen, sent, 14, Color.DKGRAY));
		}
		cards.addView(Look.button(screen, R.string.fill_in, v -> fillIn(form)));
		cards.addView(Look.button(screen, R.string.send, v -> send(form)));
		cards.addView(Look.text(screen, words(R.string.sent_means), 14, Color.DKGRAY));
	}

	/** 20261227_1530, as in the file's name, for people to read. */
	private static String date(String stamp) {
		return stamp.replaceFirst("(....)(..)(..)_(..)(..)", "$1-$2-$3 $4:$5");
	}

	private void askToRemove(String id, String title) {
		new AlertDialog.Builder(screen)
			.setMessage(words(R.string.remove_form, title))
			.setPositiveButton(R.string.remove, (d, w) -> {
				String wrong = Native.forget(id);
				if (!wrong.isEmpty()) tell(wrong);
				refresh();
			})
			.setNegativeButton(android.R.string.cancel, null)
			.show();
	}

	void tell(String words) {
		new AlertDialog.Builder(screen)
			.setMessage(words)
			.setPositiveButton(android.R.string.ok, null)
			.show();
	}

	/** What a file from the base did. */
	void opened(String answer) {
		refresh();
		try {
			JSONObject result = new JSONObject(answer);
			if (result.has("wrong")) {
				tell(result.getString("wrong"));
			} else if (result.has("arrived")) {
				tell(words(R.string.receipt, result.getInt("arrived"),
					result.getString("title")));
			} else {
				JSONObject form = find(result.getString("form"));
				if (form != null) fillIn(form);
			}
		} catch (JSONException e) {
			Log.e(TAG, "opened", e);
		}
	}

	private static JSONObject find(String id) {
		for (JSONObject form : list(Native.forms())) {
			if (id.equals(form.optString("id"))) return form;
		}
		return null;
	}

	/** Open the form in ODK Collect; when it is not there yet, bring it first. */
	private void fillIn(JSONObject form) {
		withCollect(() -> {
			String id = form.optString("id");
			long there = Collect.form(screen, id, form.optString("hash"));
			if (there >= 0) {
				screen.startActivity(Collect.fillIn(there));
				return;
			}
			asked = id;
			ask(Collect.fetch(id, form.optString("url")), FETCH);
		});
	}

	/** ODK Collect may be missing, or never opened. Both are said. */
	private void withCollect(Runnable work) {
		if (Collect.start(screen) == null) {
			tell(words(R.string.no_collect));
			return;
		}
		if (!LinkService.running) LinkService.start(screen);
		try {
			work.run();
		} catch (ActivityNotFoundException | SecurityException e) {
			Log.w(TAG, "collect", e);
			tell(words(R.string.old_collect));
		} catch (RuntimeException e) {
			Log.w(TAG, "collect", e);
			new AlertDialog.Builder(screen)
				.setMessage(R.string.new_collect)
				.setPositiveButton(R.string.collect, (d, w) -> screen.openCollect())
				.show();
		}
	}

	/** Send ODK Collect to this app, but only when this app listens: another
	 *  one that took the address must not get the records. */
	private void ask(Intent intent, int request) {
		new Thread(() -> {
			for (int i = 0; i < 30 && !Native.serving(); i++) SystemClock.sleep(100);
			boolean ready = Native.serving();
			screen.runOnUiThread(() -> {
				if (ready) {
					withCollect(() -> screen.startActivityForResult(intent, request));
				} else {
					tell(words(R.string.not_there));
				}
			});
		}, "ask").start();
	}

	private void send(JSONObject form) {
		if (form.optString("name").isEmpty()) {
			askName(form);
			return;
		}
		if (Collect.start(screen) == null && form.optInt("waiting") > 0) {
			// what is here already can go without ODK Collect
			share(form);
			return;
		}
		asked = form.optString("id");
		withCollect(() -> {
			long[] finished = Collect.finished(screen, asked);
			if (finished.length == 0) {
				share(form);
				return;
			}
			ask(Collect.handOver(finished, form.optString("url")), HAND_OVER);
		});
	}

	private void askName(JSONObject form) {
		EditText name = new EditText(screen);
		name.setSingleLine();
		name.setInputType(InputType.TYPE_CLASS_TEXT | InputType.TYPE_TEXT_FLAG_CAP_WORDS);
		new AlertDialog.Builder(screen)
			.setTitle(R.string.who)
			.setMessage(R.string.who_why)
			.setView(name)
			.setPositiveButton(R.string.go_on, (d, w) -> {
				String text = name.getText().toString().trim();
				if (text.isEmpty()) return;
				String wrong = Native.call(text);
				JSONObject named = find(form.optString("id"));
				if (!wrong.isEmpty() || named == null) {
					tell(wrong);
				} else {
					send(named);
				}
			})
			.setNegativeButton(android.R.string.cancel, null)
			.show();
	}

	/** ODK Collect is done, well or not: look what it did. */
	void back(int request) {
		lookAgain();
		JSONObject form = find(asked);
		if (form == null) return;
		if (request == FETCH) {
			withCollect(() -> {
				String hash = form.optString("hash");
				boolean there = Collect.form(screen, asked, hash) >= 0;
				tell(words(there ? R.string.form_there : R.string.form_missing));
			});
			return;
		}
		withCollect(() -> {
			int left = Collect.finished(screen, asked).length;
			if (left == 0) {
				share(form);
				return;
			}
			new AlertDialog.Builder(screen)
				.setMessage(words(R.string.left_there, left))
				.setPositiveButton(R.string.go_on, (d, w) -> share(form))
				.show();
		});
	}

	/** Make the locked file, and let the person choose how to send it. */
	private void share(JSONObject form) {
		File folder = ShareProvider.folder(screen);
		String stamp = new SimpleDateFormat("yyyyMMdd_HHmm", Locale.ROOT).format(new Date());
		new Thread(() -> {
			String made = Native.make(form.optString("id"), folder.getPath(), stamp);
			screen.runOnUiThread(() -> made(made));
		}, "make").start();
	}

	private void made(String answer) {
		refresh();
		try {
			JSONObject result = new JSONObject(answer);
			if (result.has("wrong")) {
				tell(result.getString("wrong"));
				return;
			}
			JSONArray files = result.getJSONArray("files");
			if (files.length() == 0) {
				tell(words(R.string.nothing_to_send));
				return;
			}
			ArrayList<Uri> all = new ArrayList<>();
			for (int i = 0; i < files.length(); i++) {
				all.add(ShareProvider.address(new File(files.getString(i)).getName()));
			}
			choose(all, result.getInt("records"));
		} catch (JSONException e) {
			Log.e(TAG, "made", e);
		}
	}

	private void choose(ArrayList<Uri> files, int records) {
		boolean one = files.size() == 1;
		Intent send = new Intent(one ? Intent.ACTION_SEND : Intent.ACTION_SEND_MULTIPLE)
			.setType("application/octet-stream")
			.addFlags(Intent.FLAG_GRANT_READ_URI_PERMISSION);
		if (one) {
			send.putExtra(Intent.EXTRA_STREAM, files.get(0));
		} else {
			send.putParcelableArrayListExtra(Intent.EXTRA_STREAM, files);
		}
		ClipData clip = ClipData.newRawUri("", files.get(0));
		for (Uri file : files.subList(1, files.size())) {
			clip.addItem(new ClipData.Item(file));
		}
		send.setClipData(clip);
		// this app opens such files too, but only the base's
		ComponentName[] own = {screen.getComponentName()};
		screen.startActivity(Intent.createChooser(send, words(R.string.send_how, records))
			.putExtra(Intent.EXTRA_EXCLUDE_COMPONENTS, own));
	}
}
