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
- **Work on it:** [DEVELOPING.md](DEVELOPING.md), and
  [HOW_WE_BUILT.md](HOW_WE_BUILT.md) for how it was made, measured against
  the Epi Info 7 user guide, and what to build next.

## Release notes for 0.1.8

- Dashboard can plot growth across visits. Nutrition adds the historical NCHS growth reference.
- Analysis handles large datasets more efficiently. SELECT lets you pick a variable by name.
- Enter can search for duplicate records with AUTOSEARCH. Analysis adds field groups, printing through CUPS, and commands for deleting files and tables.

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
  once. Old Epi Info `.mdb` projects open directly.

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

Not rebuilt yet: data packages, more databases,
translations. Left out on purpose: web surveys and the Android app, since
this is a local, offline tool. See [DEVELOPING.md](DEVELOPING.md#open-work).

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

Old `.mdb` files are read by [jetdb](https://crates.io/crates/jetdb), in pure
Rust. On all 19 CDC sample projects it matches mdbtools on 670 tables and
60,578 rows. In the few places they differ, jetdb keeps the original
value: GUIDs, dates before 1900 and very long text.

### Where results differ from Epi Info 7

Epi Info 7 is the reference for this work. In a few places the Rust gives a
slightly different number, usually because it uses a newer or exact method
where Epi Info uses an approximation. Each difference was checked with R and
is listed here, so users can judge for themselves.

- **CDC weight for length.** For a boy of 85 cm and 14 kg, the Nutrition
  form passes cm then kg. Sieben scores the published CDC LMS at 85 cm:
  +2.001587 SD (97.73rd percentile). Epi Info 7 looks up 14 in the length
  column and returns −1.011765 SD (15.58th percentile).
  See `cdc-epi-info-7/AnthStat/NutriDataCalc.cs:5428`.
- **WHO weight for standing height.** Sieben accepts the published 65–120 cm
  range. The Enter wrapper checks cm against 0–60 at
  `Epi.Core.EnterInterpreter/Rules/Functions/Rule_ZSCORE.cs:197`.
- **Nutrition sample.** The 73-month visit stores BMI 15.8448812, BMIZ
  0.33 and BMIP 62.93. On recalculation both Sieben and CDC's C# library
  give 0.336277 SD. The form rounds to 0.34 before computing 63.31.
- **Very small chi-square p-values.** Epi Info shows 0 below about 1e-7; the
  Rust shows the value (e.g. 7.764e-9 for 100, 50, 50, 100).
- **Fisher's exact test, M×N tables.** On 22 of 161 test tables the Rust's
  p-value differs from Epi Info's, by up to 0.045; in each case it agrees
  with R's `fisher.test`. Tables too large for the exact method get a
  simulated p-value, labelled as such.
- **Matched pairs.** The exact two-tailed p follows R's `binom.test`
  (30 vs 10 pairs: Epi Info 0.00145, R 0.00222). Empty cells are not given
  0.5.
- **Conditional logistic regression** with more than one case per set uses
  the exact likelihood, as R's `clogit` does (checked on 120 datasets).
- **Poisson and binomial** with very large counts stay finite and agree with
  R to 11–12 digits.
- **Sample sizes.** Exact z values at 97, 99 and 99.99%; a few results
  differ by one person.
- **Stratified tables.** Records missing the stratum variable are left out
  rather than made into a "NULL" stratum. The corrected MH chi-square
  follows R.
- **Confidence levels** other than 90, 95 and 99% use the exact z.
- **Value labels.** FREQ shows "Male" and "Female" rather than the codes 1
  and 2. `--codes` gives Epi Info's output.
- **Added here:** COXPH with STRATAVAR fits a stratified model, and MATCH
  and MAP run as commands.

Checked against R throughout: LOGISTIC (`glm`), REGRESS (`lm`), KMSURVIVAL
(`survfit`, `survdiff`), COXPH (`coxph`, Breslow ties as Epi Info), complex
samples (`survey`), weights, MATCH (`clogit`, `mantelhaen.test`).

Kept to match Epi Info: 1.64, 1.96 and 2.58 for 90, 95 and 99%, and 1.96 for
the risk-difference interval.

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
