# How Epi Info Sieben was made

> **Independent project — not CDC.** This is an independent rebuild. It is not
> made, endorsed, reviewed or supported by the U.S. Centers for Disease Control
> and Prevention (CDC). Epi Info™ is a trademark of CDC, used here only to say
> where this work comes from.

Epi Info Sieben was written almost entirely by two AI coding agents, Claude
and Codex, working under one person's direction in late November and
early December 2026. This note says who did what, how the work was organised, how we
kept to Epi Info 7's way of doing things, and where the limits are.

## Who did what

**The owner** — a public-health practitioner, not a programmer — set the
direction and made every decision that mattered: rebuild Epi Info 7 rather
than invent something new; keep it independent of CDC and say so plainly;
local and offline first; simple, fast data entry; what is in scope and what
is left out (Web Survey and Android); how the WHO growth tables ship; the
name; the look ("simple and clean"); when to release. The owner also tested
the programs by hand, sent screenshots of anything that looked wrong, and
asked the questions a field user would ask. Many features — the clinic
template, loading lists from a file, the readable interface — began as
those questions.

**Claude** (Anthropic's Claude Opus 5.5, in Claude Code) built most of the
program: the statistics, Analysis, Enter and the Form Designer, the
Dashboard, maps, packaging, and Epi Info 7's check code. Later it acted as
lead and reviewer: it planned work, answered Codex's questions, reviewed
each batch before merging, and published releases.

**Codex** (OpenAI's Codex; mostly the GPT-6.2-Astra model, with
GPT-6.2-Sol for its first fix) joined as a second reviewer and then became the
main executor when Claude's usage ran low. It fixed the bugs found in
review, and built the offline country maps, nutritional anthropometry, the
clinic template, the readable interface and later commands. It also reviewed
Claude's work and sometimes corrected it.

**[Paseo](https://paseo.sh)** connected the two (Claude and Codex). It is a local tool that
runs coding agents side by side ([documentation](https://paseo.sh/docs)).
Through it:

- each agent worked in its own **git worktree**, so neither could break the
  other's work or the main branch;
- **schedules** started Codex again when its usage limit reset, overnight if
  needed;
- **heartbeats** woke Claude at set times to resume or check work;
- **permission requests** came to Claude or the owner before anything
  outside the agent's own folder was touched;
- **skills** gave repeatable procedures. Paseo's skills are short written
  instructions an agent loads when it needs them:
  - `paseo` — how to start agents, worktrees, schedules and heartbeats;
  - `paseo-committee` — two agents from different families (here Claude
    and Codex) plan the same problem independently, with no edits allowed;
    the lead then reconciles their answers. We used it to plan the
    stabilisation release and the offline maps (the Claude member was
    stopped part-way to save usage, so Codex's plan was used);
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
| C# and VB.NET on .NET Framework 4.8, Windows only | Rust, compiled to one native program per tool; no runtime to install |
| WinForms, WPF and Silverlight windows | egui, one toolkit for every window |
| Microsoft Access `.mdb` through the Jet/ACE engine; SQL Server | SQLite (one `.db` file, public domain) for a project; PostgreSQL for several people at once |
| Opening old `.mdb` needs Microsoft's Access engine | jetdb, a pure-Rust reader: old projects open on any system |
| Excel through Microsoft Office drivers | calamine, a pure-Rust reader for `.xlsx`, `.xls`, `.ods` |
| Maps with ESRI ArcGIS components and online map servers | Its own map drawing (SVG), shapefile/KML/GeoJSON readers, built-in Natural Earth countries, OpenStreetMap streets only when switched on |
| ComponentArt charts (commercial) | Its own chart drawing (SVG) |
| Check code read by a GOLD parser grammar | A small Rust reader and runner for the same check code |
| Statistics in C# and VB.NET (`StatisticsRepository`, `Epi.Statistics`) | `epi-stats` in Rust, checked against that same CDC code and R |
| Installer and updater | Portable zip on Windows, an app on macOS, a folder with `install.sh` on Linux |
| Segoe UI (Windows font) | Noto Sans (free, with Myanmar) |

Things kept as they were: Epi Info 7's project layout (`metaViews`,
`metaFields`, page tables), its check code, its Analysis command language,
and its sample projects as test data.

## How the work ran

1. **Plan.** A short written plan per batch (`HOW_WE_BUILT.md`,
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
   PostgreSQL, and only when there were at least three fixes or a real
   need. GitHub Actions built the Windows, macOS and Linux downloads.

## How we kept to Epi Info 7's philosophy

- **The user guide and CDC's code were the specification.** The 645-page
  Epi Info 7 User Guide (2016) and the Quick Start Guide were read for
  intent; CDC's C# and VB.NET, kept unchanged in `cdc-epi-info-7/`, for
  exact behaviour. Each Rust module names the file it replaces.
- **Built for health workers without an IT background:** plain words,
  dialogs that write commands, a start window like Epi Info 7's menu.
- **The form designs the database,** in Epi Info 7's own table layout, so
  old projects open and new ones stay readable.
- **Check code protects the data,** and forms made in Epi Info 7 run their
  own check code.
- **The tools work as one:** Enter opens the Dashboard, maps and line lists;
  Analysis reads what Enter saves.
- **Every number is checked** against CDC's own code, R, WHO's `anthro`
  packages and CDC's sample projects. Where a result differs from Epi Info
  7, the README lists both numbers and the evidence.

## Honest limits

- **Written by AI.** The code was reviewed by AI agents and tested, not
  audited line by line by an experienced human programmer. Tests show that
  checked cases work; they cannot show there are no bugs.
- **Not validated for clinical or programme use.** No health authority,
  and not CDC, has reviewed it. Check important results another way.
- **Field testing is thin.** One owner on Linux and one tester on a Mac.
  The Windows build has been built and unzipped, not used in the field. The
  speed comparison with Epi Info 7 has not been measured yet.
- **Not all of Epi Info 7.** About three-quarters of the whole suite by our
  rough estimate; Web Survey and Android are left out on purpose; GEOCODE,
  QUIT, value-asking DIALOG, dot density, zones and translations are open.
  The percentages are judgement, not measurement.
- **Reviews were sometimes sampled** to save usage, not complete readings of
  every line.
- **Work paused** whenever an agent hit its usage limit; schedules resumed
  it. Screenshot checks could not run while the screen was locked.
- **The WHO growth tables** ship under WHO's terms for non-commercial
  public-health use, not under Apache-2.0 (see `WHO-NOTICE.txt`).

Reports of bugs and differences from Epi Info 7 are welcome on GitHub.
