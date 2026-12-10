# Epi Info Sieben — Rust Rebuild: developer guide

> **Independent project — not CDC.** This is an independent rebuild. It is not
> made, endorsed, reviewed or supported by the U.S. Centers for Disease Control
> and Prevention (CDC). CDC has no connection with it and no responsibility for
> it; please do not contact CDC about it. Epi Info™ is a trademark of CDC, used
> here only to say where this work comes from. CDC's official Epi Info is at
> <https://www.cdc.gov/epiinfo>.

This guide is for anyone who wants to work on the code. It says why the
project exists, how it fits together, how we check it, and how to add to it.
[HOW_WE_BUILT.md](HOW_WE_BUILT.md) goes with it: the thinking behind each
piece, where we stand against the Epi Info 7 user guide, and what to do next.

Use Rust for shared application logic. When a feature needs another language, prefer a maintained open-source Go or Python library that runs offline on all three desktop platforms.

## Why

Epi Info 7 is built on .NET Framework for Windows, and that engine is old.
This project gives it a new one. Same forms, same files, same commands,
same numbers — rebuilt in Rust, so it runs on Windows, macOS and Linux and
can keep improving.

The whole chain stays on one computer:

```
Form Designer → Enter → project (a .db file, or a shared PostgreSQL server)
                              ↓
               Analysis · Dashboard
                              ↓
               report: one web page to read, print or send
```

Five rules guided the work:

1. **CDC's code is the specification.** The original C# and VB.NET are in
   `cdc-epi-info-7/`, next to this folder. Each Rust module names the file it replaces.
2. **Every number is cross-checked.** CDC's own code runs on the same inputs
   as the Rust. R gives an independent answer. Python makes test inputs and,
   when CDC and R disagree, settles it by brute force. CDC's sample projects
   check it on real data. Where a result differs from Epi Info, R decides,
   and the README lists the difference and the evidence.
3. **Epi Info's files stay.** Projects keep Epi Info 7's layout, so old
   projects open and new ones stay readable.
4. **Simple and fast for fieldwork.** Keyboard first. Plain words. Nothing
   half-saved.
5. **Local first.** No account, no server, no internet. The only network uses
   — street maps and a shared PostgreSQL project — are the user's choice.

## What is where

`epiinfo-rs/` is a Cargo workspace: about 28,500 lines of Rust, 216 tests.

**Libraries** (`crates/`)

| Crate | What it does | Replaces |
|---|---|---|
| `epi-stats` | The statistics: 2×2 and stratified tables, M×N, exact tests, sample sizes, means, logistic, linear, Kaplan–Meier, Cox, complex samples | `StatisticsRepository`, `Epi.Statistics`, StatCalc |
| `epi-data` | Reading and writing data (CSV, Excel, SQLite, Epi Info forms, `.mdb`); projects, forms, fields, records, on SQLite or PostgreSQL | `Epi.Data.*`, `Epi.Core` |
| `epi-analysis` | The Analysis language and every command | `Epi.Core.Interpreter`, `Epi.Analysis.Statistics` |
| `epi-graph` | Charts and maps as SVG | Analysis and Dashboard graphs |
| `epi-map` | Boundary files, map projection, street tiles | Epi Info Maps |
| `epi-ui` | Fonts, the file window, portable mode | — |

**Programs** (`apps/`)

| Program | What it is |
|---|---|
| `epi-info` | The start window: a button per tool, recent projects |
| `epi-enter` | Enter, with the Form Designer built in |
| `epi-analysis` | The Analysis window |
| `epi-dashboard` | The Dashboard |
| `epi-statcalc` | StatCalc |
| `epi` | Analysis from the command line |

The windows use [egui](https://github.com/emilk/egui) 0.37. Other folders:
`oracle/` (the CDC, R and Python checks), `packaging/` (what goes into the
downloads), `docs/` (screenshots), and `../.github/workflows/epiinfo-rs.yml`
(the builds).

## How the data flows

A **project** is an Epi Info 7 database: a SQLite file or a PostgreSQL
database. Each form has its meta rows (`metaViews`, `metaPages`,
`metaFields`), a base table of records, and one table per page. Lists, grids
and rules have tables of their own, as in Epi Info. Deleting a record marks
it; deleting for good is separate and asks first.

**Analysis** reads a form with `READ {survey.db}:Cases` — or an `.mdb`, a CSV,
an Excel sheet or a PostgreSQL address. The reader joins the page tables,
adds value labels and leaves out deleted records. An `.mdb` is first copied
to SQLite by jetdb, a pure-Rust Access reader.

**Reports** are text and SVG graphs. Analysis and the Dashboard save them as
one web page.

## How it was built

See [HOW_WE_BUILT.md](HOW_WE_BUILT.md#3-how-it-was-built) for the order of
work and how each piece was checked, and
[docs/how-it-was-made.md](docs/how-it-was-made.md) for who built it.

## Build and run

Rust 1.95 or newer.

```bash
cd epiinfo-rs
cargo test
cargo run -p launcher     # the start window
cargo run -p enter        # Enter and the Form Designer
cargo run -p analysis
cargo run -p dashboard
cargo run -p statcalc
```

On Ubuntu with an older Rust: `sudo apt install rustc-1.97 cargo-1.97`, then
`RUSTC=rustc-1.97 cargo-1.97 …`.

Each window takes `--screenshot out.png` and `--theme light|dark`, so you can
check a change without clicking.

Two settings turn on more tests:

- `EPI_SAMPLES` — the `Projects` folder of an Epi Info 7 install. Tests then
  check results on CDC's sample projects.
- `EPI_PG=postgresql:///` — a PostgreSQL server you may create databases on.
  Project tests then run there too.

The CDC and R results are saved in the repository, so tests need neither.
`oracle/regenerate.sh` rebuilds them.

## How to add something

1. Find the Epi Info code that does it, and read what it really does.
2. Write the Rust in a library crate. Name the file it replaces.
3. Check it against CDC's code, R and the sample projects. Write the test
   first. If the result differs from Epi Info, check with R, sort it into
   bug, convention or precision, and add a row to the README table.
4. Store it the way Epi Info stores it.
5. Keep the window simple. Check before saving.
6. Look at it with `--screenshot`.
7. Update the README.

## Coding style

We follow the [Linux kernel coding style](https://www.kernel.org/doc/html/latest/process/coding-style.html) as closely as Rust allows,
so that a person can read, review and maintain any part of the code. As
the kernel does for its own Rust code, `rustfmt` handles the layout
(`rustfmt.toml`). One rule we take from the C guide on purpose: **tabs, 8 wide**. Deep code then runs off the
right edge and is visibly hard to read — the sign to split it. Lines stay at
100 columns.

- **Short functions that do one thing.** Aim for about 50 lines (one or two
  screens). `clippy` warns at 100 lines (`clippy.toml`). A long `match` over
  commands becomes one small function per command.
- **Shallow nesting.** More than three or four levels of indentation means
  the function should be split. `clippy` warns at 5. Return early with `?`,
  `let … else` and guard `if`s instead of nesting `if`/`else`.
- **Comments say what and why, not how.** Put them above the function, not
  scattered through its body.
- **Names:** descriptive for public items, short for locals (`i`, `n`,
  `row`). No clever macros. Use type aliases only rarely.
- **Not taken from the C guide:** 80 columns, brace placement (`rustfmt`
  decides these) and `goto` cleanup (`?` and `Drop` do it).

Before committing:

```sh
cargo fmt --all
cargo clippy --workspace --all-targets
cargo test
```

The limits are warnings, not errors. Since December 2026 `clippy` gives
no warnings at all (no function over 100 lines, none nested deeper than
5); keep it that way. A command with many settings passes them as one
struct (`TablesSpec`, `GraphSpec`). Index loops are allowed where they
follow a matrix formula. Ubuntu packages:
`rustfmt-1.97` and `rust-1.97-clippy`. Run `clippy` with the full path,
`RUSTC=/usr/lib/rust-1.97/bin/rustc`, because `clippy-driver` does not
accept a bare `rustc-1.97`.

## Windows speed test

Use the same Windows PC, local drive, power mode and copy of CDC's
`Sample.mdb` for both programs. Record its SHA-256 with
`Get-FileHash Sample.mdb`. Put `benchmarks/windows/oswego.pgm` beside it.
Use a release build of Sieben. To check the Rust workload from a terminal,
run `epi run oswego.pgm`.

For the comparison, open Classic Analysis in each program and load the
three commands. In Epi Info 7 use its READ dialog to select the same
Oswego table if its Access connection syntax differs. Time from pressing
Run to the complete table on screen. Exclude setup and application startup.
Check 75 records, ILL Yes 46 and No 29. For vanilla Yes, the ill/well
counts are 43/11. For vanilla No they are 3/18.

Run three cold trials per program, each after a reboot before reading
Sample.mdb, and five warm repeats in the same open session. Alternate
which program runs first across trial blocks. Record each trial in
`benchmarks/windows/results.csv`, including failures. Report median and
range separately for each condition after the outputs agree. Windows
comparison timings are pending.

### Large-file check on Linux

We compared the release engine before and after the reader and FREQ changes on a
Ryzen 5 4500U. The synthetic survey had 287,783 rows and 47 columns: an ID,
eight groups, 64 village names, dates, and 43 numeric fields with missing values.
These are medians of three runs on local files.

| Operation | Before | After |
|---|---:|---:|
| Read the CSV | 3.02 s | 1.10 s |
| FREQ on the loaded group column | 329 ms | 3 ms |
| FREQ after selecting four groups | 186 ms | 1 ms |
| Peak memory during the CSV run | 1,033 MiB | 260 MiB |
| Read the Excel workbook and run FREQ | 8.60 s | 8.05 s |

We compared the full text reports byte for byte. Excel still peaked near 947 MiB.
A separate headless check kept the Analysis event loop running during READ.
These figures cover an eight-group frequency table. Large line lists, frequency
tables with many distinct values, Dashboard refresh and Enter record navigation
need separate timings.

## Packaging

Each push to `rust-rebuild` builds the downloads. A tag such as `v0.1.0`
publishes them as a Release.

- **Windows:** a zip. Unzip and run `EpiInfoSieben.exe`. `portable.txt` keeps everything in the
  `Data` folder beside the programs.
- **macOS:** `.app` for Apple and Intel chips with all four tools inside. On macOS 15,
  a blocked first launch can be approved in System Settings → Privacy & Security.
- **Linux:** the programs, one menu entry and `install.sh`.

## Open work

What is done and what is missing, chapter by chapter, is in
[HOW_WE_BUILT.md](HOW_WE_BUILT.md#4-where-we-stand-against-the-user-guide);
the next steps are in [docs/next-version.md](docs/next-version.md).
Left out on purpose: web surveys and the Android companion (this is a
local, offline tool), installers and the updater (the portable folder does
their job).

## Licence

Apache-2.0, like Epi Info 7 ([LICENSE](LICENSE)). [NOTICE](NOTICE) says where
the work comes from and that it is independent of CDC. The fonts use the SIL
Open Font License. Each download carries the libraries' licences in
`THIRD-PARTY-LICENSES.txt`.

## Build disk space

Each worktree keeps its own Cargo build files. Run `du -sh target` inside `epiinfo-rs` to check their size. Once builds finish, copy out any binaries, screenshots or reports you want to keep before running `cargo clean`. It removes the whole target directory.
