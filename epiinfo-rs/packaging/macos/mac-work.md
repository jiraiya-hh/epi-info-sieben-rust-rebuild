# Work for a Mac

> **Kept as a record.** A Mac tester did this work on 29 December 2026, and it
> is in the program since 0.12.1. Still open: the points marked "not tried" or
> "not looked at". Send new Mac work to `rust-rebuild`.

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

Read `developing.md` first, above all "What belongs on a screen" and "Coding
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

**Tried on 29 December 2026** (macOS 27.3.1, Apple M4). The base stayed open
all the time. From 16:05 on the button was "Update the local form", which
opens the same line as Connect and needs no key again.

| Time | Program, how opened | Result |
|---|---|---|
| 15:44, twice | A: 0.12.0, double-click | not found, 0 bytes back |
| 15:47, 15:49 | B: 0.12.0 from Terminal | connected |
| 16:05 | C: this branch, double-click | connected |
| 16:06 | A: 0.12.0, double-click | not found, 0 bytes back |
| 16:07 | D: this branch's program, packed and signed as 0.12.0 | macOS asked for the local network; not found while it asked |
| 16:09 | D, after Allow | connected |
| 16:10 | A: 0.12.0, double-click, nothing changed in it | connected |
| 16:13 | a fresh build, signed as a whole | connected, the network was not asked for again |
| 16:14 | a fresh build, packed and signed as 0.12.0 | connected, the network was not asked for again |

- The fault is macOS's local network permission, not the base and not the
  line: 0.12.0 failed, Allow was clicked for another build with the same
  bundle id, and the same 0.12.0 connected.
- The permission showed as on in System Settings while 0.12.0 was held back.
  Why is **not known**. Switching it off and on may do the same as the new
  Allow; that was not tried.
- Signing the whole app is **not proven** to help: C connected at once, but
  after Allow a build without it connected as well. It does no harm to the
  Wi-Fi. The two builds signed as a whole made macOS ask for the Documents
  folder; the ones packed as 0.12.0 did not.
- 0.12.0 was marked as downloaded and ran from a temporary copy (App
  Translocation), both when it failed and when it connected.
- Not tried: a downloaded build of this branch, a restart of the Mac, another
  Mac, an Intel Mac.

The code: `apps/enter/src/computers/line.rs` (the client),
`apps/enter/src/phone/far.rs` (the endpoint and the search).

## 2. Seven same icons in the Dock

Each tool is a program of its own, so the Dock shows the same egret seven
times, all named Epi Info Sieben. Wanted: each window can be told apart in
the Dock and in Cmd-Tab, or there is one icon for all. Propose the simplest
way before building a big one.

**Tried:** each tool gives its window its own picture (`viewport` in
`crates/epi-ui/src/dock.rs`), the symbol and colour it has on the start window.
With all six tools open the Dock showed the egret and six different pictures.
The name under each is still Epi Info Sieben: that needs an app bundle for
each tool. Not looked at: Cmd-Tab, and the Receive window.

## 3. Ctrl-Cmd-F

It opened Find; it should make the window full screen. This is mended in
`full_screen_key` (`apps/enter/src/lib.rs`), but nobody has tried it on a Mac.

**Tried on macOS 27.3.1:** in Enter, Ctrl-Cmd-F makes the window full screen,
the same keys bring it back, and Cmd-F still opens Find. Only Enter has the
key; the other tools were not tried.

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
