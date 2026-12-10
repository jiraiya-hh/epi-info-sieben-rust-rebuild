# Large-file benchmark

Epi Info Sieben is an independent rebuild. CDC has not made, reviewed or endorsed it.

A file the size of the reported Analysis lag: 287,783 records and 47
variables (numbers, text, dates, Yes/No, about 5% missing), 85 MB as CSV.

    python3 make_data.py large.csv        # same file every time (fixed seed)
    epi run tables.pgm                     # from this folder; release build

Each program reads the file, then runs one command. Times are wall clock
for the whole program (READ alone is about 1.4 s); memory is the peak.
Release build, Ubuntu, AMD Ryzen 5 4500U, 14 GB RAM, 10 December 2026.
Every "after" output was compared with "before": the same, byte for byte.

| Program | Before | After |
|---|---|---|
| `read.pgm` READ | 1.4 s, 370 MB | 1.5 s, 370 MB |
| `freq.pgm` FREQ Village | 1.6 s, 370 MB | 1.6 s, 370 MB |
| `select.pgm` SELECT, FREQ | 1.6 s, 370 MB | 1.5 s, 370 MB |
| `tables.pgm` TABLES Sex Ill | 2.2 s, 655 MB | 2.1 s, 370 MB |
| `means.pgm` MEANS Weight Sex | 1.8 s, 986 MB | 1.5 s, 382 MB |
| `freqstrata.pgm` FREQ STRATAVAR | 2.1 s, 956 MB | 1.7 s, 389 MB |
| `list.pgm` LIST of every record | over 5 minutes (stopped) | 1.6 s, 418 MB |

What changed:

- TABLES, MEANS, KMSURVIVAL, MATCH, LIST and weighted or stratified FREQ
  copy only the variables they use, not all 47 (MEANS copied the whole
  file once per stratum).
- LIST built its text by re-copying everything written so far for each
  record, so time grew with the square of the records.
- The Analysis window draws long results only where they are on screen.
  Opening and showing the LIST above (run, then the screen drawn) went
  from 5.9 s to 3.0 s, and scrolling it stays smooth.

The Analysis READ dialog preview and the following READ took 44.58 s
before reuse and 22.46 s after (preview alone: 22.49 s and 22.02 s).
A temporary debug-build test timed the two GUI workers on the generated
CSV, from opening the preview to receiving the finished Analysis session.
Both runs returned 287,783 rows. A matching preview saves one full read.
Remote databases, PRJ pointers and SQLite files with an active WAL are
read again because the selected file's timestamp cannot track their data.

## Enter and Dashboard on a large project

Enter's form-from-spreadsheet code made a one-page Cases form from the
same CSV. A SQLite transaction filled its base and page tables in CSV
order, preserving missing values. Temporary debug-build tests timed the
application methods after setup, without drawing a window. Each column
shows one run on the same project. Navigation averaged 10 next/previous
pairs between two saved records. Find searched Village for "Village 001"
and returned 715 records both times. The three cards were FREQ Sex,
TABLES Sex Ill and MEANS Weight.

| Action | Before | After |
|---|---:|---:|
| Enter open form | 0.590 s | 0.566 s |
| Enter next/previous, per step | 1.05 ms | 1.05 ms |
| Enter Find | 43.14 s | 7.62 s |
| Dashboard open saved dashboard | 12.73 s | 12.85 s |
| Dashboard refresh | 12.31 s | 3.58 s |

Find reads the search and result fields and keeps the original record
numbers. Dashboard keeps a copy of the raw data between refreshes and
runs all three cards again. The copy costs memory while the dashboard is
open. Changes to the file timestamp or selected table trigger a new read.

On 11 December, a timed Dashboard open on the same project took 12.82 s.
Fetching the 47 fields from SQLite took 4.61 s. Placing those values in
columns and converting their field types took another 4.05 s. Reading
SQLite values directly and moving them into columns cut the fetch to
3.20 s and the full open to 11.10 s. The three cards produced identical
text. These are single debug-build runs, excluding window drawing.
