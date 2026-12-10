# How Epi Info Sieben is made

Epi Info Sieben is an independent rebuild. CDC has not made, reviewed or
endorsed it. Epi Info 7 is the reference.

This note is for anyone who joins the work. It says what we believe, how we
make each piece, and what comes next. Two ideas run through it: the
program should *work* the way Epi Info 7 works, and the code should be
*written* the way the Linux kernel is written.

## 1. How it runs: Epi Info's way

Epi Info 7 is for public-health workers, not programmers. The *Epi Info 7
User Guide* comes back to the same few ideas, and we keep them.

**People without an IT background come first.** The person at the keyboard
knows epidemiology, not databases. Every Analysis command has a dialog that
writes the command for you. The Dashboard needs no code at all.

**Designing the form designs the database.** You type questions; Epi Info
makes the tables, keys and links. A project holds forms, forms hold pages,
pages hold fields.

**Check code protects the data as it is typed.** It catches errors, does
sums, skips questions that don't apply, and checks one field against
another. The rules belong to the form, not to the person typing.

**The tools work as one.** Design a form, test it in Enter, look at the
records in the Dashboard, analyse them in Classic Analysis: one button
each, the same project underneath.

**Programs are recipes.** An Analysis program can be saved, run again on
next week's data and given to a colleague.

**Learning is built in.** The sample projects (Oswego, EColi) teach
epidemiology and double as templates.

To these we add three of our own:

- **A new engine, not a new program.** Same forms, files, commands and
  numbers. Rust replaces Windows .NET, so it runs on Windows, macOS and
  Linux.
- **Local and offline.** No account, no server, no internet. A street map
  and a shared PostgreSQL project are the only network uses, and both are
  the user's choice.
- **Never lose data quietly.** Nothing half-saved; nothing typed lost.
  Leaving a record that isn't saved asks first. Anything that can't be
  undone asks first. Backups are one click.

We do not copy Epi Info 7 pixel for pixel. Forms are one column, keyboard
first, with errors shown beside the field.

## 2. How it is written: the kernel's way

Code is read far more often than it is written. Someone who has never seen
a file should be able to follow it, change it and trust the change. We
follow the [Linux kernel coding
style](https://www.kernel.org/doc/Documentation/process/coding-style.rst) as
closely as Rust allows, because it was written for exactly that: many
people maintaining code for a long time.

- **Short functions that do one thing.** About one screen. Long ones are
  split.
- **Shallow code.** Deep nesting means the function is doing too much.
  Return early instead.
- **Tabs, 8 wide.** Deep code then runs off the right edge, and you can see
  it needs splitting.
- **Comments say what and why**, above the function, not how, inside it.
- **Plain names, no tricks.** No clever macros.

The tools hold us to it: `rustfmt` sets the layout and `clippy` warns about
long or deeply nested functions. Since December 2026 `clippy` reports
nothing, and new code must keep it that way. The details are in
[DEVELOPING.md](DEVELOPING.md#coding-style).

The same care goes into the numbers. A wrong number in an outbreak report
is worse than a missing one, so every result is checked three ways:

1. **CDC's own code** runs on the same inputs.
2. **R** gives an independent answer.
3. **CDC's sample projects** test it on real data.

When CDC and R disagree, Python settles it by brute force. Where we differ
from Epi Info 7, the README says so, with both numbers and the reason.

## 3. How each piece is made

Every feature goes through the same five questions, in order.

1. **What does Epi Info 7 really do?** Read the user guide for the purpose,
   then CDC's C# or VB.NET in `cdc-epi-info-7/` for the exact behaviour.
   The code is the specification.
2. **How will we know it is right?** Decide the check before writing the
   code: CDC's code, R, the samples.
3. **Where does it live?** The logic goes in a library, where it can be
   tested without a window. The window stays thin.
4. **How does Epi Info store it?** Use Epi Info 7's tables and columns, so
   old projects open and new ones stay readable.
5. **Is it simple enough for the field?** Plain words, one obvious next
   step, check before saving, ask before anything that can't be undone.

Then: one small commit, every test passing, and a screenshot to look at.
Every window takes `--screenshot out.png`, so a change is checked by
looking, not guessing.

## 4. How it was built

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

Who did the work, and its limits, are in
[docs/how-it-was-made.md](docs/how-it-was-made.md).

## 5. What comes next

In order of value to a field team:

1. **Testing on real machines.** Windows laptops in particular, and the
   speed comparison with Epi Info 7 (DEVELOPING.md).
2. **Small help for beginners.** An example beside each Analysis command;
   choosing from a list by typing its first letter.
3. **Maps.** Dot density and zones.
4. **Translations.** Into any language; translators choose which comes first.

The detailed plan is in [docs/next-version.md](docs/next-version.md).
Left out on purpose: Web Survey and the Android companion, since this is a
local tool. Maybe later: the Data Packager.

## 6. Rules for anyone working on it

- Epi Info 7 is the reference. Read the guide and CDC's code first.
- Decide the check before the code.
- Store data as Epi Info stores it.
- Never lose data quietly; ask before anything that can't be undone.
- Follow the kernel style; add no `clippy` warnings.
- Write documents in plain words. Say it once. Cut what doesn't help.
- When a result differs from Epi Info 7, check with R and say why in the
  README: a bug in CDC's code (show only the corrected number), a
  convention (show both), or precision (note it).
- Every document says the project is independent of CDC. Never contact
  CDC about it, and never open issues or pull requests on CDC's
  repository.
- Copyright lines say "the Epi Info Sieben contributors", with no personal
  names.
