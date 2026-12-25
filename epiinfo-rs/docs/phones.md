# Collect with phones

Enter can be the server for **ODK Collect**, the free Android app. The laptop
and the phones share a Wi-Fi for a few minutes in the morning and the evening.
In between, the phones need no network.

    Sieben form ──► phone form ──► ODK Collect ──► record ──► the open project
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
- Encryption on the way, except over Tailscale. The password is never sent as it is, but the records
  can be read by others on the same Wi-Fi. Use your own network with a password.

## Phones and laptops in different places

| Situation | How records reach the base |
|---|---|
| Everyone returns to one office | Same Wi-Fi, as above |
| A clinic with internet | Its laptop has the base's PostgreSQL project open. Phones send to the laptop, which saves at the base at once |
| A clinic with poor internet | Its laptop has a local copy (More → Take a local copy). Phones send to the laptop over Wi-Fi without internet; later the laptop sends all to the base. Not for forms with photos: a local copy does not hold them |
| Phones with internet, no laptop near | Tailscale on the phone and on the base computer. Choose the Tailscale address when starting. Encrypted on the way; the base computer must be on and receiving |

## When a record arrives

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
(the form), `http.rs` and `server.rs`, `receive.rs`. `Project::receive_record`
in `epi-data` saves. `phone_window.rs` is the window.

The rules are compared with ODK's own engine by `oracle/phone/CompareRules.java`
(82 rules, 10 sets of answers). Run it after any change to `expr.rs`: ODK's form
checker does not notice a function the phone does not have.
