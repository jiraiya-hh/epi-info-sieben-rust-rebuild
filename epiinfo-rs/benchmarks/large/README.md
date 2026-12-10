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

Not changed: the READ dialog still reads the file to list its variables
(in the background, so the window does not freeze), and READ then reads
it again.
