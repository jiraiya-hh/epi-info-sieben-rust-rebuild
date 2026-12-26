package io.github.jiraiya_hh.epiinfosieben.link;

import android.content.Context;
import android.graphics.Color;
import android.view.View;
import android.widget.Button;
import android.widget.LinearLayout;
import android.widget.TextView;

/** The few pieces the screen is made of. */
final class Look {
	static final int GOOD = Color.rgb(0, 110, 50), WARN = Color.rgb(170, 60, 0);

	private Look() {}

	static int points(Context context, int n) {
		return Math.round(n * context.getResources().getDisplayMetrics().density);
	}

	static LinearLayout column(Context context) {
		LinearLayout column = new LinearLayout(context);
		column.setOrientation(LinearLayout.VERTICAL);
		return column;
	}

	static TextView text(Context context, String words, int size, int colour) {
		TextView view = new TextView(context);
		view.setText(words);
		view.setTextSize(size);
		view.setTextColor(colour);
		view.setPadding(0, points(context, 8), 0, points(context, 8));
		return view;
	}

	static Button button(Context context, int words, View.OnClickListener action) {
		Button view = new Button(context);
		view.setText(words);
		view.setTextSize(17);
		view.setAllCaps(false);
		view.setOnClickListener(action);
		return view;
	}
}
