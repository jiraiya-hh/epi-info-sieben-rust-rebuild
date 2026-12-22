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

## Next release notes (draft)

- In Enter, take a local copy of a shared form with or without its records and keep entering data offline.
- Preview new and changed records before backing up and sending them. The copy shows the base’s sending hours and keeps records pending when the server is unreachable.
- The server keeps its own version of conflicting records and saves both versions for the base to review.
- Review conflicting clinic records side by side in Enter and choose which version to keep.
- Update a local form from the server with a backup while keeping its records and pending edits.
- Set the sending hours shown to clinics from the shared project in Enter.
- Set up this computer as the base from Create Forms and copy a shared-project address for clinics.
- The user guide walks the base and clinic staff through setup, offline entry, and conflict review.

- PostgreSQL connections to another computer use rustls encryption by default and stop if the server refuses encryption. Localhost and Unix sockets keep their local defaults.
- Use **Security** in Create Forms, Enter, Analysis and Dashboard to choose encryption and, if needed, a server certificate check.
- PostgreSQL connections to Tailscale IP addresses and names that resolve only to those addresses use Tailscale encryption by default. The Security control also offers PostgreSQL TLS.
- Saved and recent PostgreSQL addresses keep their security settings. Passwords are left out of saved addresses and recent projects.

- The Analysis guide explains the Relate and Merge dialogs, and the command reference links Analysis tasks to their R counterparts.
- Coming from R covers Analysis commands, their R counterparts and how to join two files.

- Choose Fit page in the Form Designer zoom list to see the whole page.

- The canvas shows a drag-selection hint when no questions are selected.

- On the Form Designer canvas, use Ctrl+C to copy questions, Ctrl+V to paste them, and Ctrl+D to duplicate them nearby.

- Group titles show a move cursor and outline the fields that move with them. Use Ungroup in Arrange or the right-click menu to remove the box and keep its questions in place.

- In the Form Designer canvas, arrow keys nudge the selection by one page pixel, and Shift+arrow moves it one grid step.

- Undo and Redo can remove and restore a just-added question in the Form Designer when it has no data or rules.

- In the Form Designer, Arrange lines up selected fields, spaces them evenly, and matches their box sizes.

- The Analysis Data group has dialogs for Clean names, Remove empty records and variables, Find duplicates, Convert Excel dates and Round numbers.

- The command reference documents that ROUND rounds halfway values away from zero, as Epi Info 7 does.

- EXCELDATE converts Excel 1900-system serial numbers to dates.

- DUPLICATES lists repeated records in groups and reports how many records each group contains.

- REMOVE EMPTY drops entirely missing records and variables and reports both counts.

- CLEANNAMES standardises variable names and shows the old and new names.

- REGRESS, LOGISTIC and MEANS keep wide numbers separated in their reports.
- Stop interrupts running TABLES, MEANS and regression calculations.
- Large stratified TABLES run faster and show Mantel–Haenszel limits by default. EXACT=ON requests exact adjusted odds-ratio limits.
- Combine files stacks CSV and Excel records in file order, with an optional source column.
- Combine files checks headings and types, reports rows that need review, and can save a problem list to Excel.
- MERGE APPEND lists records skipped because their keys already exist.
- RELATE warns about repeated lookup keys, lists unmatched keys and offers UNIQUE to stop on repeats.
- The Merge and Relate dialogs let you choose keys from both files.
- DMY, MDY and YMD read dates in a specified order.
- FLOORDATE starts a week, month, quarter or year.
- ADDMONTHS shifts a date by whole months and clamps to the last day when needed.
- WEEKDAY and QUARTER return the weekday and calendar quarter numbers.
- FORMAT accepts custom date and time patterns such as dd mmm yyyy.
- Analysis RESHAPE LONG and WIDE move repeated measurements between columns and rows.
- Analysis KEEP, DROP and RENAME change variables in the working dataset for the session.
- TABLE1 shows a chi-square p-value with a footnote when Fisher’s exact test exceeds its work limit.

- Enter restores saved field positions, labels and group boxes when opening older projects.
- Enter flags impossible dates when you leave the box on both form layouts.
- On macOS, Cmd-Q uses the same close checks as the window button, and Cmd-W works with a Dashboard button focused.
- Dashboard asks about unsaved changes when closing on macOS.
- Dashboard web pages show the same exact 95% frequency limits as the cards.
- Create Forms imports spreadsheet field limits from Min/Max, Lower/Upper or Range.
- Create Forms imports simple Show only if rules from questionnaires.
- The spreadsheet preview lists unused headings and skipped conditions.
- Enter, Design form, Dashboard line lists, DISPLAY DBVARIABLES and DESCRIBE follow the Display date order.
- DESCRIBE rounds the numeric summary to four decimal places so long Float values leave room for the histogram.
- Hover over a facility square in Analysis or Dashboard maps to see its name.
- Defined variables puts the Longitude picker on its own row so it fits the panel.
- Dashboard controls wrap at narrow widths and leave room for the record count.
- Dashboard web pages show the first 50 line-list records, count the remaining records, and wrap long values.
- Dashboard web pages keep chart cards together when printed.
- DESCRIBE trims trailing zeros from means as it does for quartiles.
- Enter keeps inline checkbox labels on one line.
- Enter fits text inside short imported input boxes.
- Enter fits coordinate values to their box width while the field is idle.
- Enter shows a close icon on the post-import notice.
- Design form keeps long prompts visible when they overlap their inputs.
- Design form highlights fields selected in the outline and brings them into view.
- Analysis gives the program hint its own row above the editor.
- Analysis TABLE1 summarises selected variables overall and by group, with optional p-values.

## Release notes for 0.1.20

See how long Analysis takes, stop a long run, spot what Sieben adds to
Epi Info 7, and make several forms from one workbook.

**Analysis**
- While a program runs, the status line shows the command and a clock:
  "Running FREQ (line 4)… 3.2 s". Stop (or Esc, Ctrl+.) stops it between
  commands and keeps the output so far. At the end: "Ran 12 commands in
  1.84 s".
- `SET TIMING = ON`, or Tools → Show time per command, adds each command's
  time to the output, like psql's `\timing`. `epi run --timing` does the
  same on the command line.
- A small NEW tag in the command tree marks commands Epi Info 7 does not
  have (Describe, T-Test, Nearest, Space-time clusters, Box Plot, Normal
  Q-Q, Map (Points), Hide/Unhide) and commands where Sieben adds options or
  output (hover to see what is new).

**Enter**
- "From a spreadsheet…" with an Excel workbook of several sheets makes one
  form per sheet: tick the sheets, name the forms. Empty sheets are skipped.
- The Form Designer's Properties panel can be dragged narrower or wider;
  its long rows wrap.

## Release notes for 0.1.19

A Dashboard you can arrange, epidemiology on the map, and a quick look at
any dataset.

**Dashboard**
- Drag a card by its title to move it; drag its bottom-right corner to
  resize it. Cards snap to a grid and never overlap. Saved dashboards keep
  their layout; narrow windows show one column. More → Auto-arrange puts
  cards back at their default sizes.
- Web pages keep the card widths on wide screens and use one column on
  small screens and in print. Epi Info 7 dashboards (.cvs7) keep their
  gadgets' positions and sizes.

**Maps**
- Facilities from their own file (CSV with latitude/longitude, or point
  shapefile, GeoJSON, KML) as squares over case points or shaded areas.
- Distance to the nearest facility: a new Defined variable, or `NEAREST`
  in Analysis.
- Rates per population from the boundary file's own attribute (per 100 to
  100,000), with optional empirical Bayes smoothing for small areas
  (checked against R `spdep::EBest`).
- Rings of a chosen radius around each facility, with the number of
  records inside each.
- Hotspots: Getis-Ord Gi* shades hot and cold areas at 90, 95 and 99%
  (checked against R `spdep::localG`).
- Space-time clusters: cases within, say, 1 km and 14 days get a cluster
  number and a table; "Ring each group" circles each cluster on the map.
  `CLUSTERS` in Analysis.

**Analysis**
- `DESCRIBE`, like R's skim() and summary(): missing values, complete %,
  mean, SD, quartiles and a small histogram for numbers; top values for
  text; yes/no counts; date ranges. `DESCRIBE … BY group` splits it by
  group.
- `DISPLAY DBVARIABLES` previews the first five values of each variable,
  like glimpse().
- New commands carry a small NEW tag in the command tree.

## What's in it

**The start window** (`epi-info`): a button for each tool, Open a
project, and Help, offline. Recent files are in each tool.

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
- Epi Info 7 data packages (.edp7) go both ways, encrypted, with chosen
  fields left out.

**Analysis** (`epi-analysis`, and `epi` on the command line)

- Epi Info's command language, with a dialog for each command.
- FREQ, TABLES (with an attack-rate table), MEANS, LOGISTIC, REGRESS,
  KMSURVIVAL, COXPH, MATCH, complex samples, weights.
- GRAPH and MAP. Results save as one web page.
- [Coming from R](docs/coming-from-r.md) pairs Analysis commands with R functions and shows how to join two files. [HTML version](docs/coming-from-r.html).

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
