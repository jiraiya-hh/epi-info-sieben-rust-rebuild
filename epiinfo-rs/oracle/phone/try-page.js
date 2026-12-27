// The browser page, used as a person uses it, with made-up answers. Each step
// gives a line; one that starts with "WRONG" is a fault.
//
//   mkdir /tmp/page
//   SIEBEN_PAGE=/tmp/page cargo test -p enter browser_by_hand -- --ignored --nocapture
//
// Open the address in /tmp/page/address, paste this file into the browser's
// console, and run tryPage(). Load the page again, paste again, run kept().
// The file /tmp/page/stop ends the base.
"use strict";

const lines = [];
const wait = (ms) => new Promise((go) => setTimeout(go, ms));
const box = (name) => document.getElementById(`label-${name}`).closest(".question");
const fault = (name) => box(name).querySelector(".error").textContent;

function check(what, got, hoped) {
	const right = JSON.stringify(got) === JSON.stringify(hoped);
	lines.push(right ? `ok ${what}` : `WRONG ${what}: ${JSON.stringify(got)}, not ${JSON.stringify(hoped)}`);
}

async function until(what, test) {
	for (let left = 100; left > 0; left -= 1) {
		if (test()) {
			return;
		}
		await wait(50);
	}
	lines.push(`WRONG ${what}: it did not happen`);
}

function type(name, value, nth = 0) {
	const input = box(name).querySelectorAll("input:not([type=search]), textarea")[nth];
	input.value = value;
	input.dispatchEvent(new Event("input", { bubbles: true }));
	input.dispatchEvent(new Event("change", { bubbles: true }));
}

function choices(name) {
	return [...box(name).querySelectorAll(".choice")].map((c) => c.textContent);
}

function choose(name, words) {
	[...box(name).querySelectorAll(".choice")].find((c) => c.textContent === words)
		.querySelector("input").click();
}

async function photograph(name, width, height) {
	const canvas = Object.assign(document.createElement("canvas"), { width, height });
	const draw = canvas.getContext("2d");
	draw.fillStyle = "teal";
	draw.fillRect(0, 0, width / 2, height);
	const made = await new Promise((go) => canvas.toBlob(go, "image/png"));
	give(name, new File([made], "IMG_1.png", { type: "image/png" }));
}

function give(name, file) {
	const input = box(name).querySelector("input[type=file]");
	const files = new DataTransfer();
	files.items.add(file);
	input.files = files.files;
	input.dispatchEvent(new Event("change", { bubbles: true }));
}

const send = () => document.getElementById("send").click();
const said = () => document.getElementById("result").textContent;
const done = () => !document.getElementById("done").hidden;
const notes = () => [...document.querySelectorAll("#done-notes li")].map((n) => n.textContent);

async function rules() {
	check("title", document.getElementById("title").textContent, "Visit");
	check("a hidden question", box("Pregnant").hidden, true);
	send();
	await until("told what is missing", () => said().includes("1"));
	check("the missing answer", fault("CaseID"), "This needs an answer.");
	type("Age", "150");
	check("a limit", fault("Age"), "Age? must be between 0 and 120");
	type("Age", "7");
	check("a limit kept", fault("Age"), "");
	check("worked out", box("Child").querySelector("output").textContent, "Yes");
	choose("Sex", "2- Female");
	check("shown by a rule", box("Pregnant").hidden, false);
	choose("Pregnant", "Yes");
	choose("Sex", "1- Male");
	check("hidden again", box("Pregnant").hidden, true);
	type("Phone", "abc");
	check("letters in a phone number", fault("Phone") !== "", true);
	type("Phone", "+95 9 123-456");
	check("a phone number", fault("Phone"), "");
	type("HomeLat_place", "16.8", 0);
	check("half a place", fault("HomeLat_place") !== "", true);
	type("HomeLat_place", "97.6", 1);
	check("a place", fault("HomeLat_place"), "");
	type("Seen", "2099-01-01");
	check("a rule between answers", fault("Seen"), "");
	type("Onset", "2026-12-24T08:30");
	type("Seen", "2099-01-01");
	check("a day to come", fault("Seen"), "not right");
	const today = new Date();
	const two = (n) => String(n).padStart(2, "0");
	type("Seen", `${today.getFullYear()}-${two(today.getMonth() + 1)}-${two(today.getDate())}`);
	check("today", fault("Seen"), "");
}

async function answers() {
	type("CaseID", "a1");
	check("an answer shown again", document.body.textContent.includes("Again? a1"), true);
	choose("Ill", "Yes");
	choose("Fever", "A little");
	type("At", "14:05");
	type("Notes", "Fever < 38 & \"cough\"\nရွာမှာ");
	choose("Village", "River");
	check("a long list", choices("Team").length, 30);
	const search = box("Team").querySelector("[type=search]");
	search.value = "team 2";
	search.dispatchEvent(new Event("input", { bubbles: true }));
	check("found by letters", choices("Team").length, 11);
	choose("Team", "Team 23");
	give("Photo", new File(["no picture"], "bad.png", { type: "image/png" }));
	await until("a broken photo", () => fault("Photo").includes("could not be read"));
	await photograph("Photo", 4000, 1000);
	await until("a photo", () => fault("Photo") === "" && box("Photo").querySelector(".photo").naturalWidth > 0);
	check("made smaller", box("Photo").querySelector(".photo").naturalWidth, 2048);
}

async function sending() {
	send();
	send();
	await until("sent", done);
	check("no remarks", notes(), []);
	document.getElementById("another").click();
	check("a new record is empty", box("CaseID").querySelector("input").value, "");
	check("the team is repeated", box("Team").querySelector("input:checked").parentNode.textContent, "Team 23");

	// saved, but the answer is lost on the way
	const real = window.fetch;
	window.fetch = async (...given) => {
		await real(...given);
		throw new TypeError("lost");
	};
	type("CaseID", "A1");
	send();
	await until("no answer", () => said().includes("did not answer"));
	check("still there", box("CaseID").querySelector("input").value, "A1");
	window.fetch = real;
	type("Age", "8");
	send();
	await until("sent again", done);
	check("told about the change and the new ID", notes().length, 2);
	document.getElementById("another").click();

	// the base is not there
	window.fetch = async () => {
		throw new TypeError("no network");
	};
	type("CaseID", "A1");
	type("Age", "9");
	send();
	await until("no base", () => said().includes("did not answer"));
	window.fetch = real;
	send();
	await until("sent later", done);
	check("the second A1", notes().filter((n) => n.includes("saved as \"A1-")).length, 1);
	document.getElementById("another").click();
	// for after the page is loaded again
	type("CaseID", "HALF");
	choose("Village", "Pine");
}

function kept() {
	check("kept through a new load", box("CaseID").querySelector("input").value, "HALF");
	check("a choice kept", box("Village").querySelector("input:checked").parentNode.textContent, "Pine");
	check("the team, after a new load", box("Team").querySelector("input:checked").parentNode.textContent, "Team 23");
	return lines.join("\n");
}

async function tryPage() {
	await until("opened", () => document.querySelector(".question") !== null);
	for (const part of [rules, answers, sending]) {
		try {
			await part();
		} catch (e) {
			lines.push(`WRONG ${part.name}: ${e.stack}`);
		}
	}
	return lines.join("\n");
}
