# Developer guide

Epi Info Sieben is an independent rebuild. CDC has not made, reviewed or
endorsed it. Epi Info™ is a trademark of CDC, used here only to say where
this work comes from.

This guide is for anyone who wants to work on the code: where things are,
how to build and test, how to add a feature, and how we write. Why we work
this way is in [how-we-work.md](how-we-work.md).

## What is where

`epiinfo-rs/` is a Cargo workspace: about 130,000 lines of Rust and 1,040
tests (January 2027). CDC's original C# and VB.NET are beside it in `cdc-epi-info-7/`,
unchanged, as the specification.

**Libraries** (`crates/`)

| Crate | What it does | Replaces in Epi Info 7 |
|---|---|---|
| `epi-stats` | Statistics: 2×2 and stratified tables, M×N, exact tests, sample sizes, means, logistic, linear, Kaplan–Meier, Cox, complex samples, growth scores | `StatisticsRepository`, `Epi.Statistics`, StatCalc |
| `epi-data` | Data in and out (CSV, Excel, SQLite, PostgreSQL, `.mdb`); projects, forms, fields, records; backup and merge | `Epi.Data.*`, `Epi.Core` |
| `epi-analysis` | The Analysis language and every command | `Epi.Core.Interpreter`, `Epi.Analysis.Statistics` |
| `epi-graph` | Charts and maps as SVG | Analysis and Dashboard graphs |
| `epi-map` | Boundary files, projection, street tiles | Epi Info Maps |
| `epi-phone` | What Enter and the phone app share: the locked file and HTTP | — |
| `epi-ui` | Fonts, display settings, the file window, portable mode | — |

**Applications** (`apps/`)

`epi-info` contains the start window and four tool libraries. Each tool
opens in a separate process. `epi` is the command-line program.

| Command and crate | What it is |
|---|---|
| `epi-info` (`launcher`) | The start window: a button per tool, and Help |
| `epi-info epi-enter` (`enter`) | Enter, with the Form Designer built in |
| `epi-info epi-analysis` (`analysis`) | Classic Analysis |
| `epi-info epi-dashboard` (`dashboard`) | The Dashboard |
| `epi-info epi-statcalc` (`statcalc`) | StatCalc and nutrition |
| `epi` (`epi-cli`) | Analysis from the command line: `epi run program.pgm` |

The windows use [egui](https://github.com/emilk/egui). Other folders:
`oracle/` (the CDC and R checks), `benchmarks/` (speed), `packaging/` (the
downloads), `phone-helper/` (the Rust part of the phone app) and `docs/`. In
`../.github/workflows/`, `epiinfo-rs.yml` tests and builds, and `windows.yml`
runs the tests on Windows and opens the finished program there.

Use Rust for shared logic. If a feature needs another language, prefer a
maintained open-source Go or Python library that runs offline on all three
platforms.

## How the data flows

```mermaid
flowchart TD
  others["Phones, other computers"] --> enter["<b>Enter</b><br/>forms and records"]
  enter --> project[("<b>Project</b><br/>.db file or server")]
  project --> analysis["<b>Analysis, Dashboard</b><br/>tables, charts, maps"]
  files["CSV, Excel, Epi Info 7"] --> analysis
  analysis --> stats["<b>epi-stats</b><br/>all the statistics"]
  statcalc["<b>StatCalc</b><br/>quick answers"] --> stats

  classDef tool fill:#1F4F9A,stroke:#1F4F9A,color:#ffffff
  classDef core fill:#E4EDF8,stroke:#1F4F9A,color:#1B2330
  classDef from fill:#ffffff,stroke:#8A94A3,color:#1B2330
  class enter,analysis,statcalc tool
  class project,stats core
  class others,files from
```

Blue: the tools people open. White: where records come from.

A **project** is an Epi Info 7 database. Each form has its meta rows
(`metaViews`, `metaPages`, `metaFields`), a base table of records and one
table per page. Deleting a record marks it; deleting for good asks first.
Our own additions live in tables of their own (`metaRules`,
`metaBackups`), so Epi Info's layout is untouched.

**Analysis** reads a form with `READ {survey.db}:Cases`, or an `.mdb`, a
CSV, an Excel sheet or a PostgreSQL address. The reader joins the page
tables, adds value labels and leaves out deleted records. An `.mdb` is
copied to SQLite first by jetdb, a pure-Rust Access reader.

## Build and run

Rust 1.85 or newer.

```bash
cd epiinfo-rs
cargo test
cargo run -p launcher                # the start window
cargo run -p launcher -- epi-enter    # Enter and the Form Designer
cargo run -p launcher -- epi-analysis
cargo run -p launcher -- epi-dashboard
cargo run -p launcher -- epi-statcalc
```

On Ubuntu, with the packaged compiler:

```bash
export RUSTC=rustc-1.97 RUSTDOC=rustdoc-1.97
cargo-1.97 test -j 2 --workspace
```

On a small computer, cap the memory (`ulimit -v 6000000`) and build with
`-j 2`; an uncapped build can run out of memory.

Every window takes `--screenshot out.png` and `--theme light|dark`, so a
change can be checked by looking at a picture. Enter also takes `--pin
LAT,LON` to open the map picker.

## Tests

`cargo test` must pass before every commit. Two settings add more:

- `EPI_SAMPLES` — the `Projects` folder of an Epi Info 7 install. Tests
  then check results on CDC's sample projects.
- `EPI_PG=postgresql:///` — a PostgreSQL server you may create databases
  on. Project tests then run there too.

The CDC and R results are saved in the repository, so tests need neither
.NET nor R. `oracle/regenerate.sh` rebuilds them.

For statistics, a change to the code must not change the numbers: compare
results bit for bit before and after (`f64::to_bits`).

## How to add something

1. Find the Epi Info code that does it and read what it really does.
2. Write the test first: CDC's result, R's result, a sample project.
3. Write the Rust in a library crate. Name the CDC file it replaces.
4. Store it the way Epi Info stores it.
5. Keep the window simple. Check before saving; ask before anything that
   can't be undone.
6. Look at it with `--screenshot`, light and dark.
7. If the result differs from Epi Info 7, check with R and add a row to
   the README's table of differences.
8. Add a line to the draft release notes in the README.
9. If the user has to do something new, say so in `docs/manual.md` (how to
   do the work) or `guide.html` (what each button does).

## What belongs on a screen

- **The start page is only for picking a tool.** Opening a project, receiving
  records and other work belong inside the tool that does them.
- One main action on a screen. Each extra button makes every choice slower, so
  a new one needs a reason, and a better place is often one step further in.

## Coding style

We follow the [Linux kernel coding
style](https://www.kernel.org/doc/Documentation/process/coding-style.rst) as
closely as Rust allows, so anyone can read, review and maintain any part.
As the kernel does for its own Rust, `rustfmt` handles the layout
(`rustfmt.toml`).

- **Tabs, 8 wide; lines up to 100 columns.** Deep code runs off the right
  edge, which shows it needs splitting.
- **Short functions that do one thing**: about 50 lines. `clippy` warns at
  100 (`clippy.toml`). A long `match` over commands becomes one small
  function per command.
- **Shallow nesting**: `clippy` warns past 5 levels. Return early with `?`,
  `let … else` and guard `if`s.
- **Many settings travel as one struct** (`TablesSpec`, `GraphSpec`), not
  as a long list of arguments.
- **Comments say what and why**, above the function, never how. A comment
  inside a function is for a reason, a warning or a source ("as R", "CDC
  Rule_Round"). If a part needs a label to be followed, make it a function
  with that name. After moving or splitting code, check that each comment is
  still above its own function.
- **Few local variables**: about 10. More means the function does several
  things (the fitting code in `epi-stats`, which follows a formula, has more).
- **Names**: descriptive for public items, short for locals (`i`, `n`,
  `row`).
- **No macros where a function will do**: none that return from the caller
  or use its variables without naming them. `vals!` (a list of SQL values) is
  the only one.
- **No panic on what a file or a person can cause.** `expect("why")` is for
  what the lines above have made sure of.
- **No error is dropped.** No `let _ =` on a result, and no
  `unwrap_or_default()` that turns a failed read into "nothing there".
  What touches records or results is said in the window, and the work stops
  if going on would give a wrong answer. Only what costs the user nothing (a
  remembered window size) goes to the terminal, with
  `epi_data::files::report`.
- **One subject per file**, under about 1,500 lines. A big file gets a folder
  of its own name (`canvas.rs`, `canvas/guides.rs`…).
- **Not taken from the kernel**: 80 columns and brace placement (`rustfmt`
  decides) and `goto` cleanup (`?` and `Drop` do it).

Before committing:

```bash
cargo fmt --all                          # layout
cargo clippy --workspace --all-targets   # must print no warnings
cargo test
```

GitHub checks all three on every push to `rust-rebuild`. A few
functions carry an explicit `#[allow]` with a reason; index loops are
allowed where they follow a matrix formula. On Ubuntu the tools are the
`rustfmt-1.97` and `rust-1.97-clippy` packages; run clippy with
`RUSTC=/usr/lib/rust-1.97/bin/rustc`.

## Speed

**Large files** (`benchmarks/large/`): a generator for 287,783 records ×
47 variables and the programs and before/after results. Run them with a
release build after any change to reading or Analysis.

**Windows against Epi Info 7** (`benchmarks/windows/`): same PC, same
copy of CDC's `Sample.mdb` (record its SHA-256), a release build of
Sieben. In each program's Classic Analysis, time from Run to the finished
table for `oswego.pgm` (75 records; ILL Yes 46, No 29). Three cold runs
after a reboot and five warm runs, alternating which program goes first.
Record every run, failures too, in `results.csv`; report the median and
range once the outputs agree. Not measured yet.

## Releases

Each push to `rust-rebuild` builds the downloads. A tag such as `v0.2.2`
publishes them as a GitHub Release. A tag ending in `-rc1` publishes a test
version, and the last full release stays "Latest".

1. Bump the version in `Cargo.toml` (and `Cargo.lock`).
2. Turn the README's draft notes into the release's notes.
3. If a window changed, take its picture in `docs/pictures/` again. Rebuild the
   pages (below) and run all the tests.
4. Push and wait for the build to pass. Then run the `windows` workflow on that
   build and look at its pictures: it opens the zip that users will download.
5. Tag and push the tag. If a Mac has to confirm something, tag an `-rc`
   first and wait for the report.
6. Update the website (below).

- **Windows:** a zip. Unzip and run `EpiInfoSieben.exe`. With
  `portable.txt` beside it, everything stays in the `Data` folder.
  Windows builds link the C runtime statically, and `check-dlls.sh` checks
  both programs for runtime DLL imports before packing the zip.
- **macOS:** one `.app` for Apple and Intel chips, all tools inside. On
  macOS 15 a blocked first launch is approved in System Settings →
  Privacy & Security.
- **Linux:** the programs, a menu entry and `install.sh`.

## Documents and the website

Name a document in small letters with hyphens: `who-made-it.md`. Only the names
that GitHub or a licence expects stay in capitals: `README`, `LICENSE`, `NOTICE`.

- `docs/manual.md` is the user manual. `docs/build-pages.sh` turns it into
  `docs/manual.html`, which Help opens. Run it after every edit.
- `apps/launcher/src/guide.html` is the guide.
- `docs/commands.html` is made from the program:
  `cargo test -p analysis -- --ignored regen`.
- On the website these pages get the home page's bar and the contents beside the
  text, from `docs.css` and `docs.js` there. The offline pages stay plain.
- The website is the `gh-pages` branch. Check it out beside the code and run
  `docs/build-pages.sh path/to/gh-pages`, then commit there. The download
  buttons find the latest release by themselves.

Run every example before you print it. Write short sentences and cut what
does not help.

## Licence

Our code is under MIT or Apache-2.0, at your choice ([LICENSE-MIT](LICENSE-MIT),
[LICENSE](LICENSE)). CDC's code stays Apache-2.0. [NOTICE](NOTICE) says
where the work comes from. The fonts use the SIL Open Font License; the
growth tables keep their own terms (see the README). Each download carries
the libraries' licences in `THIRD-PARTY-LICENSES.txt`.

## Disk space

Cargo's build files grow large. `du -sh target` shows the size; `cargo
clean` removes them (copy out anything you want to keep first).
