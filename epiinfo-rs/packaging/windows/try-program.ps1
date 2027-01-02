# Try the finished Windows download, as a person would: start it, look at it,
# close it. Run by .github/workflows/windows.yml from the repository's root.
# Pictures of the windows go to pictures/: look at them, a check cannot see.
#
# It hides Microsoft's C runtime for a while, so never run it on your own
# computer.
param(
	[Parameter(Mandatory)] [string] $NewZip,
	# 0.12.1 needs the C runtime: it must fail, or the last check proves nothing
	[Parameter(Mandatory)] [string] $OldZip
)
if (-not $env:GITHUB_ACTIONS) { throw "Only for GitHub's computers: see the top of this file." }

$ErrorActionPreference = "Stop"
$PSNativeCommandUseErrorActionPreference = $false
[Console]::OutputEncoding = [Text.Encoding]::UTF8
$repo = (Get-Location).Path
$pictures = New-Item -ItemType Directory -Force "$repo/pictures"
$work = New-Item -ItemType Directory -Force "C:\SiebenTest"
$samples = "$repo/cdc-epi-info-7/Epi.Core/Projects/EColi"
$failed = 0

Add-Type -AssemblyName System.Windows.Forms, System.Drawing
Add-Type @"
using System; using System.Runtime.InteropServices;
public struct Box { public int Left, Top, Right, Bottom; }
public static class Win {
	[DllImport("user32.dll")] public static extern bool GetWindowRect(IntPtr w, out Box b);
	[DllImport("user32.dll")] public static extern bool SetForegroundWindow(IntPtr w);
}
"@

# One line of the report. A check that stops counts as failed; the next ones still run.
function Check([string] $name, [scriptblock] $test) {
	try { $said = & $test; $ok = $true } catch { $said = $_.Exception.Message; $ok = $false }
	if (-not $ok) { $script:failed++ }
	$line = "| $(if ($ok) { 'Pass' } else { '**FAIL**' }) | $name | $(($said -join ' ') -replace '\s+', ' ' -replace '\|', '/') |"
	Write-Host $line
	$line >> $env:GITHUB_STEP_SUMMARY
}

function Want($text, [string[]] $parts) {
	$flat = ($text -join "`n") -replace '[ \t]+', ' '
	foreach ($part in $parts) {
		if (-not $flat.Contains($part)) { throw "no '$part' in: $($flat.Substring(0, [Math]::Min(600, $flat.Length)))" }
	}
}

function Picture([string] $name) {
	$all = [Windows.Forms.Screen]::PrimaryScreen.Bounds
	$image = New-Object Drawing.Bitmap $all.Width, $all.Height
	[Drawing.Graphics]::FromImage($image).CopyFromScreen($all.Location, [Drawing.Point]::Empty, $all.Size)
	$image.Save("$pictures/$name.png")
}

# Start a tool and wait for its window, and for what is drawn in it.
function Open-Tool([string] $exe, [string[]] $words) {
	$p = if ($words) { Start-Process $exe $words -PassThru } else { Start-Process $exe -PassThru }
	foreach ($i in 1..120) {
		Start-Sleep -Milliseconds 500
		$p.Refresh()
		if ($p.HasExited) { throw "it ended at once, code 0x$('{0:X8}' -f $p.ExitCode)" }
		if ($p.MainWindowTitle -like "*Epi Info Sieben*" -and $p.Responding) {
			$script:waited = $i / 2
			Start-Sleep 3
			$p.Refresh()
			return $p
		}
	}
	Picture "no-window"
	Stop-Process $p
	throw "no window after a minute"
}

function Close-Tool($p) {
	[void] $p.CloseMainWindow()
	if (-not $p.WaitForExit(10000)) { Picture "not-closed"; Stop-Process $p; throw "it did not close" }
}

"`n| | Check | What happened |`n|---|---|---|" >> $env:GITHUB_STEP_SUMMARY
Expand-Archive $NewZip $work
Expand-Archive $OldZip "$work/old"
Copy-Item "$repo/epiinfo-rs/docs/manual/oswego.csv", "$samples/EColi.mdb" $work
Set-Location $work
$app = "$work\EpiInfoSieben\EpiInfoSieben.exe"
$epi = "$work\EpiInfoSieben\epi.exe"

# --- the command-line program -------------------------------------------
Check "Frequency: 46 ill, 29 not" {
	Want (& $epi freq oswego.csv ILL) "75 records, 22 variables", "Yes 46 61.33%", "No 29 38.67%"
}
Check "Table: odds ratio 23.4545, risk ratio 5.5741" {
	Want (& $epi tables oswego.csv VANILLA ILL) "23.4545 5.8410 94.1811", "5.5741 1.9383 16.0296"
}
Check "An Epi Info 7 project (.mdb) opens without Access" {
	Set-Content ecoli.pgm "READ {EColi.mdb}:FoodHistory`nFREQ ILL`nTABLES Beansprouts ILL"
	Want (& $epi run ecoli.pgm) "359 records", "Yes 276", "Yes 268 60 328", "3.1662"
}
Check "An Epi Info 7 project can be imported" {
	Want (& $epi import EColi.mdb ecoli.db 2>&1) "FoodHistory"
	Want (& $epi freq ecoli.db --form FoodHistory ILL) "Yes 276"
}
Check "20,000 conditions in one SELECT; 10,000 brackets give a message" {
	$list = (0..19999 | ForEach-Object { "AGE = $_" }) -join " OR "
	Set-Content long.pgm "READ {oswego.csv}`nSELECT $list`nFREQ ILL"
	Want (& $epi run long.pgm) "Total 75"
	Set-Content deep.pgm "READ {oswego.csv}`nSELECT $('(' * 10000)AGE$(')' * 10000) > 0"
	Want (& $epi run deep.pgm 2>&1) "more than 250 brackets"
}
Check "300,000 records" {
	$lines = Get-Content oswego.csv
	$w = New-Object IO.StreamWriter "$work\big.csv"
	$w.WriteLine($lines[0])
	$body = ($lines[1..75] -join "`n") + "`n"
	foreach ($i in 1..4000) { $w.Write($body) }
	$w.Close()
	$time = Measure-Command { $script:said = & $epi freq big.csv ILL }
	Want $script:said "Yes 184000"
	"$([Math]::Round($time.TotalSeconds, 2)) seconds"
}

# --- the windows ----------------------------------------------------------
Check "The first start" {
	$p = Open-Tool $app
	Picture "first-start"
	Close-Tool $p
	"window after $script:waited seconds"
}
Check "The start window is all above the taskbar" {
	$p = Open-Tool $app
	$box = New-Object Box
	[void] [Win]::GetWindowRect($p.MainWindowHandle, [ref] $box)
	$room = [Windows.Forms.Screen]::PrimaryScreen.WorkingArea
	Picture "start"
	Close-Tool $p
	$where = "bottom $($box.Bottom), room $($room.Width) x $($room.Bottom)"
	# a window's shadow counts, some pixels below what one sees
	if ($box.Bottom -gt $room.Bottom + 10 -or $box.Top -lt -10) { throw $where }
	$where
}
Check "Each tool opens on the screen, with a title of its own" {
	$tools = [ordered] @{
		"enter" = "epi-enter"; "forms" = "epi-enter --design"; "analysis" = "epi-analysis"
		"dashboard" = "epi-dashboard"; "maps" = "epi-dashboard --map"; "statcalc" = "epi-statcalc"
	}
	$titles = foreach ($name in $tools.Keys) {
		$p = Open-Tool $app ($tools[$name] -split " ")
		$p.MainWindowTitle
		Picture $name
		$box = New-Object Box
		[void] [Win]::GetWindowRect($p.MainWindowHandle, [ref] $box)
		Close-Tool $p
		$room = [Windows.Forms.Screen]::PrimaryScreen.WorkingArea
		if ($box.Bottom -gt $room.Bottom + 10 -or $box.Right -gt $room.Right + 10) {
			throw "$name goes to $($box.Right), $($box.Bottom): room $($room.Width) x $($room.Bottom)"
		}
	}
	if (@($titles | Sort-Object -Unique).Count -ne 6) { throw ($titles -join "; ") }
	$titles -join "; "
}
Check "A folder with spaces and Burmese letters" {
	$folder = New-Item -ItemType Directory "$work\စမ်းသပ် test"
	Copy-Item EpiInfoSieben, oswego.csv $folder -Recurse
	Want (& "$folder\EpiInfoSieben\epi.exe" freq "$folder\oswego.csv" ILL) "Yes 46"
	$p = Open-Tool "$folder\EpiInfoSieben\EpiInfoSieben.exe" "epi-analysis"
	Picture "burmese-folder"
	Close-Tool $p
}
Check "Analysis runs a program and draws a graph" {
	Set-Content oswego.pgm "READ {oswego.csv}`nTABLES VANILLA ILL`nGRAPH DATEONSET GRAPHTYPE=""Epi Curve"" INTERVAL=""1 Hours"""
	$p = Start-Process $app "epi-analysis", "oswego.pgm", "--run", "--screenshot", "$pictures\analysis-result.png" -PassThru
	if (-not $p.WaitForExit(60000)) { Stop-Process $p; throw "no picture after a minute" }
	if (-not (Test-Path "$pictures\analysis-result.png")) { throw "no picture" }
}
Check "Form After: the message comes first, then the window closes" {
	$code = "Form`nAfter`nDIALOG ""Please lock the cupboard.""`nEnd-After`nEnd-Form"
	$code | python -I -c "import sqlite3,sys;c=sqlite3.connect('ecoli.db');c.execute('update metaViews set CheckCode=?',(sys.stdin.read(),));c.commit()"
	$p = Open-Tool $app "epi-enter", "ecoli.db", "--form", "FoodHistory"
	Picture "enter-record"
	[void] $p.CloseMainWindow()
	Start-Sleep 3
	if ($p.HasExited) { throw "it closed without the message" }
	Picture "closing-message"
	[void] [Win]::SetForegroundWindow($p.MainWindowHandle)
	[Windows.Forms.SendKeys]::SendWait("{ENTER}")
	if (-not $p.WaitForExit(10000)) { Picture "closing-stuck"; Stop-Process $p; throw "it stayed open after Enter" }
}
Check "Nothing is written outside the program's folder" {
	$outside = "$env:APPDATA\EpiInfo-rs", "$([Environment]::GetFolderPath('MyDocuments'))\EpiInfo" | Where-Object { Test-Path $_ }
	if ($outside) { throw "found $outside" }
	(Get-ChildItem "$work\EpiInfoSieben\Data" -Recurse -File | Select-Object -First 5).Name -join ", "
}

# --- without Microsoft's C runtime, as on a fresh Windows -----------------
$hidden = @()
$path = $env:PATH
# other programs on this computer bring a C runtime too
$env:PATH = "$env:WINDIR\System32;$env:WINDIR"
foreach ($dll in Get-ChildItem "$env:WINDIR\System32\vcruntime140*.dll", "$env:WINDIR\System32\msvcp140*.dll") {
	takeown /f $dll.FullName | Out-Null
	icacls $dll.FullName /grant "${env:USERNAME}:F" | Out-Null
	Rename-Item $dll.FullName "$($dll.Name).hidden"
	$hidden += $dll.FullName
}
Check "Without the C runtime 0.12.1 does not start (so this check is real)" {
	if (Test-Path "$env:WINDIR\System32\vcruntime140.dll") { throw "the C runtime is still there" }
	$old = (Get-ChildItem "$work\old" -Recurse -Filter EpiInfoSieben.exe).FullName
	$p = Start-Process $old -PassThru
	Start-Sleep 8
	$p.Refresh()
	Picture "old-without-runtime"
	if ($p.HasExited) { return "ended, code 0x$('{0:X8}' -f $p.ExitCode)" }
	$title = $p.MainWindowTitle
	Stop-Process $p
	if ($title -like "Epi Info Sieben*") { throw "it started: $title" }
	"only an error box: '$title'"
}
Check "Without the C runtime the new one starts" {
	$p = Open-Tool $app
	Picture "new-without-runtime"
	Close-Tool $p
	Want (& $epi freq oswego.csv ILL) "Yes 46"
}
$env:PATH = $path
foreach ($dll in $hidden) { Rename-Item "$dll.hidden" (Split-Path $dll -Leaf) }

if ($failed) { throw "$failed checks failed" }
