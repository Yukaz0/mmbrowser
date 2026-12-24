<#
Measures how much memory a browser uses on a real Windows PC, with all its processes.

  powershell -ExecutionPolicy Bypass -File measure-ram.ps1
  powershell -ExecutionPolicy Bypass -File measure-ram.ps1 -Browser brave

Open the pages it lists, press Enter, then leave the computer alone until it is done.
Run it once for each browser, with the same pages. Nothing is sent anywhere.

"Private" is what Task Manager shows as Memory: the part no other process shares.
"Commit" also counts what Windows has moved to the page file.
"Pages" is the number of page processes. It is approximate: a frame from another site can add one.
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
    $all = @(Get-CimInstance Win32_Process -Property ProcessId, ParentProcessId, Name, CreationDate, CommandLine)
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

# Page processes, without extensions and without the one mmbrowser draws its own sidebar with.
# Empty when it cannot be told, as with Firefox, which names its processes in another way.
function Get-Pages($Tree, [string]$Name) {
    $lines = @($Tree.Values | ForEach-Object { $_.CommandLine })
    if (-not @($lines -match '--type=').Count) { return }
    $pages = @(@($lines -match '--type=renderer') -notmatch '--extension-process').Count
    if ($Name -eq 'mmbrowser') { $pages-- }
    [math]::Max(0, $pages)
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
    if ($count) { [pscustomobject]@{ Private = $private / 1MB; Commit = $commit / 1MB; Processes = $count; Pages = Get-Pages $tree $Name } }
}

function Get-Median($Values) {
    $v = @($Values | Sort-Object)
    $half = [math]::Floor($v.Count / 2)
    if ($v.Count % 2) { $v[$half] } else { ($v[$half - 1] + $v[$half]) / 2 }
}

$Browser = $Browser -replace '\.exe$', ''
if (-not $Now) {
    Write-Host "Open these pages in $Browser, one tab each, one right after the other:`n"
    $pages | ForEach-Object { Write-Host "  $_" }
    Write-Host "`nStay on the last page. Do not open a new tab, and do not close and reopen the browser:"
    Write-Host 'tabs from an earlier session are asleep and use no memory.'
    Read-Host "`nPress Enter as soon as the last page has loaded" | Out-Null
}
$tree = Get-Tree $Browser
if (-not $tree.Count) { throw "$Browser is not running." }

# mmbrowser keeps up to 6 pages awake, other browsers more.
$open = Get-Pages $tree $Browser
if ($null -ne $open -and $open -lt 5) {
    Write-Warning "Only about $open pages are awake, so this would not measure $($pages.Count) open tabs. Click through the tabs to wake them."
    if (-not $Now) { Read-Host 'Press Enter to measure, or Ctrl+C to stop' | Out-Null }
}

$samples = New-Object System.Collections.Generic.List[object]
$clock = [Diagnostics.Stopwatch]::StartNew()
Write-Host "`nMeasuring for $Minutes minutes. Do not touch the browser."
while ($true) {
    $s = Get-Sample $Browser
    if (-not $s) { throw "$Browser was closed before the end; nothing was saved." }
    $samples.Add($s)
    Write-Host ('{0,5:N0} s  private {1,6:N0} MB  commit {2,6:N0} MB  {3,3} processes  {4,3} pages' -f $clock.Elapsed.TotalSeconds, $s.Private, $s.Commit, $s.Processes, $s.Pages)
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
    StartPages     = $first[0].Pages
    EndPages       = $last[-1].Pages
    Minutes        = $Minutes
    PcMemoryGB     = [math]::Round($os.TotalVisibleMemorySize / 1MB)
    Windows        = $os.Version
}
# Written as a whole: -Append would drop the columns that a file from an older version lacks.
$runs = @(if (Test-Path -LiteralPath $Out) { Import-Csv -LiteralPath $Out }) + $result
$runs | Select-Object @($result.PSObject.Properties.Name) | Export-Csv -LiteralPath $Out -NoTypeInformation -Encoding UTF8
Write-Host "`nAll runs so far ($Out):"
Import-Csv -LiteralPath $Out | Format-Table Date, Browser, Note, StartMB, EndMB, EndCommitMB, StartProcesses, EndProcesses, StartPages, EndPages -AutoSize | Out-String -Width 160 | Write-Host
