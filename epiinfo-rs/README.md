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

- Analysis DISPLAY DBVARIABLES previews the first five values of each variable.
- Analysis DESCRIBE shows missing counts, numeric spread, common text values, yes/no counts and date ranges.

- Shaded maps show hot and cold areas using Getis-Ord Gi*.
- Dashboard Defined variables can group cases linked by distance and date. Points maps can draw a ring around each group.

- Shaded maps show rates using the populations in the boundary file, with optional empirical Bayes smoothing.
- Points maps draw distance rings around facilities and count the records within each ring.

- Dashboard Defined variables can measure the distance to the nearest facility.

- Dashboard Map cards can show facilities from a separate file.

- NEAREST measures straight-line distance in km to the nearest facility and can record its name.

- MAP can show health facilities as squares over case points or shaded areas.
- Dashboard cards can be moved by their titles and resized from the bottom-right corner.
- Saved dashboards keep their card layout, and narrow windows show cards in one column.
- Choose Auto-arrange in the Dashboard’s More menu to put cards back at their default sizes.
- Dashboard web pages use the saved card widths on wide screens and one column on smaller screens and in print.
- Epi Info 7 dashboards use gadget positions and sizes from the original file.

## Release notes for 0.1.18

Fixes from a tester on macOS and from daily use: nothing typed is lost,
Epi Info 7 forms keep their layout, and numbers read the same way
everywhere.

- Analysis asks to save an unsaved program before it closes, and keeps
  what you type in a recovery file that comes back the next time.
- Epi Info 7 forms keep their designed layout in the Form Designer and in
  Enter, even when a field carries no Sieben placement mark.
- p-values are written as R writes them everywhere: 0.02134, 1.23e-05,
  < 2.2e-16.
- MEANS shows each group's mean with its 95% confidence interval, and the
  t-test names its groups ("No minus Yes").
- A 2 x 2 table with a zero cell says why the cross-product odds ratio is
  Undefined while the MLE one is Infinity.
- Analysis: Graphs come before Statistics; Normal Q-Q is in Graphs;
  Linear Regression has a tick for residual plots. The predictor list says
  "tick one or more", shows what is in the model, and has a search box.
- Analysis: Heading, Note, Save output to a file, Run another program,
  Ask a question and Settings open small windows with plain words.
- Printed output keeps a table, a list or a graph whole on one page when
  it fits.
- Enter shows dates in the order set in Display, names an impossible date
  (31/02/2020) as you leave the box, and warns, gently, about a date after
  today. Dates from Access are stored as the day only.
- Form Designer: Align in column lines up the boxes as well as the
  questions; the field-type menu opens in front of the New field card.
- Dashboard: the variable list is taller and has a search box. Column
  charts have wider bars, bigger labels and the count on each bar.
- StatCalc: Print and Save as picture are buttons above the result.
- Times are local, not UTC (Dashboard "Updated", Enter's Now button).
- Create Maps opens while the Dashboard is open.
- macOS: Cmd-W and Cmd-Q close the window. Every program's Help has the
  User guide and the Command reference. The Mac notes say how to let the
  epi command-line tool run.

## Release notes for 0.1.17

Small things asked for while using it: pickers where you had to type, a
Designer page you can zoom like a web page, and a calmer start window.

- Analysis: T-Test opens a dialog. Pick the first and second measurement
  from the number variables; it writes `TTEST Before After` for you.
- Analysis: the Graph dialogs take an X-axis label and a Y-axis label
  (XTITLE, YTITLE), as well as the title. A pie has no axes, so no labels.
- Form Designer: Ctrl + mouse wheel zooms the page, as in a web browser.
  Ctrl + = and Ctrl + − do the same; Ctrl + 0 goes back to 100%. The Zoom
  box shows the size.
- Recent files live in each tool, as in Epi Info 7: Analysis READ has
  Recent data sources, the Dashboard has Recent beside Open…, and Enter
  keeps its own list.
- The start window is shorter: the name, Open a project… at the top
  right, the six tools, and the grey of Analyze Data running down to the
  footer.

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
