// The phone form as questions on a page: reads the same form ODK Collect
// gets, shows it, and keeps the answers. page.js sends them.
"use strict";

/// Choices beyond this get a search box, as in the app.
const FEW = 15;
/// Found choices shown at one time.
const SHOWN = 50;
/// A photo's longer side, as the app makes it.
const PIXELS = 2048;

function make(tag, given = {}, ...inside) {
	const made = Object.assign(document.createElement(tag), given);
	made.append(...inside);
	return made;
}

/// The words of `text` with its {places} filled in.
function filled(text, places) {
	return text.replace(/\{(\w+)\}/g, (all, name) => places[name] ?? all);
}

class Question {
	constructor(bind) {
		const rule = (name) => {
			const code = bind.getAttribute(name);
			return code === null ? null : readRule(code);
		};
		this.name = bind.getAttribute("nodeset").slice("/data/".length);
		this.kind = bind.getAttribute("type");
		this.relevant = rule("relevant");
		this.calculate = rule("calculate");
		this.check = rule("constraint");
		this.checkWords = bind.getAttribute("jr:constraintMsg");
		// limits that begin at 0 or above need no minus on the keys
		this.positive = /^\. >= [\d.]/.test(bind.getAttribute("constraint") || "");
		this.phone = (bind.getAttribute("constraint") || "").startsWith("regex(");
		this.locked = bind.getAttribute("readonly") === "true()";
		this.required = bind.getAttribute("required") === "true()";
		this.start = null;
		this.text = "";
		this.shown = true;
		/// Something given that is no answer (half a place, a broken photo).
		this.unfinished = false;
		/// Shows `text` again after something else changed it.
		this.show = () => {};
	}
}

class PhoneForm {
	/// `words`: the page's texts. `changed`: called after each answer.
	constructor(xml, words, changed) {
		const read = new DOMParser().parseFromString(xml, "text/xml");
		if (read.querySelector("parsererror")) {
			throw new Error(words.unreadable);
		}
		const all = (tag) => [...read.getElementsByTagNameNS("*", tag)];
		const data = all("data")[0];
		this.id = data.getAttribute("id");
		this.version = data.getAttribute("version");
		this.title = all("title")[0].textContent;
		this.words = words;
		this.changed = changed;
		this.questions = new Map();
		for (const bind of all("bind").filter((b) => !b.getAttribute("jr:preload"))) {
			const question = new Question(bind);
			this.questions.set(question.name, question);
		}
		for (const start of all("setvalue")) {
			const name = start.getAttribute("ref").slice("/data/".length);
			const code = start.getAttribute("value");
			this.questions.get(name).start = readRule(code);
			this.questions.get(name).repeats = code.includes("__last-saved");
		}
		this.lists = new Map(all("instance").filter((i) => i.id.startsWith("list_"))
			.map((list) => [list.id, [...list.getElementsByTagNameNS("*", "item")]
				.map((item) => [...item.children].map((part) => part.textContent))]));
		/// Pages and groups: hidden while nothing in them is shown.
		this.groups = [];
		/// Earlier answers shown again inside a label.
		this.repeated = [];
		/// Answers in the record before this one.
		this.last = {};
		this.body = [...all("body")[0].children].map((e) => this.part(e, 2));
	}

	// What the rules ask for.

	answers(own) {
		const value = (question) => typed(question.shown ? question.text : "", question.kind);
		return {
			get: (name) => {
				const question = this.questions.get(name);
				if (question === undefined) {
					throw new Error(`no question ${name}`);
				}
				return value(question);
			},
			own: () => value(own),
			last: (name) => typed(this.last[name] || "", this.questions.get(name).kind),
		};
	}

	/// A new record; `kept`: answers from before the page was loaded again.
	begin(kept) {
		for (const question of this.questions.values()) {
			question.text = "";
			question.shown = true;
			question.unfinished = false;
			question.photo = null;
			question.busy = null;
			this.say(question, "");
		}
		for (const question of this.questions.values()) {
			if (kept) {
				question.text = kept[question.name] || "";
			} else if (question.start) {
				question.text = toText(question.start(this.answers(question)));
			}
		}
		this.settle();
		this.questions.forEach((question) => question.show());
	}

	/// Work out what follows from the answers, until nothing changes. The
	/// form has no circles (rules.rs), so it ends within one round for each
	/// question.
	settle() {
		const answers = this.answers();
		const round = () => [...this.questions.values()].filter((question) => {
			const was = [question.text, question.shown];
			if (question.relevant) {
				question.shown = toBoolean(question.relevant(answers));
			}
			if (question.calculate) {
				question.text = toText(question.calculate(answers));
			}
			if (question.narrow && !question.narrow()) {
				question.text = "";
			}
			const changed = question.text !== was[0] || question.shown !== was[1];
			if (question.text !== was[0]) {
				question.show();
			}
			return changed;
		}).length;
		for (let left = this.questions.size + 1; left > 0 && round() > 0; left -= 1);
		for (const question of this.questions.values()) {
			if (question.box) {
				question.box.hidden = !question.shown;
			}
		}
		for (const { element, inside } of this.groups) {
			element.hidden = !inside.some((part) => !part.hidden);
		}
		for (const { element, name } of this.repeated) {
			element.textContent = this.reading(this.questions.get(name));
		}
	}

	/// An answer as a person reads it.
	reading(question) {
		if (!question.shown) {
			return "";
		}
		const choice = (question.choices || []).find(([value]) => value === question.text);
		return choice ? choice[1] : question.text.replace("T", question.kind === "dateTime" ? " " : "T");
	}

	/// What is wrong with an answer; empty when nothing is.
	fault(question) {
		if (!question.shown || question.locked) {
			return "";
		}
		if (question.unfinished || (question.input && question.input.validity.badInput)) {
			return this.words[question.kind] || this.words.unfinished;
		}
		if (question.text === "") {
			return question.required ? this.words.needed : "";
		}
		if (question.check && !toBoolean(question.check(this.answers(question)))) {
			return question.checkWords;
		}
		return "";
	}

	say(question, fault) {
		if (question.error) {
			question.error.textContent = fault;
			question.box.classList.toggle("wrong", fault !== "");
		}
	}

	/// The questions with a fault, each told so on the page.
	faults() {
		return [...this.questions.values()].filter((question) => {
			const fault = this.fault(question);
			this.say(question, fault);
			return fault !== "";
		});
	}

	/// The record as ODK Collect would send it. A hidden question's answer
	/// is not in it.
	record(instance) {
		const safe = (text) => text
			// characters XML does not allow
			.replace(/[\u0000-\u0008\u000b\u000c\u000e-\u001f\ufffe\uffff]/g, "")
			.replace(/&/g, "&amp;").replace(/</g, "&lt;").replace(/>/g, "&gt;");
		const answers = [...this.questions.values()]
			.filter((q) => q.shown && q.text !== "")
			.map((q) => `<${q.name}>${safe(q.text.trim())}</${q.name}>`)
			.join("");
		return `<data id="${this.id}" version="${this.version}" xmlns:orx="http://openrosa.org/xforms">${answers}`
			+ `<orx:meta><orx:instanceID>uuid:${instance}</orx:instanceID></orx:meta></data>`;
	}

	// The page.

	/// One element of the form's body: a page, a group or a question.
	part(element, level) {
		const labelled = [...element.children].find((e) => e.localName === "label");
		if (element.localName === "group") {
			const inside = [...element.children].filter((e) => e !== labelled)
				.map((e) => this.part(e, Math.min(level + 1, 6)));
			const title = make(`h${level}`, { textContent: labelled.textContent });
			const made = make("section", {}, title, ...inside);
			this.groups.push({ element: made, inside });
			return made;
		}
		const question = this.questions.get(element.getAttribute("ref").slice("/data/".length));
		const label = this.label(labelled);
		if (question.locked && !question.calculate && !question.start) {
			question.box = make("p", { className: "note" }, label);
			return question.box;
		}
		return this.box(question, label, element);
	}

	label(element) {
		const made = make("span");
		for (const piece of element.childNodes) {
			if (piece.localName === "output") {
				const again = make("strong");
				const name = piece.getAttribute("value").slice("/data/".length);
				this.repeated.push({ element: again, name });
				made.append(again);
			} else {
				made.append(piece.textContent);
			}
		}
		return made;
	}

	/// A question's box: its words, its answer, and what is wrong with it.
	box(question, label, element) {
		if (question.required) {
			label.append(" ", make("span", { className: "needed", textContent: `(${this.words.required})` }));
		}
		label.id = `label-${question.name}`;
		question.head = make("div", { className: "head" }, label);
		question.error = make("p", { className: "error", id: `error-${question.name}` });
		question.error.setAttribute("role", "alert");
		question.box = make("div", { className: "question" }, question.head);
		question.box.setAttribute("role", "group");
		question.box.setAttribute("aria-labelledby", label.id);
		question.box.setAttribute("aria-describedby", question.error.id);
		question.box.append(...this.answer(question, element), question.error);
		// a fault is told when the person leaves the question, not while typing
		question.box.addEventListener("change", () => this.say(question, this.fault(question)));
		return question.box;
	}

	set(question, text, unfinished = false) {
		question.text = text;
		question.unfinished = unfinished;
		this.settle();
		this.changed();
	}

	answer(question, element) {
		if (question.locked) {
			const made = make("output");
			question.show = () => {
				made.textContent = this.reading(question);
			};
			return [made];
		}
		if (element.localName === "select1") {
			return this.choose(question, element);
		}
		if (element.localName === "upload") {
			return this.photo(question);
		}
		if (question.kind === "geopoint") {
			return this.place(question);
		}
		return [this.typing(question, element.getAttribute("appearance") === "multiline")];
	}

	typing(question, large) {
		const types = { decimal: "number", date: "date", dateTime: "datetime-local", time: "time" };
		const made = make(large ? "textarea" : "input", { autocomplete: "off" });
		made.setAttribute("aria-labelledby", `label-${question.name}`);
		if (!large) {
			made.type = question.phone ? "tel" : types[question.kind] || "text";
		}
		if (made.type === "number") {
			made.step = "any";
			made.inputMode = question.positive ? "decimal" : "";
			// a turn of the wheel must not change an answer
			made.addEventListener("wheel", () => made.blur(), { passive: true });
		} else if (question.kind === "date" || question.kind === "dateTime") {
			made.max = question.kind === "date" ? "9999-12-31" : "9999-12-31T23:59";
		}
		question.input = made;
		made.addEventListener("input", () => this.set(question, made.value));
		question.show = () => {
			made.value = question.text;
		};
		return made;
	}

	/// Two numbers: a page without https may not ask the device where it is.
	place(question) {
		const parts = [[this.words.latitude, 90], [this.words.longitude, 180]].map(([name, most]) => {
			const made = make("input", { type: "number", step: "any", min: -most, max: most });
			made.addEventListener("wheel", () => made.blur(), { passive: true });
			return { made, label: make("label", {}, name, made) };
		});
		const inputs = parts.map((part) => part.made);
		const changed = () => {
			const right = inputs.every((i) => i.value !== "" && i.validity.valid);
			const blank = inputs.every((i) => i.value === "" && !i.validity.badInput);
			this.set(question, right ? inputs.map((i) => i.value).join(" ") : "", !right && !blank);
		};
		inputs.forEach((input) => input.addEventListener("input", changed));
		question.show = () => {
			const numbers = question.text.split(" ");
			inputs.forEach((input, k) => {
				input.value = numbers[k] || "";
			});
		};
		return [
			make("div", { className: "place" }, ...parts.map((part) => part.label)),
			make("p", { className: "quiet", textContent: this.words.no_gps }),
		];
	}

	choose(question, element) {
		const parts = (item) => ["value", "label"]
			.map((tag) => item.getElementsByTagNameNS("*", tag)[0].textContent);
		const narrowed = element.getElementsByTagNameNS("*", "itemset")[0];
		if (!narrowed) {
			question.choices = [...element.getElementsByTagNameNS("*", "item")].map(parts);
		}
		const list = make("div");
		const search = make("input", { type: "search", placeholder: this.words.search, autocomplete: "off" });
		search.setAttribute("aria-label", this.words.search);
		// searching is no answer: nothing to check yet
		search.addEventListener("change", (event) => event.stopPropagation());
		const clear = make("button", { type: "button", textContent: this.words.clear });
		clear.addEventListener("click", () => {
			search.value = "";
			this.set(question, "");
			question.show();
		});
		question.head.append(clear);
		question.show = () => this.showChoices(question, list, search, clear);
		search.addEventListener("input", question.show);
		if (narrowed) {
			this.narrow(question, narrowed.getAttribute("nodeset"));
		}
		return [search, list];
	}

	/// A list that depends on the answer to another question: `narrow`
	/// takes the choices for it, and says whether the answer is still one.
	narrow(question, code) {
		const found = /^instance\('(\w+)'\)\/root\/item\[of = \/data\/(\w+)\]$/.exec(code);
		if (!found || !this.lists.has(found[1])) {
			throw new Error(`unknown list ${code}`);
		}
		const [all, parent] = [this.lists.get(found[1]), this.questions.get(found[2])];
		let known = null;
		question.parent = parent;
		question.choices = [];
		question.narrow = () => {
			if (parent.text !== known) {
				known = parent.text;
				question.choices = all.filter(([of]) => of === known).map(([, name]) => [name, name]);
				question.show();
			}
			return question.text === "" || question.choices.some(([value]) => value === question.text);
		};
	}

	showChoices(question, list, search, clear) {
		const long = question.choices.length > FEW;
		const wanted = long ? search.value.trim().toLowerCase() : "";
		// the chosen one stays in sight whatever is searched
		const chosen = question.choices.filter(([value]) => value === question.text);
		const found = question.choices.filter(([value, label]) =>
			value !== question.text && label.toLowerCase().includes(wanted));
		const shown = long ? [...chosen, ...found.slice(0, SHOWN)] : question.choices;
		search.hidden = !long;
		clear.hidden = question.text === "";
		list.className = long ? "long" : "";
		list.replaceChildren(...shown.map(([value, label]) => {
			const input = make("input", { type: "radio", name: question.name, checked: value === question.text });
			input.addEventListener("change", () => {
				this.set(question, value);
				clear.hidden = false;
			});
			return make("label", { className: "choice" }, input, make("span", { textContent: label }));
		}));
		if (question.parent && question.choices.length === 0) {
			const parent = question.parent.head.firstChild.firstChild.textContent;
			list.append(make("p", { className: "quiet", textContent: filled(this.words.first, { question: parent }) }));
		} else if (long && found.length > SHOWN) {
			list.append(make("p", { className: "quiet", textContent: this.words.more }));
		}
	}

	photo(question) {
		const choose = make("input", { type: "file", accept: "image/*" });
		choose.setAttribute("aria-labelledby", `label-${question.name}`);
		const picture = make("img", { className: "photo", alt: "" });
		const clear = make("button", { type: "button", textContent: this.words.clear });
		question.head.append(clear);
		clear.addEventListener("click", () => {
			question.photo = null;
			this.set(question, "");
			question.show();
			this.say(question, this.fault(question));
		});
		question.show = () => {
			URL.revokeObjectURL(picture.src);
			picture.hidden = !question.photo;
			clear.hidden = !question.photo && !question.unfinished;
			if (question.photo) {
				picture.src = URL.createObjectURL(question.photo);
			} else {
				choose.value = "";
			}
		};
		const take = async (file) => {
			question.photo = await smaller(file).catch((e) => {
				console.warn(e);
				return null;
			});
			this.set(question, question.photo ? `${question.name}.jpg` : "", !question.photo);
			question.show();
			this.say(question, this.fault(question));
		};
		choose.addEventListener("change", (event) => {
			event.stopPropagation();
			if (choose.files[0]) {
				// sending waits until it is ready
				question.busy = take(choose.files[0]);
			}
		});
		return [choose, picture];
	}

	/// The photos of this record: name and file.
	photos() {
		return [...this.questions.values()]
			.filter((q) => q.shown && q.photo)
			.map((q) => [q.text, q.photo]);
	}
}

/// The photo as a JPEG of a size that is quick to send. Where it was taken,
/// which some devices write into a photo, is not in the new one.
async function smaller(file) {
	const picture = new Image();
	const from = URL.createObjectURL(file);
	try {
		picture.src = from;
		await picture.decode();
		const by = Math.min(1, PIXELS / Math.max(picture.naturalWidth, picture.naturalHeight));
		const canvas = make("canvas", {
			width: Math.round(picture.naturalWidth * by),
			height: Math.round(picture.naturalHeight * by),
		});
		canvas.getContext("2d").drawImage(picture, 0, 0, canvas.width, canvas.height);
		const made = await new Promise((ready) => canvas.toBlob(ready, "image/jpeg", 0.85));
		if (!made) {
			throw new Error("no picture");
		}
		return made;
	} finally {
		URL.revokeObjectURL(from);
	}
}
