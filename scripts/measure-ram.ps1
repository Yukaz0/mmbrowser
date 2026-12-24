<#
Measures how much memory a browser uses on a real Windows PC, with all its processes.

  powershell -ExecutionPolicy Bypass -File measure-ram.ps1
  powershell -ExecutionPolicy Bypass -File measure-ram.ps1 -Browser brave

Open the pages it lists, press Enter, then leave the computer alone until it is done.
Run it once for each browser, with the same pages. Nothing is sent anywhere.

"Private" is what Task Manager shows as Memory: the part no other process shares.
"Commit" also counts what Windows has moved to the page file.
#>
param(
    # Process name without .exe: mmbrowser, brave, chrome, msedge, firefox.
    [string]$Browser = 'mmbrowser',
    # mmbrowser puts a tab to sleep after 90 seconds, so shorter runs miss that.
    [ValidateRange(0.01, 120)][double]$Minutes = 4,
    [ValidateRange(1, 60)][int]$Every = 5,
    [string]$Note = '10 tabs',
    # Results of all runs, one line each, so that browsers can be compared.
    [string]$Out = (Join-Path ([Environment]::GetFolderPath('UserProfile')) 'mmbrowser-ram.csv'),
    # Start at once, for pages that are already open.
    [switch]$Now
)
$ErrorActionPreference = 'Stop'

$pages = @(
    'https://en.wikipedia.org/wiki/Web_browser'
    'https://www.youtube.com/'
    'https://www.reddit.com/r/programming/'
    'https://github.com/rust-lang/rust'
    'https://www.detik.com/'
    'https://www.theguardian.com/international'
    'https://news.ycombinator.com/'
    'https://stackoverflow.com/questions'
    'https://developer.mozilla.org/en-US/docs/Web'
    'https://www.bbc.com/news'
)

# The browser and everything it started. WebView2 runs as msedgewebview2.exe, and other programs
# use it too, so names alone would count too much.
function Get-Tree([string]$Name) {
    $all = @(Get-CimInstance Win32_Process -Property ProcessId, ParentProcessId, Name, CreationDate)
    $found = @{}
    $next = @($all | Where-Object { $_.Name -eq "$Name.exe" })
    while ($next.Count) {
        foreach ($p in $next) { $found[[uint32]$p.ProcessId] = $p }
        $next = @($all | Where-Object {
            $parent = $found[[uint32]$_.ParentProcessId]
            # Windows uses process numbers again: a child cannot be older than its parent.
            $parent -and -not $found.ContainsKey([uint32]$_.ProcessId) -and $_.CreationDate -ge $parent.CreationDate
        })
    }
    $found
}

function Get-Sample([string]$Name) {
    $tree = Get-Tree $Name
    if (-not $tree.Count) { return }
    $private = 0; $commit = 0; $count = 0
    foreach ($m in Get-CimInstance Win32_PerfFormattedData_PerfProc_Process -Property IDProcess, WorkingSetPrivate, PrivateBytes) {
        if ($tree.ContainsKey([uint32]$m.IDProcess)) {
            $private += $m.WorkingSetPrivate; $commit += $m.PrivateBytes; $count++
        }
    }
    if ($count) { [pscustomobject]@{ Private = $private / 1MB; Commit = $commit / 1MB; Processes = $count } }
}

function Get-Median($Values) {
    $v = @($Values | Sort-Object)
    $half = [math]::Floor($v.Count / 2)
    if ($v.Count % 2) { $v[$half] } else { ($v[$half - 1] + $v[$half]) / 2 }
}

$Browser = $Browser -replace '\.exe$', ''
if (-not $Now) {
    Write-Host "Close every other window of $Browser, then open these pages in it, one tab each:`n"
    $pages | ForEach-Object { Write-Host "  $_" }
    Read-Host "`nPress Enter when all of them have loaded" | Out-Null
}
if (-not (Get-Tree $Browser).Count) { throw "$Browser is not running." }

$samples = New-Object System.Collections.Generic.List[object]
$clock = [Diagnostics.Stopwatch]::StartNew()
Write-Host "`nMeasuring for $Minutes minutes. Do not touch the browser."
while ($true) {
    $s = Get-Sample $Browser
    if (-not $s) { throw "$Browser was closed before the end; nothing was saved." }
    $samples.Add($s)
    Write-Host ('{0,5:N0} s  private {1,6:N0} MB  commit {2,6:N0} MB  {3,3} processes' -f $clock.Elapsed.TotalSeconds, $s.Private, $s.Commit, $s.Processes)
    if ($clock.Elapsed.TotalMinutes -ge $Minutes) { break }
    Start-Sleep -Seconds $Every
}

# The first and the last quarter: before and after unused tabs went to sleep.
$part = [math]::Max(1, [math]::Floor($samples.Count / 4))
$first = $samples.GetRange(0, $part)
$last = $samples.GetRange($samples.Count - $part, $part)
$os = Get-CimInstance Win32_OperatingSystem
$result = [pscustomobject][ordered]@{
    Date           = Get-Date -Format 'yyyy-MM-dd HH:mm'
    Browser        = $Browser
    Note           = $Note
    StartMB        = [math]::Round((Get-Median $first.Private))
    EndMB          = [math]::Round((Get-Median $last.Private))
    EndCommitMB    = [math]::Round((Get-Median $last.Commit))
    StartProcesses = [math]::Round((Get-Median $first.Processes))
    EndProcesses   = [math]::Round((Get-Median $last.Processes))
    Minutes        = $Minutes
    PcMemoryGB     = [math]::Round($os.TotalVisibleMemorySize / 1MB)
    Windows        = $os.Version
}
$result | Export-Csv $Out -Append -NoTypeInformation -Encoding UTF8
Write-Host "`nAll runs so far ($Out):"
Import-Csv $Out | Format-Table Date, Browser, Note, StartMB, EndMB, EndCommitMB, StartProcesses, EndProcesses -AutoSize | Out-String -Width 160 | Write-Host
