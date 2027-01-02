# Who made Epi Info Sieben, and its limits

> **Independent project — not CDC.** This is an independent rebuild. It is not
> made, endorsed, reviewed or supported by the U.S. Centers for Disease Control
> and Prevention (CDC). Epi Info™ is a trademark of CDC, used here only to say
> where this work comes from.

Epi Info Sieben was written almost entirely by AI coding agents (Claude,
Codex, Kimi and DeepSeek), working under one person's direction from late
November 2026. This note says who did what, how the work was organised, how
we kept to Epi Info 7's way of doing things, and where the limits are.

## Who did what

**[Owner](https://linkedin.com/in/hein-htet-linn-nyan/)**, a public-health
practitioner, not a programmer, set the direction and made every decision
that mattered: rebuild Epi Info 7 rather
than invent something new; keep it independent of CDC and say so plainly;
local and offline first; simple, fast data entry; what is in scope and what
is left out (Web Survey); how the WHO growth tables ship; the
name; the look ("simple and clean"); when to release. The owner also tested
the programs by hand, sent screenshots of anything that looked wrong, and
asked the questions a field user would ask. Many features — the clinic
template, loading lists from a file, the readable interface — began as
those questions.

**Claude** (Anthropic's Claude Opus 5.5, then Opus 5.6, in Claude Code) built most of the
program: the statistics, Analysis, Enter and the Form Designer, the
Dashboard, maps, packaging, and Epi Info 7's check code. It also built the
sending of records between computers and phones, and the phone app
[EpiInfoSieben Collect](https://github.com/jiraiya-hh/epi-info-sieben-collect),
which is made from ODK Collect. It also acted as
lead and reviewer: it planned work, answered the other agents' questions, reviewed
each batch before merging, and published releases.

**Codex** (OpenAI's Codex; mostly the GPT-6.2-Astra model, with
GPT-6.2-Sol for its first fix) joined as a second reviewer and then became the
main executor. It fixed the bugs found in
review, and built the offline country maps, nutritional anthropometry, the
clinic template, the readable interface and later commands. It also reviewed
Claude's work and sometimes corrected it.

**DeepSeek** (DeepSeek's `deepseek-v4-pro` model, run through
CodeWhale inside Paseo) took about twenty
Analysis jobs in December 2026. It worked
from short written briefs: reading Epi Info 7 `.prj` and `.accdb`
projects, RUNPGM, GOTO, IF/THEN/ELSE blocks, DEFINE scopes, SET levels,
TYPEOUT styles, DIALOG, DISPLAY, EXECUTE, PRINTOUT, DELETE, and an audit of
the user guide's chapter 13. DeepSeek could edit files but not run
commands, so Claude ran the tests, reviewed each change and committed it.

**Kimi** (Moonshot AI's `k3.1-pro` model, run through Paseo) was the main
executor in mid-December 2026. Like DeepSeek, it worked from short written briefs, and Claude
reviewed its commits. It built:

- in Analysis: normal Q-Q plots and the Shapiro-Wilk test, Tukey's HSD,
  partial F-tests, effect sizes, and bootstrap intervals for Spearman's
  correlation;
- in Enter and the Form Designer: the guided Check Code window, reading Epi
  Info 7's encrypted data packages, alignment guides, and part of the
  translation work;
- in the Dashboard and maps: opening Epi Info 7 `.map7` files, dot density,
  rings around clinics, and the rate, combined-frequency and
  aberration-detection cards.

**Gemini** (Google's AI) drew the pictures with the owner: the little egret
that is the app icon, and the one-line egret that writes "epi". It wrote no
code.

**[Paseo](https://paseo.sh)** connected the agents (Claude, Codex, Kimi and
DeepSeek). It is a local tool that runs coding agents side by side ([documentation](https://paseo.sh/docs)).
Through it:

- each agent worked in its own **git worktree**, so neither could break the
  other's work or the main branch;
- **schedules** started an agent at a set time, overnight if needed;
- **heartbeats** woke Claude at set times to resume or check work;
- **permission requests** came to Claude or the owner before anything
  outside the agent's own folder was touched;
- **skills** gave repeatable procedures. Paseo's skills are short written
  instructions an agent loads when it needs them:
  - `paseo` — how to start agents, worktrees, schedules and heartbeats;
  - `paseo-committee` — two agents from different families (here Claude
    and Codex) plan the same problem independently, with no edits allowed;
    the lead then reconciles their answers. We used it to plan the
    stabilisation release and the offline maps (only Codex finished its plan, so
    that plan was used);
  - `paseo-handoff` — pass a task from one agent to another with its
    context, as when Codex took over from Claude;
  - `paseo-advisor` — ask a second agent for an outside opinion;
  - `paseo-help` — answers questions about setting up and troubleshooting
    Paseo itself;
  - `paseo-plugin` — builds plugins that extend Paseo.

  All six come bundled with Paseo and were installed together ("All
  skills" in Paseo's skill settings). This project used `paseo`,
  `paseo-committee` and, in spirit, `paseo-handoff` and `paseo-advisor`;
  `paseo-help` and `paseo-plugin` were installed but not needed.

## What was swapped

Same forms, files, commands and numbers; a new engine underneath. Each
Windows-only or proprietary part of Epi Info 7 was replaced with a free,
open-source one that runs on Windows, macOS and Linux.

| Epi Info 7 (CDC) | Epi Info Sieben |
|---|---|
| C# and VB.NET on .NET Framework 4.8, Windows only | Rust, compiled to one native program with all the tools; no runtime to install |
| WinForms, WPF and Silverlight windows | egui, one toolkit for every window |
| Microsoft Access `.mdb` through the Jet/ACE engine; SQL Server | SQLite (one `.db` file, public domain) for a project; PostgreSQL for several people at once |
| Opening old `.mdb` needs Microsoft's Access engine | jetdb, a pure-Rust reader: old projects open on any system |
| Excel through Microsoft Office drivers | calamine, a pure-Rust reader for `.xlsx`, `.xls`, `.ods` |
| Maps with ESRI ArcGIS components and online map servers | Its own map drawing (SVG), shapefile/KML/GeoJSON readers, built-in Natural Earth countries, OpenStreetMap streets only when switched on |
| ComponentArt charts (commercial) | Its own chart drawing (SVG) |
| Check code read by a GOLD parser grammar | A small Rust reader and runner for the same check code |
| Statistics in C# and VB.NET (`StatisticsRepository`, `Epi.Statistics`) | `epi-stats` in Rust, checked against that same CDC code and R |
| Installer and updater | Portable zip on Windows, an app on macOS, a folder with `install.sh` on Linux |
| Segoe UI (Windows font) | Selawik, with Noto Sans for other scripts and Myanmar (free) |

Things kept as they were: Epi Info 7's project layout (`metaViews`,
`metaFields`, page tables), its check code, its Analysis command language,
and its sample projects as test data.

## The order of the work

One piece at a time, each tested before the next.

| Step | What | How it was checked |
|---|---|---|
| 1 | Statistics and StatCalc | CDC's C# on hundreds of cases per function; R |
| 2 | Reading data: CSV, Excel, SQLite, `.mdb` | All 19 CDC sample projects: 670 tables, 60,578 rows, against mdbtools |
| 3 | The Analysis language and window | Each command against Epi Info's output and R |
| 4 | Enter, the Form Designer, check code | Round trips through Epi Info 7's tables; "nothing half-saved" tests |
| 5 | Dashboard, maps, PostgreSQL | Sample projects; John Snow and Maryland maps; tests on SQLite and PostgreSQL |
| 6 | Nutrition | WHO and CDC growth references against R's `anthro` |
| 7 | Downloads and the start window | Builds for Windows, macOS and Linux on every push |
| 8 | Clean-up | Kernel style throughout; `clippy` from 171 warnings to none |
| 9 | Field test fixes | A Mac tester's report on real Epi Info 7 data (EColi) |
| 10 | Checks of what a test assumes, for linear, logistic and Cox models | R, number by number |
| 11 | Records from phones and other computers | A real phone and a Mac sent records to a laptop; every answer compared |

## How the work ran

1. **Plan.** A short written plan per batch (`how-we-work.md`,
   `docs/next-version.md`, `docs/anthstat.md`), measured against the
   Epi Info 7 user guide chapter by chapter.
2. **Build in small commits.** One task per commit, in a separate worktree.
   Every commit had to pass the full test suite (Gate G), run with a memory
   cap because the laptop has limited RAM.
3. **Review.** A different agent read the batch. The first review of
   Claude's work by a separate Claude agent found 18 possible bugs; Codex
   checked them against the code, confirmed most, and fixed them.
4. **Decide.** Questions of judgement went to the lead and, when they were
   about scope, licences or users, to the owner.
5. **Release.** Only after review, with all tests passing on SQLite and
   PostgreSQL, and only when a whole batch was done or there was a real
   need. GitHub Actions built the Windows, macOS and Linux downloads.

## How we kept to Epi Info 7's philosophy

The 645-page Epi Info 7 User Guide and the Quick Start Guide were read for
intent; CDC's C# and VB.NET in `cdc-epi-info-7/` were the specification for
exact behaviour. The principles (tools for health workers without an IT
background, the form designs the database, check code protects the data,
the tools work as one, every number checked) are set out in
[how-we-work.md](../how-we-work.md#1-how-it-runs-epi-infos-way); differences
from Epi Info 7 are listed in the [README](../README.md#where-results-differ-from-epi-info-7).

## Limits

- **Written by AI.** The code was reviewed by AI agents and tested, not
  audited line by line by an experienced human programmer. Tests show that
  checked cases work; they cannot show there are no bugs.
- **Not validated for clinical or programme use.** No health authority,
  and not CDC, has reviewed it. Check important results another way.
- **Field testing is thin.** The owner on Linux; one tester on a Mac, who
  checked the numbers on Epi Info 7's EColi project, sent records to another
  computer and gave a fix for the Mac; and one tester with a phone. These
  trials had a handful of made-up records. On Windows, one tester has tried
  the first parts, and GitHub's Windows runs every test and opens the
  program; nobody has used it in the field there. The speed comparison with Epi Info
  7 has not been measured yet.
- **Not all of Epi Info 7.** Two parts work in another way, still on trial:
  - *Android*: phones use our own app, EpiInfoSieben Collect, not CDC's.
  - *Web Survey*: a phone or computer on the same Wi-Fi can fill in the form
    in its browser. There is no survey over the open internet. This page has
    not been tried on an iPhone yet.

  GEOCODE is left out on purpose, because it needs an online service. Type the
  coordinates or pick the place on the map.
- **Translations need a native reader.** The Spanish, French and Portuguese
  wording that Epi Info 7 does not have is our own, and no native speaker
  has checked it.
- **Reviews were sometimes sampled**, not complete readings of every line.
- **The WHO growth tables** ship under WHO's terms for non-commercial
  public-health use, not under Apache-2.0 (see `WHO-NOTICE.txt`).

Reports of bugs and differences from Epi Info 7 are welcome on GitHub.
