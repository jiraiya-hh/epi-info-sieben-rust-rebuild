# Collect with phones

Enter can send a form to phones and receive their records. An Android phone
uses our free app, **EpiInfoSieben Collect**, or the original **ODK Collect** it
is made from. The laptop and the phones share a Wi-Fi for a few minutes in the
morning and the evening. In between, the phones need no network.

Only the steps, without the details:
[Sending records to the base](sending-records.md).

    Sieben form ──► phone form ──► app on the phone ──► record ──► the open project
                                                                   (file or PostgreSQL)

The phone never talks to the database. The laptop receives each record and
saves it in the project that is open, so several laptops can receive into one
shared PostgreSQL project.

## What the phone does

| In Sieben | On the phone |
|---|---|
| Text, number, date, time, phone | The same, with length and range limits |
| Yes/No, checkbox, option, legal values, comment legal | Choose one |
| Codes | Choose one; a list that depends on another choice is narrowed |
| Latitude and longitude pair | One GPS question |
| Image | Camera; made smaller, about 1 MB |
| Required, repeat last value, defaults | The same |
| Show only if, checks, calculated fields | The same, where the phone can (below) |
| Pages and groups | Titles above the questions |

## What it does not do

The window lists what applies to the form at hand.

- Grids and linked records: add them in Enter later.
- Epi Info check code written by hand.
- Rules that join or order texts, or use functions phones lack. Sieben still
  applies them when the record arrives.
- Seeing whether an ID is already used. A second `A1` is saved as `A1-2`, and
  the window says so.
- Encryption on the way from the original ODK Collect or the web page, except
  over Tailscale: others on the same Wi-Fi could read those records. Use your own
  network with a password. EpiInfoSieben Collect encrypts its records.

## One code for all phones

    the code = a web link ──┬── EpiInfoSieben Collect ── form file ◄ locked records ► receipt
                            └── camera ── web page ──┬── Android: opens the app
                                                     └── others: the form in the browser

- **EpiInfoSieben Collect** takes the same form file as a phone far away, and
  sends the same locked files. Only the way is shorter: the answer to a file is
  its receipt. So the app needs no password, the records are encrypted on the
  Wi-Fi, and a record leaves the phone only when a receipt names it.
- The original ODK Collect reads only its own kind of code. Enter shows that one
  behind **Using the original ODK Collect?**

## iPhone, iPad, or any browser

While it receives, Enter also gives the form as a web page. Nothing is
installed. The page follows the same rules as the app, and the base checks and
saves the record the same way.

- **It needs the Wi-Fi.** The device must reach the base to open the page and to
  send. The app is the way to work without a network.
- **It keeps no record.** Until **Send**, the answers are also in the memory of
  the browser tab, in case the browser loads the page again. They go when the
  record is sent or the tab is closed. Photos are not kept there. Answers that
  repeat from record to record stay until the tab is closed.
- **No GPS.** Browsers give a page the place only over https. People can type
  latitude and longitude.
- **The address holds a secret word.** Whoever has it can get the empty form and
  send records, but cannot read any. Share the code privately.
- Photos are made smaller, and the place written inside them is left out.
- Tried on a real Android phone, and in Chromium and WebKit, the engine of
  Safari, on Linux. Not yet tried on a real iPhone or iPad, nor with a photo from
  a phone's camera.

## Phones and laptops in different places

| Situation | How records reach the base |
|---|---|
| Everyone returns to one office | Same Wi-Fi, as above |
| Other laptops, no phones | The base gives a key; they take the form, enter records offline and send ([steps](sending-records.md#1-computers-on-the-same-wi-fi)) |
| A place with internet | Its laptop has the base's PostgreSQL project open. Phones send to the laptop, which saves at the base at once |
| A place with poor internet | Its laptop has a local copy (**Take a local copy**). Phones send to the laptop over Wi-Fi without internet; later the laptop sends all to the base. Not for forms with photos: a local copy does not hold them |
| Phones far away | A locked file by any messenger or email, with the app EpiInfoSieben Collect ([steps](sending-records.md#4-phones-far-away)) |
| Phones with internet, no laptop near | Tailscale on the phone and on the base computer. Choose the Tailscale address when starting. Encrypted on the way; the base computer must be on and receiving |

## Far away, with a file

    base ── form for phones ──► EpiInfoSieben Collect
    base ◄── locked file ────── EpiInfoSieben Collect
    base ── receipt ──────────► EpiInfoSieben Collect

- [EpiInfoSieben Collect](https://github.com/jiraiya-hh/epi-info-sieben-collect)
  (on trial) does it alone. It is made from ODK Collect and has our Rust part
  inside (`phone-helper`, feature `inside-collect`).
- The phone keeps each record until the receipt names it. The base's project file
  holds the key that opens the files: back it up.
- A record without a place in the form at the base is named there, left out of
  the receipt, and stays on the phone.

**The older way** needs two apps, EpiInfoSieben Link beside ODK Collect. The
files are the same, so the base sees no difference.

- ODK Collect needs no settings: Link gives it an address inside the phone each
  time. The form names that address too, so ODK's own **Send** also goes to Link,
  whatever server its project has.
- Tried on a virtual phone with Android 11 and ODK Collect 2026.4.1.

## Straight over the internet, with EpiInfoSieben Link (on trial)

A way for phones with internet and no laptop near, without accounts.
The small helper app **EpiInfoSieben Link** runs on the phone beside ODK Collect.

    ODK Collect ──► EpiInfoSieben Link ══ encrypted (iroh) ══► Enter ──► the open project
        on the phone                                   on the base computer

1. In Enter, choose **Far away, straight over the internet (on trial)**, then **Start receiving**.
   Send the code to the phones with **Save the code as a picture…**, privately:
   whoever has it can send records.
2. On the phone, add the code in EpiInfoSieben Link, then add a project with the same
   code in ODK Collect. Download the form.
3. Collect without a network.
4. Later: internet on, EpiInfoSieben Link on, Enter receiving. Send from ODK Collect.

- The code names the computer by its key, so it goes on working when the
  computer changes networks. One phone can keep the codes of several computers.
- A record that reaches another project is refused, and stays on the phone.
  A copy of a project counts as the same project: receive in one of them only.
- When there is no direct way, everything passes, still encrypted, through a
  public relay of the iroh project. It is slow: a photo of 2.5 MB took a minute
  in our test, a record without photos about a second. iroh's public servers
  see the computer's key and network addresses, not the records.
- The helper is not in an app store: `sieben-link.apk` is on the
  [releases page](https://github.com/jiraiya-hh/epi-info-sieben-rust-rebuild/releases/latest). It has no Burmese yet.

## When a record arrives

- The window shows which phone sent it (the start of its ID), and the record
  keeps the whole ID in `FirstSaveLogonName`, as `phone aB3dE6…`. Enter shows it beside
  the record (**From phone aB3dE6…**); the lists in Analysis leave that column
  out. It is the app's own ID, made when the app is
  installed: a new installation has a new one, and it is not a phone number.
- It keeps the ID the phone gave it. Sent twice, it is saved once, and a
  correction made in the office stays.
- The phone is told "sent" only after the record is saved. On anything else it
  keeps the record.
- Outside a limit, or a required answer missing: saved, and listed to look at.
- An answer the form cannot hold (a question or an option removed since):
  refused, with the reason. The record stays on the phone.
- Calculated fields are worked out again here, except those that use today's
  date: those keep the day of the visit.

## For developers

`apps/enter/src/phone/`: `rules.rs` and `expr.rs` (rules as XPath), `xform.rs`
(the form), `server.rs`, `web.rs` and `page/` (the form in a browser), `receive.rs`, `file.rs` (phones far away).
`crates/epi-phone` is what Enter and the phone app share: the locked file and HTTP. `Project::receive_record`
in `epi-data` saves. `phone_window.rs` is the window. `far.rs` is the line for phones on
other networks; the app at its other end is in [`phone-helper/`](../phone-helper/README.md).

The rules are compared with ODK's own engine by `oracle/phone/CompareRules.java`
(82 rules, 10 sets of answers). Run it after any change to `expr.rs`: ODK's form
checker does not notice a function the phone does not have.
`page/rules.js` reads the same rules in a browser; `oracle/phone/compare-page.js`
compares it in the same way, and `oracle/phone/try-page.js` uses the page as a
person does.
