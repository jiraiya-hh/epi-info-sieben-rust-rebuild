# Epi Info Sieben

> **Independent project — not CDC.** This is an independent rebuild. It is
> not made, endorsed, reviewed or supported by the U.S. Centers for Disease
> Control and Prevention (CDC). Please do not contact CDC about it. Epi
> Info™ is a trademark of CDC, used here only to say where this work comes
> from. CDC's Epi Info is at <https://www.cdc.gov/epiinfo>.

Epi Info 7 with a new engine. It runs on Windows, macOS and Linux, offline.
Same forms, same files, same commands; every number checked against CDC's
own code, R and CDC's sample projects. ("Sieben" is German for seven.)

- **Download:** the [Releases](../../releases) page.
- **Use it:** Help in the start window opens a short guide
  ([guide.html](apps/launcher/src/guide.html)).
- **Check it:** [docs/feature-check.md](docs/feature-check.md), tool by tool.
- **Work on it:** [DEVELOPING.md](DEVELOPING.md) and
  [HOW_WE_WORK.md](HOW_WE_WORK.md).

## Next release (draft)

- The Form Designer's page works like Epi Info 7's: fields keep their
  stored sizes and fonts, group boxes are drawn with their titles, and the
  page's background colour or picture shows (in Enter too).
- Select several fields (drag a box, or Ctrl-click) to move them together,
  align them in a column or on a row, make them the same size, copy, cut,
  paste or put a group box around them. Undo and Redo cover these.
- Format menu: Page Setup (with Vertical / Horizontal label alignment), Grid
  Settings, Background, default prompt and input fonts. Fonts per field in
  Properties.
- Tab order: Tabs → Show / Start New / Continue Tab Order, as in Epi Info 7.
- Fit width draws the page as large as the window allows. Preview opens the
  page in the browser to try it out.
- A calm light-blue theme in every window, from Tableau's "Blue Light"
  palette: soft blue-grey backgrounds, near-white text boxes, pale blue
  selections; all text passes WCAG AA. Dark and high-contrast themes unchanged.
- The windows' text is in Selawik, with Segoe UI's look as in Epi Info 7;
  Burmese stays in Noto Sans Myanmar.
- Forms made in Epi Info 7 are drawn in their own fonts: the computer's copy
  of Segoe UI, Microsoft Sans Serif, Tahoma… where it has one (every Windows
  PC), else Selawik for Segoe UI (Microsoft's open-source font with the same
  letter widths, bundled under the SIL Open Font License) or Noto Sans sized
  to the same widths. Text fits its boxes as designed.
- Epi Info 7 Command Buttons work: they are kept, drawn, placed and resized
  in the Form Designer (a "Button" field type), and a click in Enter runs the
  button's Click check code (page buttons with GOTO, the HansensDisease hand
  and foot chart). Group boxes show their stored colour, and check code can
  colour them (ASSIGN Group = "ff228b22").
- StatCalc no longer shows hover explanations of terms; labels and results
  only, as in Epi Info 7.
- Closer to Epi Info 7 everywhere: Classic Analysis lists its commands in
  Epi Info 7's folders (Data, Variables, Select/If, Statistics, Advanced
  Statistics, Output, User-Defined Commands, User Interaction, Options);
  right-click the Dashboard to add a gadget, and it shows the record count;
  Enter lists the pages on the left and its toolbar follows Epi Info 7's
  (Line Listing, Dashboard, Map, Edit Form); the start window has Create
  Forms and Enter Data as separate buttons, in Epi Info 7's order.

## Release notes for 0.1.12

- Chi square for trend can read exposure scores, cases and controls from a CSV or spreadsheet file, or from pasted rows.
- In StatCalc, hover over a statistical term for a short explanation.
- Nutritional anthropometry opens in its own window. StatCalc lists the eight statistics calculators.
- The Form Designer groups field types into tiles when adding or editing a field.
- Analysis adds Clear to the Program toolbar. Undo restores the program and its file name.
- Enter makes a new project from a name and a folder; no more typing a full path. Analysis guide: docs/analysis-explained.md.
- Analysis explains when to remove angle brackets around a variable name.
- SELECT with variable names but no condition says it needs one, with an example, and points to LIST.

## Release notes for 0.1.11

For field teams:

- **Bring in records** now handles whole projects. Forms that exist only in
  the other copy come across with their records. Grid rows join their
  parent record. Linked forms keep their links. It all happens in one step,
  so a problem leaves the project as it was.
- **Pick lists:** tab to a list and type a letter to pick a choice; type it
  again for the next match.
- **Faster on large projects:** Find in Enter takes seconds, not most of a
  minute; the Dashboard refreshes and opens faster; Analysis reuses the
  READ preview instead of reading the file twice.

For analysis:

- `REGRESS … RESIDUALS` draws residuals against fitted values and a normal
  Q–Q plot, to check the model.
- Hover over a command in Analysis to see what it does, with an example.
- A **command reference** puts every Analysis command and function beside
  Epi Info 7, says where they differ, and links to the page in CDC's guide
  ([docs/commands.html](docs/commands.html)).

Tidier screens:

- The start window sits in the middle of the screen.
- The Form Designer's three columns no longer overlap; long field names end
  in "…".
- Enter shows one notice at a time, and the path box shows the file name
  (the full path on hover).
- The Dashboard's two Open buttons are now "Open…" (data) and
  "Open dashboard…".

If something goes wrong:

- After a crash, the next start offers the report to read or copy, or a
  GitHub issue draft. Help → Report a problem does the same. The report
  holds where the program failed, not your data.

## Release notes for 0.1.10

For field teams:

- **Back up project** (Enter → More) writes a dated copy, to a USB stick if
  you like. A note appears when there has been no backup for a week.
- **Bring in records** adds the records from a copy of the project used on
  another laptop. Records match by their ID, so doing it twice adds
  nothing; the copy saved last wins; a backup is made first. A record whose
  patient ID is already used is left out and named, for you to check.
- **Export to Excel** writes a form's records with Yes/No and list labels,
  not codes.
- **Dates the local way:** Display → Typing dates (DD/MM/YYYY, MM/DD/YYYY or
  YYYY-MM-DD). The box shows the date in words, such as "10 Dec 2026", so it
  can't be misread. Projects always store YYYY-MM-DD.
- **Outbreaks:** `TABLES Food1 Food2 … ILL` ends with one attack-rate table
  for all foods. The Form Designer's **+ Case classification** adds
  Confirmed, Probable, Suspected and Not a case.

From a field test on a Mac, with Epi Info 7's EColi project:

- Leaving a record that isn't saved (for the Dashboard, a map or the
  designer) asks Save, Don't save or Cancel. Nothing is saved or refused
  silently.
- A checkbox left unticked counts as No, as in Epi Info 7, so check code
  such as EColi's fever warning works.
- Imported Epi Info 7 forms no longer run off the right edge.
- Open… takes Epi Info 7 projects and says where the copy went.
- A red message goes as soon as the field is fixed.
- Analysis: RECODE on one line; commands from the list never split a line;
  no long decimal tails (3, not 3.0000000000000004); LOGISTIC columns stay
  apart; graphs fit the window; a box plot by STRATAVAR puts the groups
  side by side; the READ dialog remembers the last file.
- The start window doesn't open a second copy of a tool that is open.
- A form made from a spreadsheet shows its fields before it is made.

Also:

- Large files: a LIST of 287,783 records takes under 2 seconds (it took
  minutes), and commands use far less memory
  ([benchmark](benchmarks/large/README.md)).
- Fisher's exact test on larger tables gives exactly the same p-value
  every time.
- The pin picker can show a street map underneath (your choice).
- The code follows one style throughout, with no warnings from Rust's
  checker.

Earlier releases: [docs/release-notes.md](docs/release-notes.md).

## What's in it

**The start window** (`epi-info`): a button for each tool, your recent
projects, and Help, offline.

**Enter and the Form Designer** (`epi-enter`)

- Type the question and the field name follows. Every Epi Info field type
  except the Command button.
- Rules: show only if, calculate, check, starts as. Forms made in Epi Info
  7 run their own check code; only GEOCODE (an online service) is left out.
- Templates, forms from a spreadsheet, group boxes, a data dictionary, and
  a blank form to print for paper collection.
- Find records as Epi Info does (`Smith OR Doe`, `*heart*`, `<10`).
- Back up, bring in records from another laptop, export to Excel.
- Nothing typed is lost: if Enter stops, it offers the record back.
- Projects are one SQLite file, or a PostgreSQL server for several people.
  Epi Info 7 `.mdb`, `.accdb` and `.prj` projects import directly.

**Analysis** (`epi-analysis`, and `epi` on the command line)

- Epi Info's command language, with a dialog for each command.
- FREQ, TABLES (with an attack-rate table), MEANS, LOGISTIC, REGRESS,
  KMSURVIVAL, COXPH, MATCH, complex samples, weights.
- GRAPH and MAP. Results save as one web page.

**Dashboard** (`epi-dashboard`): cards for frequencies, tables, means,
charts, maps, line lists and regression, refreshing as data come in;
recodes such as age groups; growth charts.

**StatCalc** (`epi-statcalc`): all eight statistics calculators.

**Nutritional anthropometry** (`epi-statcalc --anthstat`) shows z-scores and
percentiles by WHO 2006, WHO 2007, CDC 2000 or NCHS.

Left out on purpose, since this is a local, offline tool: web surveys and
the Android app; server databases other than PostgreSQL (read REDCap's CSV
export); writing Access files (they are read; new data goes to SQLite,
CSV or Excel); Windows DLL calls. Not yet: the Data Packager and
translations.

## Pictures

Analysis running a program on CDC's Oswego outbreak:

![Analysis window](docs/analysis-window.png)

The Dashboard:

![Dashboard](docs/dashboard.png)

John Snow's cholera deaths, Soho 1854, on a street map:

![John Snow map](docs/map-johnsnow.png)

Uninsured share by county, Maryland:

![Dashboard map](docs/dashboard-map.png)

A form laid out like paper, and a Grid field:

![Enter layout](docs/enter-layout.png)

![Grid](docs/enter-grid.png)

Enter and the Form Designer, on the demo form:

![Enter window](docs/enter-window.png)

![Form Designer](docs/form-designer.png)

StatCalc:

![StatCalc, Tables (2 x 2)](docs/statcalc-2x2.png)

The windows use Selawik (Microsoft's open-source font with Segoe UI's look, SIL Open Font License), with Noto Sans for signs Selawik lacks and Noto Sans Myanmar for Burmese; all three are bundled. Additional scripts use system fonts where available.

Earlier font sample:

![Font check](docs/statcalc-fonts.png)

## How results are checked

CDC's own C# and VB.NET run on the same inputs as the Rust, often hundreds of
cases per function. R checks them independently. Python makes the inputs and
breaks ties by brute force. CDC's sample projects check them on real data:
Oswego, LEUKEM2, Addicts, Smoke, H1N1, Hansen's disease, John Snow and more.

Old `.mdb` and `.accdb` files are read by [jetdb](https://crates.io/crates/jetdb), in pure
Rust. On all 19 CDC sample projects it matches mdbtools on 670 tables and
60,578 rows. In the few places they differ, jetdb keeps the original
value: GUIDs, dates before 1900 and very long text.

### Where results differ from Epi Info 7

Epi Info 7 is the reference for this work. In a few places the Rust gives a
slightly different number, usually because it uses a newer or exact method
where Epi Info uses an approximation. Each difference was checked with R and
is listed below. Conventions are shown both ways in the output where both
methods are legitimate; bugs show only the corrected number.

| What | Epi Info 7 | Sieben | R | Kind | Why |
|---|---|---|---|---|---|
| CDC weight-for-length, boy 85 cm 14 kg | −1.011765 SD (15.58%) | +2.001587 SD (97.73%) | +2.001587 SD (97.73%) | bug | Looks up 14 in the length column instead of scoring the published LMS at 85 cm. |
| WHO weight-for-standing-height, 180 d 65 cm | rejects (0–60 cm check) | −0.46 SD | −0.46 SD | bug | The Enter wrapper checks the length range 0–60 cm, so it rejects a valid standing height. |
| Nutrition sample, 73-month BMI 15.8448812 | BMIZ 0.34 → BMIP 63.31 | 0.336277 SD → 63.17 | pnorm → 63.17 | precision | The form rounds the z-score to 0.34 before computing the percentile. |
| Chi-square p below ~1e-7, 100/50/50/100 | 0 | 7.764e-9 | 7.764e-9 | precision | PfromX2 loses digits for small p and returns 0; Sieben and R keep the value. |
| Fisher exact M×N, 5/2/1 · 1/4/6 · 2/2/3 | 0.17403 | 0.17696 | 0.17696 | bug | CDC's FEXACT translation gives a different p on 22 of 161 tables (max 0.045); Sieben matches R's `fisher.test`, and simulates (labelled) when the table is too large. |
| Matched pairs, 30 vs 10 | mid-p 0.00145 | shows 0.00145 and 0.00222 | exact 0.00222 | convention | Epi Info reports the two-sided mid-p, R's `binom.test` the exact p; Sieben shows both. |
| Matched pairs empty cell, 0 vs 3 | OR 0.1429 (adds 0.5) | OR 0 | OR 0 | convention | Epi Info adds 0.5 to both discordant cells; Sieben and R keep 0 and infinite. |
| Conditional logistic, >1 case per set | — | OR 2.1245 | OR 2.1245 | bug | No CDC fixture; Epi Info divides the likelihood by the sum over single records (the 1:M form), which holds only for one case per set. |
| NOINTERCEPT categorical, G = a/b/c | — | a −1.0986, b 0, c 1.0986 | a −1.0986, b 0, c 1.0986 | convention | No CDC fixture; Epi Info keeps a reference level, Sieben uses R's cell-means coding. |
| Poisson/binomial large counts, x=160 λ=138.599 | ±Infinity | 0.0403044 | 0.0403044 | bug | CDC's poipdf sums λ^j e^(−λ)/j! term by term and overflows; Sieben and R use the incomplete gamma function. |
| Sample sizes, StatCalc defaults 99.99% | 1512 | 1511 | 1511 | precision | CDC's z is a slightly-off A&S approximation at 97/99/99.99%; Sieben uses the exact quantile. |
| Stratified tables, 9 rows 1 missing stratum | 9 rows ("NULL") | 8 rows | 8 rows | convention | Epi Info keeps a missing stratum as "NULL"; Sieben and R leave those records out. The corrected MH chi-square follows R. |
| Confidence levels other than 90/95/99%, 97% | negative z | z = 2.1701 | z = 2.1701 | bug | For other levels CDC's fallback `ZFROMP(P)` returns a one-sided negative value; Sieben keeps 1.64/1.96/2.58 for 90/95/99% and uses the exact quantile otherwise. |
| Value labels in FREQ, Sex | 1: 672, 2: 487 | Male: 672, Female: 487 | — | convention | Sieben shows the code table's labels; Epi Info shows codes (`--codes`); R has no label concept. |

Checked against R throughout: LOGISTIC (`glm`), REGRESS (`lm`), KMSURVIVAL
(`survfit`, `survdiff`), COXPH (`coxph`, Breslow ties as Epi Info), complex
samples (`survey`), weights, MATCH (`clogit`, `mantelhaen.test`).

Kept to match Epi Info: 1.64, 1.96 and 2.58 for 90, 95 and 99%, and 1.96 for
the risk-difference interval.

Added here: COXPH with STRATAVAR fits a stratified model, COXPH time
functions (`AGE :LN(STIME):`) fit the extended Cox model (checked against R
`coxph(tt = )`), and MATCH and MAP run as commands.

Not planned, because Epi Info 7 does not have them either: Tukey pairwise
comparisons after MEANS, and one overall test for a categorical term in
REGRESS (compare two models instead). Use R for these.

## Licence

Our Rust code is available under **either** the MIT licence
([LICENSE-MIT](LICENSE-MIT)) **or** Apache-2.0 ([LICENSE](LICENSE)), at your
choice — the usual practice for Rust projects. Copyright: the Epi Info Sieben
contributors. Parts that come from CDC's Epi Info 7 stay under Apache-2.0:
CDC's original code in `cdc-epi-info-7/` and the NCHS 1977/78 tables taken
from its source. [NOTICE](NOTICE) says where the work comes from and that it
is independent of CDC.


The growth tables keep their own terms. CDC 2000 is public domain,
credited to CDC/NCHS. The WHO tables are © WHO, used under WHO's terms
for non-commercial public-health purposes. WHO does not endorse Sieben.
Apache-2.0 does not cover these tables. Commercial redistributors must
check WHO's terms or remove them. Each download includes WHO-NOTICE.txt
and CDC-2000-NOTICE.txt.
