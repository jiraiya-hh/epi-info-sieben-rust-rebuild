# How Epi Info Sieben is built, and where to go next

A note for developers who join the work. It covers how we think about the
project, how each piece was made and checked, and what to build next. It is
measured against the *Epi Info™ 7 User Guide* (CDC, version 3, March 2016,
645 pages), which was re-read for this note.

Epi Info Sieben is an independent rebuild. It is not made, endorsed or
supported by CDC. Epi Info 7 is the reference.

---

## 1. What Epi Info 7 is for

The guide names four main tools, opened from one main window:

1. **Create Forms**: the Form Designer.
2. **Enter Data.**
3. **Analyze Data**: Classic Analysis and the Visual Dashboard.
4. **Create Maps.**

StatCalc sits beside them as a utility for summary data.

Read across the chapters, the guide comes back to a few ideas. These are
the philosophy we keep.

**For people without an IT background.** The tools are for epidemiologists
and health workers in the field, not programmers. The Dashboard is meant to
be simple and intuitive, and its gadgets reduce the need for programming
code. Analysis has a dialog for each command, and the dialogs write the
code for you.

**Designing the form designs the database.** The guide calls the Form
Designer a kind of database design environment. Epi Info creates the
tables, keys and relationships itself. The user thinks in questions, not
tables.

**A project holds forms, forms hold pages, pages hold fields.** This
structure is the backbone of everything else.

**Check Code protects the data as it is typed.** It catches errors, does
sums, skips questions that don't apply, and checks fields against each
other (an onset date after the visit; a pregnant male). Rules belong to
the form, not to the person typing.

**The tools work as one.** You can switch from the Form Designer to Enter
with one button to test a form. Enter's toolbar opens the Dashboard, the
map and a line list of the records being entered. Analysis reads the
forms that the Form Designer made. Each tool is separate, but none stands
alone.

**Programs are shared and re-run.** An Analysis program (`.pgm`) can be
saved, run again on new data, and given to colleagues. A finished analysis
is a recipe, not a one-off.

**Learning is built in.** Sample projects (Oswego, EColi, the Sample
project) are used in schools of public health to teach epidemiology.
They double as templates.

**Keyboard and speed.** StatCalc calculates as you type. Enter moves by
tab order, field to field and page to page, and saves when you change
page.

Our own additions, from the work so far:

- **A new engine, not a new program.** Rust replaces Windows .NET so the
  same tool runs on Windows, macOS and Linux and can keep improving. Same
  forms, files, commands and numbers.
- **Offline and local first.** No account, server or internet. The only
  network uses (street maps, a shared PostgreSQL project) are the user's
  choice.
- **Simple, fast and workable for data entry.** Keyboard first, one
  column, errors shown beside the field, nothing half-saved. We don't
  copy Epi Info pixel for pixel.

---

## 2. How I think about each piece

Every feature goes through the same five questions, in this order.

1. **What does Epi Info 7 really do?** Read the user guide chapter, then
   read CDC's C# or VB.NET. The code is the specification; the guide
   says what the code is for. The code is in `cdc-epi-info-7/` (CDC's
   original, unchanged; the `master` branch holds it as CDC published it).
2. **How will I know it is right?** Decide the check before writing the
   code. Statistics are checked three ways:
   - CDC's own code runs on the same inputs.
   - R gives an independent answer.
   - CDC's sample projects test it on real data.

   Python makes test inputs. When CDC and R disagree, Python settles it
   by brute force.
3. **Where does it live?** The logic goes in a library crate, so it can
   be tested without a window. The window stays thin.
4. **How does Epi Info store it?** Use Epi Info 7's tables and columns,
   so old projects open and new ones stay readable.
5. **Is it simple enough for the field?** Plain words. One obvious next
   step. Check before saving. If a choice can't be undone, ask first.

When Epi Info and R disagree, we follow R and list the difference in
[README.md](README.md) under "Where results differ from Epi Info 7". That
list gives both numbers and the R function, so users can judge.

---

## 3. How it was built

One piece at a time. Each piece was tested and committed before the next.

| Step | What | How it was checked |
|---|---|---|
| 1 | Statistics and StatCalc (`epi-stats`, `apps/statcalc`) | CDC's C# on hundreds of cases per function; R; screenshots of each calculator |
| 2 | Reading data (`epi-data`): CSV, Excel, SQLite, `.mdb` | All 19 CDC sample projects: 670 tables, 60,578 rows, compared with mdbtools |
| 3 | The Analysis language (`epi-analysis`), then the window | Each command against Epi Info's output and R (`glm`, `lm`, `survfit`, `coxph`, `survey`, `clogit`) |
| 4 | Data entry: storage, Enter, Form Designer, rules, related forms | Round trips through Epi Info 7's table layout; tests for "nothing half-saved" |
| 5 | Dashboard, maps, PostgreSQL | Sample projects; John Snow and Maryland maps; tests run on both SQLite and PostgreSQL |
| 6 | Form design strengths: questions first, templates, forms from spreadsheets, paper layout, every field type | The guide's field-type list, field by field |
| 7 | Packaging and the start window | GitHub Actions builds for Windows (portable zip), macOS (universal .app) and Linux (tar + `install.sh`) |

Habits that kept it steady:

- **Tests guard every commit.** `cargo test` must pass before
  `git commit`. With `EPI_SAMPLES` set it also runs on CDC's samples, and
  with `EPI_PG` set it also runs on PostgreSQL.
- **Look at it.** Every window takes `--screenshot out.png` and
  `--theme light|dark`. Check a change by looking at the picture, not by
  guessing.
- **Small pieces under a memory cap.** On a small computer, build with
  `ulimit -v` and `-j 2`; an uncapped build can run out of memory.
- **Write down what differs.** If our result is not Epi Info's, the
  README says why, with the R function.

Build and run (Ubuntu, from `epiinfo-rs`):

```bash
export RUSTC=rustc-1.97 RUSTDOC=rustdoc-1.97
cargo-1.97 test -j 2 --workspace
cargo-1.97 run -p launcher
```

---

## 4. Where we stand against the user guide

Coverage in v0.1.9. ✅ covered · ◐ partial · ✗ not built · — outside the desktop project

| Guide chapter | Status | What works and what’s missing |
|---|---|---|
| 1 Main menu | ◐ | Open tools and recent projects, read Help offline, and change text size and contrast. The full Epi Info options and log screens are missing. |
| 2 Form Designer | ◐ | Build forms from templates or Excel, arrange fields, and print blank forms. Load list and Codes choices from CSV, Excel or ODS. The Command button field is missing. |
| 3 Check Code | ◐ | Forms can calculate, check values, hide fields and move between questions. All 26 coded sample forms are read in full. AUTOSEARCH finds matching records; DIALOG can ask for values and QUIT closes the form. GEOCODE needs an online service and is left out on purpose. |
| 4 Enter | ✅ | Enter, find, edit and print records. Use linked forms, grids, coded lists, photos and GPS. The clinic template links visits to patients and enforces unique patient IDs. |
| 5 Web Survey | — | Online surveys are outside the desktop project. |
| 6 Companion for Android | — | Mobile data collection is outside the desktop project. |
| 7 Data Packager | ✗ | You can copy a project file or merge records in Analysis. The Data Packager itself is missing. |
| 8 Visual Dashboard | ◐ | Filter and recode data. Show tables, regression results, maps and charts, including grouped box plots. Growth charts show one child’s visits. |
| 9 Classic Analysis | ◐ | Read data, run programs or selected lines, and save results. FREQ shows exact limits, SUMMARIZE lets you pick variables, and GRAPH draws grouped box plots. Opens Epi Info 7 .prj, .mdb and .accdb projects (CDC's sample programs run start to end). Every command in [chapter 13](docs/chapter-13.md) works, including COXPH time functions; every function in [chapter 14](docs/chapter-14.md) works. |
| 10 Maps | ◐ | Map points, clusters and shaded areas. Add streets when needed. Dot density, zones, map servers and time series are missing. |
| 11 Nutritional Anthropometry | ✅ | StatCalc scores one visit using WHO 2006, WHO 2007 or CDC 2000. It shows z-scores, percentiles and plausibility flags. Enter and Analysis run ZSCORE and PFROMZ. NCHS 1977/78 scores historical records without plausibility flags. Dashboard plots a child’s visits against the 5th, 50th and 95th percentiles. |
| 12 StatCalc | ✅ | All eight calculators work, including sample size, stratified 2×2 tables and matched pairs. The list scrolls at larger text sizes. |
| 13–14 Commands and functions | ✅ | [Chapter 13 checklist](docs/chapter-13.md) covers Enter and Classic Analysis commands; [chapter 14 checklist](docs/chapter-14.md) covers every function and operator in the guide. |

---

CDC's Enter runs Record Before after loading an existing record.
Assigning to a data field marks the view dirty. Moving on saves a dirty
record. A Before rule can therefore change stored data even if the user
only opens the record. This is inferred from `Epi.Enter.CheckCodeEngine/RunTimeView.cs`
(NextRecord and UnRollRecord) and `Epi.Windows.Enter/PresentationLogic/GuiMediator.IEnterCheckCode.cs`
(Assign). Numeric Dashboard recodes also follow CDC's row order. If ranges
overlap, the last matching row wins (`EpiDashboard/Rules/Rule_Recode.cs`).

## 5. Where to focus next

The plan for the next version (clinic template, loading lists from a
file, small fixes) is in [docs/next-version.md](docs/next-version.md).

In order of value to someone in the field. Each item names the guide
chapter and the CDC code to read first.

Done in 0.1.3: Find records, Enter's toolbar links, and crash recovery.
In 0.1.4: Enter runs check code, prints records and handles
cascading lists. The Dashboard adds recodes, card filters and regression.
Help opens in the start window.

1. **Maps.** Built-in Natural Earth boundaries support offline country
   joins. Dashboard saves the point colour field. Enter previews a pin
   before changing a coordinate pair. Dot density is still open.
2. **Speed comparison.** Verify both programs give the same answers, then
   time the Oswego workload in DEVELOPING.md on one Windows PC.
3. **Translations.** Spanish and French first, as in Epi Info; Burmese
   and others are welcome.

---

Left out on purpose: Web Survey and the Android companion (online and
mobile collection; this is a local tool). Maybe later: Data Packager.

### Clinic and Analysis in 0.1.5

The clinic starter uses the same fields, rules and related forms as Designer.
The database enforces unique patient IDs. RegistrationDate anchors the
patient’s age so later visits preserve the registration measurement.
The clinic test enters a patient and visit, checks a failed save, and runs
FREQ on the stored village and diagnosis codes.

The list loader reads literal choices before Analysis infers column types.
Box plot tests compare hinges, whiskers and outliers with fixtures from
R’s `boxplot.stats`, including tied values and a single observation.

### Mac testing and the 0.1.7 fix

On macOS 15.7, the four tools in 0.1.6 opened on their own. The launcher
lost track of them when macOS moved it to a temporary folder. In 0.1.7
all four tools live inside the launcher app. We checked the layout on Linux.
The new download still needs testing on Apple Silicon and Intel, and with VoiceOver.

The Mac tester compared Analysis and StatCalc with R on 120 records.
The results matched to the decimals shown. In one MEANS table, the count
and total ran together. A test now checks the spacing, rounding and tied modes.

## 6. Rules for anyone working on it

- Epi Info 7 is the reference. Read the guide chapter and CDC's code
  before writing.
- Decide the check first: CDC's code, R, CDC's samples.
- Store it as Epi Info stores it.
- Keep the window simple. Check before saving. Nothing half-saved, and
  nothing typed lost: save as people move on, keep a recovery copy, log
  any stop.
- Look at it with `--screenshot`, light and dark.
- Follow the [Linux kernel coding style](https://www.kernel.org/doc/html/latest/process/coding-style.html) as closely as Rust
  allows, so a person can review and maintain the code (details in
  [DEVELOPING.md](DEVELOPING.md#coding-style)): `rustfmt` layout, tabs 8
  wide, short functions that do one thing. New code adds no
  `clippy` warnings.
- Update the README in plain words, without clutter.
- When a result differs from Epi Info 7, check with R and sort it: bug
  (CDC's code slips or overflows: show only the corrected number), convention
  (both methods are legitimate: show both, labelled, as Epi Info does for
  mid-p and Fisher), precision (display or rounding only: note it). Every
  difference gets a row in the README table.
- Every document says it is independent of CDC. Never contact CDC about
  this project, and never open issues or pull requests on CDC's
  repository.
- Use "the Epi Info Sieben — Rust Rebuild contributors" in copyright
  lines, with no personal names.
