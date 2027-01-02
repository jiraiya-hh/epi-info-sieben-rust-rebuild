# How we work on Epi Info Sieben

Epi Info Sieben is an independent rebuild. CDC has not made, reviewed or
endorsed it. Epi Info 7 is the reference.

This note is for anyone who joins the work. It says what we believe, how we
make each piece, and what comes next. Two ideas run through it: the
program should *work* the way Epi Info 7 works, and the code should be
*written* the way the Linux kernel is written. Who did the work, and its
limits, are in [docs/who-made-it.md](docs/who-made-it.md).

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
- **Local and offline.** No account, no server, no internet needed. Street
  maps, a shared PostgreSQL project, records from phones and other computers,
  and news of a new version use a network, and each is the user's choice.
- **Never lose data quietly.** Nothing half-saved; nothing typed lost.
  Leaving a record that isn't saved asks first. Anything that can't be
  undone asks first. Backups are one click.

We do not copy Epi Info 7 pixel for pixel. Fields stand where the form's
designer put them, as in Epi Info 7. Entry is keyboard first, with errors shown
beside the field.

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
long or deeply nested functions. New code must add no
`clippy` warnings. The details are in
[developing.md](developing.md#coding-style).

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

## 4. What comes next

In order of value to a field team:

1. **Testing by people on real machines.** GitHub's Windows runs every test and
   opens the program, but it cannot print, join a Wi-Fi or say what is hard to
   find. The speed comparison with Epi Info 7 also waits (developing.md).
2. **Translations checked by native speakers.** Spanish, French and
   Portuguese are there, but most of the newer text has had no such check.
3. **Whatever field teams report.** A report with steps to repeat is worth
   more than a feature we imagine.

Left out on purpose: Web Survey, since this is a local tool. Phones use our
own app, EpiInfoSieben Collect, in place of CDC's Android app. The plan for 0.1.5 to 0.1.10 is kept in
[docs/next-version.md](docs/next-version.md).

## 5. Rules for anyone working on it

- Epi Info 7 is the reference. Read the guide and CDC's code first.
- Decide the check before the code.
- Store data as Epi Info stores it.
- Never lose data quietly; ask before anything that can't be undone.
- Follow the kernel style; add no `clippy` warnings.
- Write documents as William Zinsser teaches in *On Writing Well*: plain
  words, short sentences, active verbs. Say it once. Cut what doesn't help.
- Test every step and number in a document before publishing it.
- When a result differs from Epi Info 7, check with R and say why in the
  README: a bug in CDC's code (show only the corrected number), a
  convention (show both), or precision (note it).
- Every document says the project is independent of CDC. Never contact
  CDC about it, and never open issues or pull requests on CDC's
  repository.
- Copyright lines name Hein Htet Linn Nyan, then "the Epi Info Sieben
  contributors".
