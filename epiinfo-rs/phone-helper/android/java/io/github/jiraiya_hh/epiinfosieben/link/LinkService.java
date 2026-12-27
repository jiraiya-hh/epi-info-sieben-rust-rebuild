package io.github.jiraiya_hh.epiinfosieben.link;

import android.app.Notification;
import android.app.NotificationChannel;
import android.app.NotificationManager;
import android.app.PendingIntent;
import android.app.Service;
import android.content.Context;
import android.content.Intent;
import android.content.pm.ServiceInfo;
import android.net.ConnectivityManager;
import android.net.LinkProperties;
import android.net.Network;
import android.os.Build;
import android.os.Handler;
import android.os.IBinder;
import android.os.Looper;
import java.io.File;
import java.util.concurrent.ExecutorService;
import java.util.concurrent.Executors;

/** Is there for ODK Collect while that is in front, and reminds of records the
 *  base does not have. */
public class LinkService extends Service {
	private static final String STOP = "stop", CHANNEL = "link";
	private static final int LOOK_EVERY = 5000;
	private final Handler clock = new Handler(Looper.getMainLooper());
	/** Why the lines could not be opened; empty when all is well. */
	static volatile String trouble = "";
	static volatile boolean running;
	/** One after the other: turned off and on at once, off must not come last. */
	static final ExecutorService ORDER = Executors.newSingleThreadExecutor();

	private final ConnectivityManager.NetworkCallback networks =
		new ConnectivityManager.NetworkCallback() {
			@Override
			public void onAvailable(Network network) {
				Native.networkChanged();
			}

			@Override
			public void onLinkPropertiesChanged(Network network, LinkProperties now) {
				Native.networkChanged();
			}
		};

	static void start(Context context) {
		context.startForegroundService(new Intent(context, LinkService.class));
	}

	@Override
	public IBinder onBind(Intent intent) {
		return null;
	}

	@Override
	public void onCreate() {
		super.onCreate();
		running = true;
		String file = new File(getFilesDir(), "codes.json").getPath();
		String forms = new File(getFilesDir(), "forms").getPath();
		ORDER.execute(() -> {
			String serving = Native.serve(forms);
			String lines = Native.start(getApplicationContext(), file);
			trouble = (serving + "\n" + lines).trim();
			Native.tryAll();
		});
		clock.post(this::look);
		getSystemService(ConnectivityManager.class)
			.registerDefaultNetworkCallback(networks);
	}

	@Override
	public int onStartCommand(Intent intent, int flags, int id) {
		if (Build.VERSION.SDK_INT >= 29) {
			startForeground(1, notification(),
				ServiceInfo.FOREGROUND_SERVICE_TYPE_DATA_SYNC);
		} else {
			startForeground(1, notification());
		}
		if (intent != null && STOP.equals(intent.getAction())) stopSelf();
		return START_NOT_STICKY;
	}

	@Override
	public void onDestroy() {
		running = false;
		clock.removeCallbacksAndMessages(null);
		getSystemService(ConnectivityManager.class).unregisterNetworkCallback(networks);
		ORDER.execute(Native::stop);
		super.onDestroy();
	}

	/** ODK Collect hands records over when it likes: look for them. */
	private void look() {
		Reminder.show(this);
		clock.postDelayed(this::look, LOOK_EVERY);
	}

	private Notification notification() {
		NotificationManager manager = getSystemService(NotificationManager.class);
		manager.createNotificationChannel(new NotificationChannel(CHANNEL,
			getString(R.string.app), NotificationManager.IMPORTANCE_LOW));
		PendingIntent open = PendingIntent.getActivity(this, 0,
			new Intent(this, MainActivity.class), PendingIntent.FLAG_IMMUTABLE);
		PendingIntent stop = PendingIntent.getService(this, 1,
			new Intent(this, LinkService.class).setAction(STOP),
			PendingIntent.FLAG_IMMUTABLE);
		return new Notification.Builder(this, CHANNEL)
			.setSmallIcon(R.drawable.note)
			.setContentTitle(getString(R.string.is_on))
			.setContentText(getString(R.string.send_now))
			.setContentIntent(open)
			.addAction(new Notification.Action.Builder(
				null, getString(R.string.turn_off), stop).build())
			.build();
	}
}
