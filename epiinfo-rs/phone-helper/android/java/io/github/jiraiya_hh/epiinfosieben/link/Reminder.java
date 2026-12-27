package io.github.jiraiya_hh.epiinfosieben.link;

import android.app.Notification;
import android.app.NotificationChannel;
import android.app.NotificationManager;
import android.app.PendingIntent;
import android.content.Context;
import android.content.Intent;
import org.json.JSONObject;

/** The note on the phone while the base has not confirmed all records. ODK
 *  Collect calls them sent as soon as this app has them. */
final class Reminder {
	private static final int NOTE = 2;
	private static final String CHANNEL = "waiting";
	private static int saidFresh = -1, saidWaiting = -1;

	private Reminder() {}

	/** Says how it stands, when that has changed. It stays when this app is
	 *  turned off, and goes when the last receipt is opened. */
	static synchronized void show(Context context) {
		int fresh = 0, waiting = 0;
		String state = Native.forms();
		if (state.contains("\"wrong\"") && !state.contains("\"forms\"")) return;
		for (JSONObject form : FormCards.list(state)) {
			fresh += form.optInt("fresh");
			waiting += form.optInt("waiting");
		}
		if (fresh == saidFresh && waiting == saidWaiting) return;
		boolean more = saidFresh >= 0 && fresh > saidFresh;
		saidFresh = fresh;
		saidWaiting = waiting;
		NotificationManager manager = context.getSystemService(NotificationManager.class);
		if (waiting == 0) {
			manager.cancel(NOTE);
			return;
		}
		manager.createNotificationChannel(new NotificationChannel(CHANNEL,
			context.getString(R.string.reminders), NotificationManager.IMPORTANCE_DEFAULT));
		manager.notify(NOTE, note(context, fresh, waiting, more));
	}

	/** Never "sent": only the receipt proves that the base has them. */
	private static Notification note(Context context, int fresh, int waiting, boolean more) {
		String title = fresh > 0 ? context.getString(R.string.fresh, fresh)
			: context.getString(R.string.no_receipt, waiting);
		String words = context.getString(
			fresh > 0 ? R.string.fresh_more : R.string.no_receipt_more);
		PendingIntent open = PendingIntent.getActivity(context, 0,
			new Intent(context, MainActivity.class), PendingIntent.FLAG_IMMUTABLE);
		return new Notification.Builder(context, CHANNEL)
			.setSmallIcon(R.drawable.note)
			.setContentTitle(title)
			.setContentText(words)
			.setStyle(new Notification.BigTextStyle().bigText(words))
			.setContentIntent(open)
			.setOnlyAlertOnce(!more)
			.build();
	}
}
