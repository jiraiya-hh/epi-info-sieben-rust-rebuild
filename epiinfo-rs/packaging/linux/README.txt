Epi Info Sieben — Rust Rebuild (Linux)

INDEPENDENT PROJECT — NOT CDC. This is an independent rebuild. It is not
made, endorsed, reviewed or supported by the U.S. Centers for Disease Control
and Prevention (CDC). CDC has no connection with it and no responsibility for
it; please do not contact CDC about it. Epi Info(TM) is a trademark of CDC,
used here only to say where this work comes from. CDC's official Epi Info:
https://www.cdc.gov/epiinfo

Run ./install.sh to install for yourself (no root): the programs go to
~/.local/bin and "Epi Info Sieben" appears in your applications menu. Or run
./epi-info straight from this folder.

epi-info opens the start window, with a button for each tool. Help has
a manual with a first lesson. To open a tool directly from this folder, run

  ./epi-info epi-enter      Make forms and enter data (Form Designer included)
  ./epi-info epi-analysis   Analysis
  ./epi-info epi-dashboard  Dashboard
  ./epi-info epi-statcalc   StatCalc calculators

After installation, ~/.local/bin also has short links for these tools,
for example ~/.local/bin/epi-enter. Use ./epi for command-line analysis.

Your work is kept in ~/Documents/EpiInfo. Old Epi Info 7 projects (.mdb)
open directly. Licence: Apache-2.0 (LICENSE); see NOTICE and
THIRD-PARTY-LICENSES.txt.
