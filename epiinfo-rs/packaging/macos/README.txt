Epi Info Sieben — Rust Rebuild (macOS)

INDEPENDENT PROJECT — NOT CDC. This is an independent rebuild. It is not
made, endorsed, reviewed or supported by the U.S. Centers for Disease Control
and Prevention (CDC). CDC has no connection with it and no responsibility for
it; please do not contact CDC about it. Epi Info(TM) is a trademark of CDC,
used here only to say where this work comes from. CDC's official Epi Info:
https://www.cdc.gov/epiinfo

Drag Epi Info Sieben.app into Applications and double-click it. Enter, Analysis,
Dashboard and StatCalc share one program inside the app.
Map opens Dashboard in map mode. Nutrition opens the growth calculator in StatCalc.

On macOS 15, if the first launch is blocked, click Done. In System Settings,
open Privacy & Security, scroll to Security and click Open Anyway. Confirm with
your password or Touch ID and click Open.

Your work is kept in Documents/EpiInfo. Old Epi Info 7 projects (.mdb) open
directly. "epi" is the command-line tool (run it from Terminal).

If macOS stops "epi" at once ("Killed", exit code 137), it is still marked as
downloaded. Clear the mark once, in Terminal, from the folder that holds it:

    xattr -d com.apple.quarantine epi

Sieben is not signed with a paid Apple certificate yet, so macOS asks once
for the app (above) and once for this tool.
