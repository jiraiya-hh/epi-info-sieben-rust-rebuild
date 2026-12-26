# EpiInfoSieben Link

A small Android app beside ODK Collect. Collect sends to an address inside the
phone, `http://127.0.0.1:PORT`. From there a record goes one of two ways: in a
locked file that the person sends by any messenger, or straight, encrypted, to
the computer named in the code from Enter (on trial). How to use it: [docs/phones.md](../docs/phones.md).

**On trial: use made-up records only.**

- With files, a record is kept in the app until the base's receipt names it
  (`src/forms.rs`; `src/serve.rs` is what ODK Collect talks to).
- Straight to a computer, only the codes are kept. A record stays in ODK Collect
  until the computer has answered that it is saved.
- `src/line.rs` is the line, `src/code.rs` reads the code, `src/android.rs` is
  what the Java side calls, `android/` is the screen and the service.
- It has its own `Cargo.lock` and is not part of the workspace.

## Build and test

    cargo test
    sh android/build.sh       # out/sieben-link.apk
    sh android/build.sh virtual   # out/virtual.apk, for an x86_64 virtual phone

`build.sh` needs no Android Studio, only the folder named in it with the NDK,
aapt2, ecj, r8 and apksig. The signing key is made on the first build, outside
this folder. Keep it: a phone takes an update only with the same key.

Without a phone: `sieben-link --grey FILE WIDTH --port 31000` reads the code
from a grey picture and opens the line on this computer. `--relay` never goes
directly, to see how a phone on a closed network fares.
