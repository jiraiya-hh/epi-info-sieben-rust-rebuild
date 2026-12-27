// Does the browser page work out the same as Sieben? Reads what the test
// every_common_rule_goes_to_the_phone writes, as CompareRules.java does.
//
//   mkdir /tmp/phone-out
//   EPI_PHONE_OUT=/tmp/phone-out cargo test -p enter phone
//   node oracle/phone/compare-page.js /tmp/phone-out
"use strict";

const fs = require("fs");
const path = require("path");
const { readRule, typed, toText } = require("../../apps/enter/src/phone/page/rules.js");

const QUESTIONS = 10;
const OPTIONS = ["Low", "Mid one", "High"];
const read = (name) => fs.readFileSync(path.join(process.argv[2], name), "utf8");
const lines = (name) => read(name).split("\n").filter((line) => line !== "");
const plain = (text) =>
	text.replace(/&lt;/g, "<").replace(/&gt;/g, ">").replace(/&quot;/g, '"').replace(/&amp;/g, "&");

const binds = [...read("rules.xml").matchAll(/<bind nodeset="\/data\/(\w+)" type="(\w+)"([^>]*)\/>/g)]
	.map(([, name, kind, rest]) => ({ name, kind, code: /calculate="([^"]*)"/.exec(rest) }));
const said = new Map(lines("rules-said.txt").map((line) => line.split(/\|(.*)/s).slice(0, 2)));

let [equal, different] = [0, 0];
for (const line of lines("rules.txt")) {
	const want = line.split("|");
	const kinds = new Map(binds.map((b) => [b.name, b.kind]));
	const values = new Map(binds.slice(0, QUESTIONS).map((b, i) => {
		// as the page stores them: a clock with a T, an option by its words
		const option = b.name === "O" && want[i] !== "";
		return [b.name, option ? OPTIONS[want[i]] : want[i].replace(/^(\d{4}-\d\d-\d\d) /, "$1T")];
	}));
	const answers = { get: (name) => typed(values.get(name) || "", kinds.get(name)) };
	binds.slice(QUESTIONS).forEach((b, k) => {
		const got = toText(readRule(plain(b.code[1]))(answers));
		const hoped = want[QUESTIONS + k];
		const numbers = b.kind === "decimal" && got !== "" && hoped !== "";
		if (numbers ? Math.abs(got - hoped) < 1e-6 : got === hoped) {
			equal += 1;
		} else {
			different += 1;
			console.log(`${said.get(b.name)}: page "${got}", Sieben "${hoped}" for ${want.slice(0, QUESTIONS).join("|")}`);
		}
	});
}
console.log(`${equal} the same, ${different} different`);
process.exit(different === 0 && equal > 0 ? 0 : 1);
