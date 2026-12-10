# Epi Info Sieben — Rust Rebuild

> **Independent project — not CDC.** This is an independent rebuild. It is not
> made, endorsed, reviewed or supported by the U.S. Centers for Disease Control
> and Prevention (CDC). CDC has no connection with it and no responsibility for
> it; please do not contact CDC about it. Epi Info™ is a trademark of CDC, used
> here only to say where this work comes from. CDC's official Epi Info is at
> <https://www.cdc.gov/epiinfo>.

[Epi Info 7](https://github.com/Epi-Info/Epi-Info-Community-Edition) with a new
engine: Rust instead of Windows .NET. It runs on Windows, macOS and Linux,
offline. ("Sieben" is German for seven.)

Same forms, same files, same commands. Every number is checked against CDC's
own code, R and CDC's sample projects.

- **Download:** the [Releases](../../releases) page.
- **How to use it:** the short guide behind Help in the start window
  ([guide.html](apps/launcher/src/guide.html); download it to read).
- **Work on it:** [DEVELOPING.md](DEVELOPING.md) (build, tests and the
  [coding style](DEVELOPING.md#coding-style)), and
  [HOW_WE_BUILT.md](HOW_WE_BUILT.md) for how it was made, measured against
  the Epi Info 7 user guide, and what to build next.

## Next release notes (draft, not released yet)

- Long results stay quick: a LIST of every record in a 287,783-record file takes under 2 seconds (it took minutes), commands use far less memory on large files, and the Analysis window draws only the part of a long result on screen ([benchmark](benchmarks/large/README.md)).
- Fisher's exact test for larger tables gives exactly the same p-value every time it runs.
- Enter: the pin picker can show a street map underneath (your choice; it needs the internet once) and accepts more ways of writing WGS84 in a shapefile's `.prj`.
- Check code: a block written twice runs the last one, as in Epi Info 7.
- Dashboard recodes fit the side panel; DIALOG shows OK and Cancel in one row.
- From a Mac field test: leaving an unsaved record (Dashboard, Map, Design form) asks Save / Don't save / Cancel instead of saving or refusing silently; an unticked checkbox counts as No, so check code such as EColi's fever warning fires; imported Epi Info 7 forms no longer run off the right edge; Open… imports .mdb/.accdb/.prj and says where the copy went; a fixed field loses its red message.
- Analysis: one-line RECODE; commands picked on the left never split a line; numbers print with at most 15 significant digits; LOGISTIC/COXPH columns fit their values; graphs fit the pane and a box plot by STRATAVAR shows the groups side by side; the READ dialog remembers the last file.
- Start window: a tool already open is not started a second time. Making a form from a spreadsheet shows its fields first and uses the name you typed.
- For field teams (Enter → More): **Back up project** makes a dated copy (on a USB stick if you like), and a note appears when the last backup is a week old or there is none; **Bring in records** adds the records from a copy of the project used on another laptop (matched by record ID, so doing it twice adds nothing; the copy saved last wins; a backup is made first; a record whose ID is already used is left out and named); **Export to Excel** writes the form's records with Yes/No and list labels.
- Dates the local way: Display → Typing dates (DD/MM/YYYY by default, or MM/DD/YYYY, or YYYY-MM-DD). A typed 10/12/2026 is stored as 2026-12-10 and shown as "10 Dec 2026" beside the box; projects always store YYYY-MM-DD.
- Outbreaks: `TABLES Food1 Food2 … ILL` ends with one attack-rate table (ill / total / attack % exposed and not exposed, risk ratio, limits, exact p per food). The Form Designer's **+ Case classification** adds CaseClass (Confirmed, Probable, Suspected, Not a case).
- Inside: the code follows one style, with no warnings from Rust's checker.

## Release notes for 0.1.9

- Opens Epi Info 7 projects as they are: `.prj` project files and Access 2007 `.accdb` as well as `.mdb`. CDC's own sample programs run from start to end.
- Every Classic Analysis command in the user guide's chapter 13 now works: RUNPGM from a project, IF blocks with any command, DEFINE scopes, TYPEOUT styles, SET STATISTICS levels, DISPLAY OUTTABLE and more. Every function and operator in chapter 14 works too ([chapter 14 checklist](docs/chapter-14.md)).
- COXPH time functions (`AGE :LN(STIME):`) fit the extended Cox model, in commands and in the COXPH dialog (Extended terms); checked against R `coxph(tt = )`.
- DELETE works as in Epi Info 7, with a clear warning and a backup copy made first.
- Enter's check code can ask questions (DIALOG), close the form (QUIT) and check for duplicates (ISUNIQUE); all 26 coded CDC sample forms are read in full.
- Matched pairs show both the exact and the mid-p exact value; results that differ from Epi Info 7 are listed in one table, each with the reason.
- Our own code is now under MIT or Apache-2.0; CDC-derived parts stay Apache-2.0.

## Release notes for 0.1.8

- Dashboard can plot growth across visits. Nutrition adds the historical NCHS growth reference.
- Analysis handles large datasets more efficiently. SELECT lets you pick a variable by name.
- Enter can search for duplicate records with AUTOSEARCH. Analysis adds field groups, printing through the browser's Print dialog, and commands for deleting files and tables.

## Release notes for 0.1.7

- On Mac, drag Epi Info Sieben.app into Applications. The launcher and all four tools travel together.
- Analysis shows the loaded data and selected count, separates totals from observation counts in MEANS, marks tied modes, and clarifies regression labels and Mac shortcuts.

## Release notes for 0.1.6

The StatCalc calculator list now scrolls above the Display button so you can reach every calculator at larger text sizes.

## Release notes for 0.1.5

- Start a clinic project with one Patients record per person and linked Visits. Patient IDs are unique. The patient form records age at registration, and the visit form keeps the clinician's words beside a reporting code.
- Load list choices from CSV, XLSX or ODS in Designer. Preview the columns and add entries while keeping earlier choices.
- Use Display to choose text size, theme and high contrast. Designer supports column groups. Dashboard has separate panels for defined variables and filters.
- Analysis can summarize real variables, resize the variable list, and show frequency counts and exact 95% limits together. Analysis and Dashboard can draw grouped box plots.

## Release notes for 0.1.4

Nutritional anthropometry scores a visit offline with WHO 2006, WHO 2007
or CDC 2000. Open it from the start window or StatCalc. Enter and Analysis
run saved ZSCORE and PFROMZ expressions. The final Epi Info 7 Classic
Analysis source disabled these functions; its Enter interpreter kept them.

Enter runs check code from Epi Info 7 forms, supports cascading Codes lists,
and can print a form with its records. Saving a record includes its grid rows
and parent link in one transaction. If a save fails, Enter keeps the edit.
Check code can read field expressions containing Burmese and other Unicode text.

The Dashboard adds recoded, expression and conditional variables, card filters,
regression cards, and area and scatter charts. It checks filters before saving.
Maps can show case clusters and points over shaded areas. To add streets, click
**Show street background** on the map card. Opening a saved map starts offline.
Built-in country boundaries match country names and ISO codes. A point
layer can colour records by group. In Enter, click a map to preview a
location, then accept it to fill both coordinate fields.

## What's in it

**The start window** (`epi-info`)

- One button for each tool, as in Epi Info 7, and your recent projects:
  open one straight into Enter, Analysis or the Dashboard.
- Help: a short guide to every tool, built in, offline.

**Enter and the Form Designer** (`epi-enter`)

- Make forms the way Epi Info does: type the question, and the field name
  follows. Press Enter for the next one.
- No separate "save the form": as in Epi Info, the project saves as you
  go. A changed field is saved when you move on; if it can't be saved yet,
  it says why and asks before closing.
- Every Epi Info field type but the Command button: text, numbers, dates,
  times, yes/no, lists, coded lists, Codes (one answer fills others), Mirror,
  Grid, photos, GPS, automatic IDs, related forms.
- Rules: show only if, calculate, check, starts as.
- Forms made in Epi Info 7 run their own check code: IF, ASSIGN, ENABLE,
  HIDE, GOTO, message DIALOG and CALL. AUTOSEARCH checks for duplicates. GEOCODE, QUIT
  and DIALOG that asks for a value are still open.
- Templates, forms from Excel, questions side by side, group boxes, a data
  dictionary, and a printed blank form for paper collection.
- Find records as Epi Info does: pick fields, type what to look for
  (`Smith OR Doe`, `*heart*`, `<10`, `(+)`), open one from the list.
- Open the form in the Dashboard, on a map or as a line list, from Enter's
  toolbar.
- Nothing typed is lost: if Enter stops before a record is saved, it offers
  the record back next time. Stops are written to a log in the settings
  folder.
- Projects in a SQLite file, or on a PostgreSQL server for several people at
  once. Old Epi Info `.mdb`, `.accdb` and `.prj` projects open directly.

**Analysis** (`epi-analysis`, and `epi` on the command line)

- Epi Info's command language: READ, SELECT, DEFINE, ASSIGN, IF, RECODE, SORT,
  LIST, WRITE, MERGE, RELATE, SUMMARIZE, SET, DIALOG and the rest.
- Statistics: FREQ, TABLES, MEANS, LOGISTIC (and matched), REGRESS,
  KMSURVIVAL, COXPH, MATCH, complex samples, weights.
- GRAPH (all seven chart types) and MAP (shaded areas or points, with an
  optional street map).
- Dialogs for each command. Results save as one web page.

**Dashboard** (`epi-dashboard`)

- Cards for frequencies, tables, means, charts, maps, line lists and
  logistic and linear regression. A filter for the dashboard, and one for
  any card. It refreshes to follow data entry live.
- Recoded variables, such as age groups: ranges in one click (0-4, 5-9, …).

**StatCalc** (`epi-statcalc`)

- All eight calculators: population survey, cohort, case-control, trend,
  2×2 (with strata), Poisson, binomial, matched pairs.

- Nutritional anthropometry shows z-score, percentile and plausibility
  flag for one visit. WHO 2007 starts at 61 months; use WHO 2006 below
  that age. NCHS 1977/78 is available for historical records. Dashboard plots one child’s visits against growth reference curves.

Not rebuilt yet: data packages, translations.

Left out on purpose, since this is a local, offline tool:
- web surveys and the Android app;
- server databases (SQL Server, MySQL, MongoDB) and REDCap — read REDCap's
  CSV export instead;
- writing Access .mdb and .accdb files — they are read; new data is written as CSV,
  Excel or SQLite;
- Windows DLL calls — the epidemic-week and unique-ID objects are built in.

QUIT stops a program but leaves the Analysis window open, so the results
can still be read. See [DEVELOPING.md](DEVELOPING.md#open-work).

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

The windows bundle Noto Sans and Noto Sans Myanmar. Additional scripts use system fonts where available.

Earlier font sample:

![Font check](docs/statcalc-fonts.png)

## Build

See [DEVELOPING.md](DEVELOPING.md#build-and-run).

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
