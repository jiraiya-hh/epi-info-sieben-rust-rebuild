# Work for a Mac

The branch `mac-fixes` is for faults that only a Mac can show. Everything
else is done on Linux in `rust-rebuild`.

## Start

Needs Xcode's command line tools (`xcode-select --install`) and Rust from
https://rustup.rs.

```bash
gh repo fork jiraiya-hh/epi-info-sieben-rust-rebuild --clone
cd epi-info-sieben-rust-rebuild
git fetch upstream && git switch -c mac-fixes upstream/mac-fixes
cd epiinfo-rs
sh packaging/macos/build-here.sh
open "target/mac/Epi Info Sieben.app"
```

Read `DEVELOPING.md` first, above all "What belongs on a screen" and "Coding
style".

## 1. The base is not found on the Wi-Fi (first)

Version 0.12.0 on macOS 27.3.1 did not find a Linux base: twice it sent
packets and got nothing back, with the Local Network permission on. Later it
worked. Two things had changed: the base was started again, and Enter may
have been started from Terminal, which macOS does not hold back. We do not
know which one helped.

With the base receiving on the other computer, press Connect once in each
case, and write down the time and the result:

| | Opened from | Result |
|---|---|---|
| A | 0.12.0 in Applications, double-click | |
| B | 0.12.0 from Terminal: `"/Applications/Epi Info Sieben.app/Contents/MacOS/epi-enter"` | |
| C | the app built from this branch, double-click | |

Then A once more. If A works every time, the fault was in the base's window
and not on the Mac: say so, and leave this point.

This branch already holds a first try, **not proven**: `make-apps.sh` now says
why the app needs the local network (`NSLocalNetworkUsageDescription`), and
signs the whole app without a certificate. Before, only the program inside
was signed. Check it with `codesign -dv --verbose=4` and
`codesign --verify --strict`. Keep it only if it helps or does no harm: after
a new build, does macOS ask again, and does the permission stay?

The code: `apps/enter/src/computers/line.rs` (the client),
`apps/enter/src/phone/far.rs` (the endpoint and the search).

## 2. Seven same icons in the Dock

Each tool is a program of its own, so the Dock shows the same egret seven
times, all named Epi Info Sieben. Wanted: each window can be told apart in
the Dock and in Cmd-Tab, or there is one icon for all. Propose the simplest
way before building a big one.

## 3. Ctrl-Cmd-F

It opened Find; it should make the window full screen. This is mended in
`full_screen_key` (`apps/enter/src/lib.rs`), but nobody has tried it on a Mac.

## Send it back

- One commit for each point, with a message that says what was seen and why
  the change helps.
- `cargo fmt --all`, `cargo clippy --workspace --all-targets -- -D warnings`
  and `cargo test --workspace` must pass.
- Open a pull request against `mac-fixes` **in
  jiraiya-hh/epi-info-sieben-rust-rebuild**. Never against CDC's repository.
- Say what you tried and what you did not. "Not proven" is a good answer.
- Made-up records only. This repository is public: no key of a base, no
  names, no addresses of your network, no folder paths with your name.
- Please leave the version, the release notes and the statistics alone.
