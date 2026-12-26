# Work offline and send records later

**Take a local copy.** **Form only** (default) makes a SQLite file with the
form, pages, fields, check code and choice tables. **Form and records** adds
active records with their original `GlobalRecordId`s. Copy from one server
snapshot, then use Enter offline.

Both databases use `metaViews`, `metaPages` and `metaFields` for the design.
The form table holds `UniqueKey`, `GlobalRecordId`, `RECSTATUS`, `FKEY` and
save details. The `<form><PageId>` tables hold answers keyed by `GlobalRecordId`.

A SQLite table stores the form name, fingerprint, copy time, optional sending
hours and server address. Use `postgres_security.rs`'s `stored_address` to strip
passwords and keep TLS settings. Reconnect through `Db::postgres` and ask for a
password when needed.

**Keep track.** A local send log keeps the agreed answers, status and server
`LastSaveTime` by `GlobalRecordId` at copy and after confirmed sends. It gives
both sides a starting point without changing form tables. New IDs and edited
answers are pending. Check server `LastSaveTime` when present and always compare
typed answers and status. Times can be blank or equal, and deletes change
`RECSTATUS` to `0` without updating the time.

**Send to the base.** Show “Records not sent yet: 12” on open. Reuse the
preview and dated SQLite backup flow in `record_import.rs`. Show new, changed
and conflicting records. **Back up and send** backs up the local file first.

1. In one PostgreSQL transaction, lock the design and data tables against
   writes. Recheck the fingerprint and previewed rows. If either changed, stop
   for a fresh preview or form update.
2. For each pending record, match by `GlobalRecordId`. Insert a new ID into
   the main and page tables with a server-assigned `UniqueKey`. For an existing
   ID, update only locally changed answers if the server still matches the
   log. If both sides changed since the copy or last confirmed send, keep the
   server row and list the ID and differing fields for review. Treat a missing
   or deleted server row for a copied ID, or a new ID already in use, as a
   conflict.
3. Commit all accepted rows together. A failure before commit rolls them back.
   Log confirmed answers and leave conflicts and later edits pending. Save the
   attempted values before sending. After a lost commit reply, an exact match
   confirms those values without a write. Otherwise, run the same checks.

**Update the local form.** Fingerprint the ordered design, check code, rules
and choice tables. If it differs from the copy, show “The form changed on the
server” and block sending. Back up SQLite and apply compatible changes in one
local transaction. Keep records, IDs and pending edits. Start new fields blank.
If any saved answers would be lost or reinterpreted, keep the old copy and ask
for help. Save the new fingerprint with the update.

**When the server is off.** Keep the count visible and show a notice without a
dialog. “The base isn't reachable now. Your 12 records are safe on this computer;
send them later.” Show the base's optional sending hours next to Send as a note.

**Limits.** No offline deletes and restores. Leave server deletions in place.
Refuse forms with record attachments or images. Tell the user which
feature blocks copying.

**Grids.** Both kinds of copies keep the grid design. A copy with records
also keeps the active rows in order. Sending replaces the active rows in a grid
that changed. Deleted rows at the base stay in place. If the clinic login lacks
access, the base saves a file for others again to restore it. They keep using
their own files.

**Tests.** Use a local SQLite file and the existing `EPI_PG` test setup. Try
both copy options, offline entry, send twice, concurrent edits, conflicts with
blank or equal save times, a stopped server, a changed form and a safe update.
Fail midway to check rollback. Lose the commit reply and retry. Check the
backup, the excluded cases and that the saved address contains no password.

**Decisions (the owner, 22 December 2026)**

- **The base sorts out conflicts.** In the same send transaction, write one
  row per conflict to a server table (`SiebenConflicts`: GlobalRecordId,
  form, clinic copy name, local and server answers, time). The clinic sees
  “3 records need the base's check” and keeps them pending; the base sees
  the list in Enter, compares both versions and decides.
- **The base sets sending hours once**, in a small server table
  (`SiebenSettings`). Each copy reads it when it copies and when it sends.
- **Simple forms only** in the first release. Linked forms came on 26 December
  2026, see below.

**Locking.** Lock only the records being sent (`SELECT ... FOR UPDATE` on
their GlobalRecordIds) plus a short check of the form fingerprint, not whole
tables, so people entering live on the server are not blocked.

**Linked forms (26 December 2026).** A copy holds the whole family
(`offline/family.rs`): the form, all forms its buttons open and all forms that
open it. Records are sent parents first, in one transaction, with their `FKEY`.
A record whose parent is deleted or missing at the base would be out of sight
there, so it becomes a conflict with `parent_missing`. Once the parent is back,
the next send takes it in. The fingerprint covers the family. For one form alone
it is as before, because clinics hold copies: a test pins it.

**From any network (26 December 2026, on trial).** `apps/enter/src/clinic_line.rs`
opens an iroh line from the clinic's Enter to the base's, as EpiInfoSieben Link does for
phones. The base leads each connection to its own PostgreSQL on 127.0.0.1, but
first reads PostgreSQL's opening message: only the clinic login and the shared
database pass. Enter does not receive where `pg_hba.conf` says `trust`. The
clinic file holds the base's public key (`SiebenOfflineLine`).

**Without a server.** The base can be a plain project file. Its Enter answers
questions over an encrypted iroh line (`apps/enter/src/computers`): which forms
there are, a copy of one, what a send would do, and the send itself. The rules
are the ones above; `crates/epi-data/src/project/offline/line.rs` asks and
answers them, and both sides use the same comparison code. The key holds the
base's address and a pass word; the copy keeps it, and a new key at the base
shuts the old one out.
