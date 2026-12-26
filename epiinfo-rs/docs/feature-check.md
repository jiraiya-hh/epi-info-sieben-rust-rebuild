# Feature check before the next release

Epi Info Sieben is an independent rebuild. CDC has not made, reviewed or endorsed it.

Tick each line on the machine being tested. Write what went wrong next to
any line that fails (what you did, what you saw, what you expected).
Use copies of projects, never the only copy.

Sample data: the Demo project (Enter → Demo project), the CDC sample
projects (EColi, Oswego/Sample), and any CSV or Excel line list.

## 1. Start window

- [ ] Options → Language → Español, Save defaults, reopen: the start window, Enter, Form Designer,
      Classic Analysis (command tree too), Dashboard and StatCalc are in Spanish; commands stay English;
      Export language table writes language-table.csv; a CSV with one row changed shows it.
- [ ] Opens; the "Independent rebuild" note shows.
- [ ] Each tile opens its tool. Clicking a tile again for a tool that is
      open says "already open" and starts no second copy; the note clears
      after a few seconds.
- [ ] Recent files are in each tool, as in Epi Info 7: Analysis READ →
      Recent data sources, Dashboard → Recent ▾, Enter's opening page.
- [ ] Open a project… (top right) accepts .db and Epi Info 7 .mdb / .accdb / .prj.

## 2. Enter: opening and importing

- [ ] Open… a .db opens it.
- [ ] Choose and import… an Epi Info 7 project (EColi.mdb) imports a copy and opens it;
      a note says where the copy is and that the original was not
      changed; Show folder opens that folder.
- [ ] EColi: all 359 records; both pages; nothing cut off on the right at
      the normal window size (Case ID, Date of Interview visible).
- [ ] The status line names check code that does not run (GEOCODE only).
- [ ] Form Designer → Check Code…: pick Field Age → After; Hide writes
      `HIDE Name` into that block; If writes `IF … THEN` / `END-IF`; a typo
      shows "line N: …" in red; Save, close, reopen: the code is there and
      the Rules section below it is unchanged; Enter runs it.
- [ ] SET-REQUIRED in Record Before: a record without that field will not save.
- [ ] Share → Receive a data package: an .edp7 from Epi Info 7 opens with its
      password (a wrong one says so); Preview counts; Back up and import
      adds the records and grid rows; receiving it again updates, adds none.
- [ ] Share → Package for transport: all records or this one, a field left
      out, the password twice; Epi Info 7 (Import Encrypted Data Package)
      opens the file and the left-out field is not in it.

## 3. Enter: entering data

- [ ] New record, type, Save: saved; the record count goes up.
- [ ] A required field left empty blocks Save with a red message; filling
      the field removes the message at once.
- [ ] A number out of range and text in a number field are refused with a
      plain message.
- [ ] Moving to the next/previous record saves the current one (as Epi
      Info 7 does).
- [ ] With unsaved typing, More → Dashboard (and Map, Line list) asks
      **Save / Don't save / Cancel**. Don't save leaves the record as it
      was; Cancel stays. The More menu closes.
- [ ] With unsaved typing, Design form asks the same question.
- [ ] Check code (EColi): type 102 in Highest fever temp with Fever not
      ticked, leave the field: the warning shows. With Fever ticked: no
      warning.
- [ ] EColi: entering DOB and Date of Interview fills Age; an onset date
      fills Onset Week.
- [ ] Checkboxes left unticked are saved as No (FREQ in Analysis shows No,
      not missing).
- [ ] Display → Typing dates: DD/MM/YYYY. Type 10/12/2026: the box becomes
      2026-12-10 and shows "10 Dec 2026". Switch to MM/DD/YYYY: 12/10/2026
      gives the same date. 2026-12-10 always works. Today fills today.
- [ ] Place pin: the map opens; tick Street map (needs internet once): the
      streets line up with the borders; the credit shows; Accept fills
      Latitude and Longitude; Cancel changes nothing.
- [ ] Find: a search finds the right records; opening one works.
- [ ] Delete a record, then Undelete; Delete for good asks first.
- [ ] Close the window with unsaved typing, open again: the typing is
      offered back.
- [ ] Keyboard only: Tab moves through the fields; Enter / Ctrl+S saves.

## 4. Enter: keeping data safe (More menu)

- [ ] A project with records and no backup shows "never been backed up"
      with Back up now.
- [ ] Back up project…: a dated .db is written (default
      Documents/EpiInfo/Backups, or a USB stick); the note goes away.
      The backup opens in Enter and has all records.
- [ ] Bring in records…: make a backup of a project, add a record in each
      copy and change one record in the copy, then bring the copy in:
      the summary says 1 added, 1 updated; doing it again adds nothing.
      A "before-merge" backup was made first.
- [ ] Bring in a copy with a record whose unique ID (e.g. PatientID) is
      already used: that record is left out and named.
- [ ] Export to Excel…: the .xlsx opens in Excel/LibreOffice; Yes/No and
      list fields show words, not codes; deleted records are left out.
- [ ] Print → This record / All records; a blank form prints.

## 5. Form Designer

- [ ] New project, blank form, add fields of each type; move a field up
      and down; rename a page.
- [ ] Rules: Required, Min/Max, Show only if, Calculated, Check with a
      message, Starts as (plain text such as Iris-setosa works without
      quotes; a date's Today).
- [ ] + GPS location adds Latitude and Longitude (both boxes wide enough).
- [ ] + Case classification adds CaseClass (Confirmed, Probable,
      Suspected, Not a case).
- [ ] Another form → From a spreadsheet…: the fields and types are listed
      before Make the form; the name typed beside the button is used;
      with "Also bring in its records", all rows come in; an empty first
      form is offered for removal.
- [ ] Renaming a field names the check-code lines that still use it.
- [ ] Templates: the clinic template makes Patients and Visits; Load from
      file fills a list.
- [ ] Add a template → an Epi Info 7 Pages/Antibiotics.xml: 30-odd questions on the page, positions
      kept; ticking Azithro enables its dates (its check code came too); notes name what was left out.
- [ ] Data dictionary shows every field with its type and rules.

## 6. Classic Analysis

- [ ] Run all (button and Ctrl+Enter / ⌘+Return) runs the program; the
      output appears even when the window is behind another (Mac: App
      Nap is off).
- [ ] Run selection runs the current line or the selected lines.
- [ ] READ dialog: choose a file, Insert & Run; the next READ dialog starts
      with that file; the file appears in Recent.
- [ ] READ {project.db} with several forms says how to name one
      (READ {file}:Form).
- [ ] Clicking a command on the left puts it after the cursor's line,
      never in the middle of a word.
- [ ] FREQ, MEANS (ANOVA, Kruskal-Wallis), TABLES (2x2 and larger),
      SELECT, SORT, LIST give the numbers you expect (compare with a
      hand count or R on a small file).
- [ ] TABLES Food1 Food2 Food3 ILL ends with the attack-rate table
      (EColi: Beansprouts 268/328 vs 8/31, RR 3.17).
- [ ] RECODE on several lines and on one line give the same result.
- [ ] LIST shows numbers without long tails (3, not 3.0000000000000004).
- [ ] LOGISTIC and COXPH tables keep their columns apart, even with a huge
      odds ratio.
- [ ] GRAPH: bar, epi curve, scatter, box plot fit the window; a box plot
      with STRATAVAR shows the groups side by side.
- [ ] KMSURVIVAL, REGRESS, MATCH, maps (MAP), DIALOG, WRITE (CSV, Excel)
      run.
- [ ] A large file (benchmarks/large, 287,783 records): READ in a few
      seconds; LIST of every record in under 5 seconds; scrolling the
      result stays smooth.
- [ ] A syntax error stops the run before anything runs and names the
      line.
- [ ] Save report…: Word opens the .docx with title, author, tables and
      graphs; the web page prints to PDF from the browser; Choose… sets the
      folder and name.

## 7. Dashboard

- [ ] Opens a project's form; cards: frequency, table, means, chart, map,
      line list, logistic; growth chart for a nutrition form.
- [ ] Recodes: add a range recode; rows fit the side panel; ✕ removes a
      value.
- [ ] Save and reopen a dashboard: the cards come back.
- [ ] Combined frequency: choose several Yes/No fields; the counts and
      percentages use the selected records; highest-first and form order work.
- [ ] Rates: try COUNT and SUM, a condition on each side, and a group;
      change the multiplier. A zero denominator shows –.
- [ ] Aberration detection: a spike after 35 flat days is flagged; the flat
      days are not; the chart shows counts and thresholds; lag and baseline
      can be changed and survive Save / reopen.
- [ ] Open copies of Salmonellosis/TrainingCanvas.cvs7 and the Rates sample
      .cvs7: combined-frequency and rates cards appear with their fields,
      groups and filters, and refresh with the data; Save makes a .pgm.
- [ ] Create Maps with EColi FoodHistory: the cases show at once; drag, wheel, + and −, Whole map; circles split; pointing names a place; Street map; Save picture… keeps the view with legend and scale.
- [ ] Big map on a dashboard card fills the window; All cards goes back.
- [ ] Open both sample .map7 files: points and shaded areas appear; Save
- [ ] Dashboard map: Dot density with One dot = 5 shows dots inside the areas and "One dot = 5 records".
- [ ] Points map with Rings 5 km and group Facility: rings round facilities only; "k of N records within 5 km".
- [ ] Points map with a Time field: ▶ steps through the dates; Up to / This period only change the points.
      targets a neighbouring .pgm; street tiles stay off until chosen.
- [ ] Opened from Enter's More menu after a Save: the new record counts.

## 8. StatCalc and Nutrition

- [ ] Each calculator opens and gives the textbook answer for one known
      example (2x2: a=10 b=20 c=30 d=40; sample size; Poisson; binomial).
- [ ] Fisher exact on a larger table gives the same p every run.
- [ ] Nutrition: a child's weight-for-age z-score matches the WHO
      calculator to 2 decimals.

## 9. Every tool

- [ ] Display: Light / Dark / Auto, High contrast, text size Normal / Large
      / Larger; the choice is kept next time.
- [ ] Burmese text shows (not boxes) in fields, lists and output.
- [ ] Help opens the offline guide.
- [ ] The window can be made small (900 px wide) without losing controls.

## 10. Machines

- [ ] Linux download: unpack, run.
- [ ] Windows download (portable): run from a folder and from a USB stick;
      a project on the stick opens.
- [ ] macOS download: from Downloads and from Applications; all launcher
      buttons; Intel if available.
- [ ] Speed on Windows next to Epi Info 7 (protocol in DEVELOPING.md).
