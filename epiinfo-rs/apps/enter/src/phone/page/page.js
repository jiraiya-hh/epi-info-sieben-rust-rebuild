// Fill in, send, and say "the base has it" only when it has.
//
// Until a record is sent its answers are also in the tab's own memory
// (sessionStorage): an iPhone loads a page again when it needs room, for
// instance while the camera is open. They go when the record is sent or the
// tab is closed. Photos are not in it.
"use strict";

/// How long to wait for the base's answer: photos on a slow Wi-Fi.
const PATIENCE = 180000;

const at = (id) => document.getElementById(id);

/// The tab's memory. Some browsers refuse it; then the page works without.
const memory = {
	get(key) {
		try {
			return JSON.parse(sessionStorage.getItem(key));
		} catch (e) {
			console.warn(e);
			return null;
		}
	},
	set(key, value) {
		try {
			sessionStorage.setItem(key, JSON.stringify(value));
		} catch (e) {
			console.warn(e);
		}
	},
};

/// Random bytes as hex (the browser's own randomUUID needs https).
function randomHex(n) {
	return [...crypto.getRandomValues(new Uint8Array(n))]
		.map((b) => b.toString(16).padStart(2, "0")).join("");
}

function newId() {
	const hex = randomHex(16);
	const parts = [hex.slice(0, 8), hex.slice(8, 12), `4${hex.slice(13, 16)}`, `a${hex.slice(17, 20)}`];
	return [...parts, hex.slice(20)].join("-");
}

class Page {
	constructor(form, words) {
		this.form = form;
		this.words = words;
		this.sent = 0;
		this.sending = false;
		this.key = `record ${form.id}`;
		const before = memory.get(`last ${form.id}`) || {};
		form.last = before.answers || {};
		/// Tells this device from others in Enter's list; made for this tab.
		this.device = before.device || randomHex(8);
	}

	open() {
		document.title = at("title").textContent = this.form.title;
		at("about").textContent = this.words.about;
		at("send").textContent = this.words.send;
		at("another").textContent = this.words.another;
		at("questions").append(...this.form.body);
		// the Enter key must not send a record that is half filled in
		at("form").addEventListener("submit", (event) => event.preventDefault());
		at("send").addEventListener("click", () => this.send());
		at("another").addEventListener("click", () => this.begin(null));
		addEventListener("beforeunload", (event) => {
			if (this.touched) {
				event.preventDefault();
			}
		});
		this.begin(memory.get(this.key));
	}

	/// A new record, or the one that was here before the page was loaded again.
	begin(kept) {
		this.id = kept ? kept.id : newId();
		/// What was sent when no answer came: the base may have it.
		this.tried = kept ? kept.tried : null;
		this.touched = Boolean(kept);
		const answers = kept ? { ...kept.answers } : null;
		let lostPhoto = false;
		for (const question of this.form.questions.values()) {
			if (answers && question.kind === "binary" && answers[question.name]) {
				answers[question.name] = "";
				lostPhoto = true;
			}
		}
		this.form.begin(answers);
		at("done").hidden = true;
		at("form").hidden = false;
		at("about").hidden = false;
		at("result").textContent = lostPhoto ? this.words.photo_again : "";
		scrollTo(0, 0);
	}

	keep() {
		this.touched = true;
		const answers = {};
		for (const question of this.form.questions.values()) {
			answers[question.name] = question.text;
		}
		memory.set(this.key, { id: this.id, tried: this.tried, answers });
	}

	async send() {
		if (this.sending) {
			return;
		}
		this.sending = true;
		at("send").disabled = true;
		at("send").textContent = this.words.sending;
		at("result").textContent = "";
		try {
			await Promise.all([...this.form.questions.values()].map((q) => q.busy).filter(Boolean));
			// the clock has gone on since the last answer
			this.form.settle();
			const faults = this.form.faults();
			if (faults.length > 0) {
				at("result").textContent = filled(this.words.faults, { n: faults.length });
				faults[0].box.scrollIntoView({ block: "center" });
				faults[0].box.querySelector("input:not([hidden]), textarea")?.focus({ preventScroll: true });
				return;
			}
			at("questions").disabled = true;
			await this.post();
		} catch (e) {
			// no answer: the base may have the record or not. Sent again
			// it has the same number, so it cannot be there twice.
			console.warn(e);
			at("result").textContent = this.words.no_answer;
		} finally {
			this.sending = false;
			at("questions").disabled = false;
			at("send").disabled = false;
			at("send").textContent = this.words.send;
		}
	}

	async post() {
		const record = this.form.record(this.id);
		const body = new FormData();
		body.append("xml_submission_file", new Blob([record], { type: "text/xml" }), "record.xml");
		this.form.photos().forEach(([name, photo]) => body.append(name, photo, name));
		const first = this.tried;
		this.tried = first || record;
		this.keep();
		const patience = new AbortController();
		const timer = setTimeout(() => patience.abort(), PATIENCE);
		try {
			const to = `submission?deviceID=${this.device}`;
			const answer = await fetch(to, { method: "POST", body, signal: patience.signal });
			const said = await answer.json();
			if (answer.status !== 201) {
				// refused, so nothing of it was saved
				this.tried = first;
				this.keep();
				at("result").textContent = filled(this.words.refused, { why: said.error });
				return;
			}
			this.finish(said, first !== null && first !== record);
		} finally {
			clearTimeout(timer);
		}
	}

	/// The base has it. `corrected`: answers changed after a first try. If
	/// that one had arrived, the base kept it and not the corrections.
	finish(said, corrected) {
		this.sent += 1;
		this.touched = false;
		const answers = {};
		for (const question of this.form.questions.values()) {
			if (question.repeats) {
				answers[question.name] = question.shown ? question.text : "";
			}
		}
		this.form.last = answers;
		memory.set(`last ${this.form.id}`, { answers, device: this.device });
		memory.set(this.key, null);
		const notes = !said.new && corrected ? [this.words.first_kept] : [];
		at("done-words").textContent = this.words.has_it;
		at("done-notes").replaceChildren(...[...notes, ...said.problems]
			.map((note) => make("li", { textContent: note })));
		at("done-count").textContent = filled(this.words.count, { n: this.sent });
		at("form").hidden = true;
		at("about").hidden = true;
		at("done").hidden = false;
		at("done").focus();
		scrollTo(0, 0);
	}
}

/// Whether this record was begun here, before the page was loaded again.
const CHOSEN = "fill in here";

/// An Android phone goes to the app, which keeps the records; filling in
/// here stays possible.
function choose(words) {
	const show = (id, text) => {
		at(id).textContent = text;
	};
	show("about", words.why_app);
	show("open-app", words.open_app);
	show("get-app", words.get_app);
	show("in-browser", words.in_browser);
	// Android opens the app by this address, or the page to get it
	const instead = encodeURIComponent(at("get-app").href);
	at("open-app").href = `intent://${location.host}${location.pathname}#Intent;scheme=sieben;`
		+ `package=io.github.jiraiya_hh.epiinfosieben.collect;S.browser_fallback_url=${instead};end`;
	at("choice").hidden = false;
	return new Promise((chosen) => {
		at("in-browser").addEventListener("click", () => {
			memory.set(CHOSEN, true);
			at("choice").hidden = true;
			chosen();
		});
	});
}

async function start() {
	const got = async (name) => {
		const answer = await fetch(name);
		if (!answer.ok) {
			throw new Error((await answer.json()).error);
		}
		return answer;
	};
	const words = await (await got("words.json")).json();
	if (/Android/.test(navigator.userAgent) && !memory.get(CHOSEN)) {
		await choose(words);
	}
	const xml = await (await got("form.xml")).text();
	const page = new Page(new PhoneForm(xml, words, () => page.keep()), words);
	page.open();
}

start().catch((e) => {
	at("about").textContent = e.message;
});
