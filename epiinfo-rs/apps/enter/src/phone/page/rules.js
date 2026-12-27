// The rules of a phone form, worked out in a browser.
//
// The browser's own XPath lacks the functions ODK added (if, today, regex),
// so this reads the language itself: exactly what expr.rs and xform.rs
// write, and nothing more. Anything unknown is an error when the form opens,
// never a guess. oracle/phone/compare-page.js compares it with Sieben.
"use strict";

const DAY = 86400000;
const WORDS = /\s*(?:(\d+(?:\.\d+)?|\.\d+)|'([^']*)'|"([^"]*)"|([a-z][a-z0-9-]*)(?=\()|(and|or|div|mod)\b|(\/[A-Za-z_][\w/]*)|(!=|<=|>=|[=<>+\-*(),.]))/y;

// A date as the clock on the wall shows it: no time zones, so that days are
// counted as Sieben counts them. `ms` is since 1970.
class Day {
	constructor(ms, time) {
		this.ms = ms;
		this.time = time;
	}

	static read(text) {
		const found = /^(\d{4})-(\d\d)-(\d\d)(?:T(\d\d):(\d\d)(?::(\d\d))?)?/.exec(text);
		if (!found) {
			return "";
		}
		const [year, month, day, hour, minute, second] = found.slice(1).map((n) => Number(n || 0));
		const ms = Date.UTC(year, month - 1, day, hour, minute, second);
		const real = new Date(ms);
		// 30 February is no day
		return real.getUTCDate() === day ? new Day(ms, found[4] !== undefined) : "";
	}

	static now() {
		const t = new Date();
		return new Day(t.getTime() - t.getTimezoneOffset() * 60000, true);
	}

	static today() {
		return new Day(Math.floor(Day.now().ms / DAY) * DAY, false);
	}

	toString() {
		return new Date(this.ms).toISOString().slice(0, this.time ? 19 : 10);
	}

	format(how) {
		const [year, month, day] = this.toString().slice(0, 10).split("-");
		const parts = { Y: year, m: month, d: day, n: Number(month), e: Number(day) };
		return how.replace(/%(.)/g, (all, letter) => {
			if (!(letter in parts)) {
				throw new Error(`unknown date format ${all}`);
			}
			return parts[letter];
		});
	}
}

function toNumber(value) {
	if (value instanceof Day) {
		return value.ms / DAY;
	}
	// Number("") is 0 in this language; a blank is not
	return typeof value === "string" && value.trim() === "" ? NaN : Number(value);
}

function toBoolean(value) {
	return typeof value === "number" ? value !== 0 && !Number.isNaN(value) : value !== "" && value !== false;
}

/// An answer as it is written in the record.
function toText(value) {
	if (typeof value === "number") {
		return Number.isFinite(value) ? String(value === 0 ? 0 : value) : "";
	}
	return String(value);
}

function same(a, b) {
	if (typeof a === "boolean" || typeof b === "boolean") {
		return toBoolean(a) === toBoolean(b);
	}
	if (typeof a === "number" || typeof b === "number" || (a instanceof Day && b instanceof Day)) {
		return toNumber(a) === toNumber(b);
	}
	return String(a) === String(b);
}

function asDate(value) {
	if (value instanceof Day || value === "") {
		return value;
	}
	return typeof value === "number" ? new Day(Math.floor(value) * DAY, false) : Day.read(value);
}

/// A half goes away from zero, as in Sieben.
function rounded(value, places) {
	const [number, by] = [toNumber(value), 10 ** toNumber(places || 0)];
	return (Math.sign(number) * Math.round(Math.abs(number) * by)) / by;
}

function translated(text, from, to) {
	const [old, fresh] = [[...from], [...to]];
	return [...toText(text)]
		.map((c) => (old.includes(c) ? fresh[old.indexOf(c)] || "" : c))
		.join("");
}

const FUNCTIONS = {
	"true": () => true,
	"false": () => false,
	"not": (x) => !toBoolean(x),
	"number": toNumber,
	"abs": (x) => Math.abs(toNumber(x)),
	"int": (x) => Math.trunc(toNumber(x)),
	"round": rounded,
	"string-length": (x) => [...toText(x)].length,
	"translate": translated,
	"regex": (x, pattern) => new RegExp(`^(?:${pattern})$`).test(toText(x)),
	"today": Day.today,
	"now": Day.now,
	"date": asDate,
	"decimal-date-time": (x) => toNumber(asDate(x)),
	"format-date": (x, how) => (asDate(x) === "" ? "" : asDate(x).format(how)),
};

// From the weakest to the strongest; `and` and `or` are not here, because
// they look at their second side only when it matters.
const OPERATORS = [
	{ "=": same, "!=": (a, b) => !same(a, b) },
	{
		"<": (a, b) => toNumber(a) < toNumber(b),
		"<=": (a, b) => toNumber(a) <= toNumber(b),
		">": (a, b) => toNumber(a) > toNumber(b),
		">=": (a, b) => toNumber(a) >= toNumber(b),
	},
	{ "+": (a, b) => toNumber(a) + toNumber(b), "-": (a, b) => toNumber(a) - toNumber(b) },
	{
		"*": (a, b) => toNumber(a) * toNumber(b),
		"div": (a, b) => toNumber(a) / toNumber(b),
		"mod": (a, b) => toNumber(a) % toNumber(b),
	},
];

function words(code) {
	const out = [];
	WORDS.lastIndex = 0;
	while (code.slice(WORDS.lastIndex).trim() !== "") {
		const at = WORDS.lastIndex;
		const found = WORDS.exec(code);
		if (!found) {
			throw new Error(`cannot read "${code.slice(at, at + 30)}"`);
		}
		const [, number, single, double, name, word, path, sign] = found;
		if (number !== undefined) {
			out.push({ kind: "value", value: Number(number) });
		} else if (single !== undefined || double !== undefined) {
			out.push({ kind: "value", value: single ?? double });
		} else if (name) {
			out.push({ kind: "call", text: name });
		} else {
			out.push(path ? { kind: "path", text: path } : { kind: "sign", text: word || sign });
		}
	}
	return out;
}

/// Reads one expression into a function of `answers`, which has
/// `get(question)`, `own()` for the dot, and `last(question)`.
class Reader {
	constructor(code) {
		this.words = words(code);
		this.at = 0;
	}

	is(sign) {
		const next = this.words[this.at];
		return next !== undefined && next.kind === "sign" && next.text === sign;
	}

	take(sign) {
		if (!this.is(sign)) {
			return false;
		}
		this.at += 1;
		return true;
	}

	must(sign) {
		if (!this.take(sign)) {
			throw new Error(`"${sign}" is missing`);
		}
	}

	whole() {
		const read = this.either();
		if (this.at < this.words.length) {
			throw new Error("something is left over at the end");
		}
		return read;
	}

	either() {
		let left = this.all();
		while (this.take("or")) {
			const [a, b] = [left, this.all()];
			left = (answers) => toBoolean(a(answers)) || toBoolean(b(answers));
		}
		return left;
	}

	all() {
		let left = this.operators(0);
		while (this.take("and")) {
			const [a, b] = [left, this.operators(0)];
			left = (answers) => toBoolean(a(answers)) && toBoolean(b(answers));
		}
		return left;
	}

	operators(level) {
		if (level === OPERATORS.length) {
			return this.single();
		}
		let left = this.operators(level + 1);
		for (;;) {
			const sign = Object.keys(OPERATORS[level]).find((s) => this.take(s));
			if (sign === undefined) {
				return left;
			}
			const [a, b, work] = [left, this.operators(level + 1), OPERATORS[level][sign]];
			left = (answers) => work(a(answers), b(answers));
		}
	}

	single() {
		if (this.take("-")) {
			const inner = this.single();
			return (answers) => -toNumber(inner(answers));
		}
		if (this.take("(")) {
			const inner = this.either();
			this.must(")");
			return inner;
		}
		if (this.take(".")) {
			return (answers) => answers.own();
		}
		const word = this.words[this.at];
		this.at += 1;
		if (word === undefined || word.kind === "sign") {
			throw new Error("a value is missing");
		}
		if (word.kind === "value") {
			return () => word.value;
		}
		if (word.kind === "path") {
			const question = this.question(word.text);
			return (answers) => answers.get(question);
		}
		return this.call(word.text);
	}

	question(path) {
		if (!/^\/data\/\w+$/.test(path)) {
			throw new Error(`unknown place ${path}`);
		}
		return path.slice("/data/".length);
	}

	call(name) {
		const given = [];
		this.must("(");
		while (!this.is(")")) {
			given.push(this.either());
			if (!this.take(",")) {
				break;
			}
		}
		this.must(")");
		if (name === "if" && given.length === 3) {
			const [test, yes, no] = given;
			return (answers) => (toBoolean(test(answers)) ? yes : no)(answers);
		}
		if (name === "instance") {
			return this.lastRecord(given);
		}
		if (!Object.hasOwn(FUNCTIONS, name)) {
			throw new Error(`unknown function ${name}`);
		}
		return (answers) => FUNCTIONS[name](...given.map((g) => g(answers)));
	}

	// instance('__last-saved')/data/Team: the answer in the record before
	lastRecord(given) {
		const next = this.words[this.at];
		if (given.length !== 1 || given[0]() !== "__last-saved" || !next || next.kind !== "path") {
			throw new Error("unknown list");
		}
		this.at += 1;
		const question = this.question(next.text);
		return (answers) => answers.last(question);
	}
}

/// `code` as a function, or an error that says what cannot be read.
function readRule(code) {
	try {
		return new Reader(code).whole();
	} catch (e) {
		throw new Error(`${e.message}: ${code.slice(0, 80)}`);
	}
}

/// An answer's text as the kind of value its question holds.
function typed(text, kind) {
	if (text === "") {
		return "";
	}
	if (kind === "decimal") {
		return Number(text);
	}
	return kind === "date" || kind === "dateTime" ? Day.read(text) : text;
}

if (typeof module !== "undefined") {
	module.exports = { readRule, typed, toText, toBoolean };
}
