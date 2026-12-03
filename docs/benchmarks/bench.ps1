<#
.SYNOPSIS
  Measures memory, cold start and resume time of the same web apps in PWA Runtime, Microsoft Edge
  and Google Chrome.

.DESCRIPTION
  Every product starts from its own empty profile under -WorkDir, so personal data, extensions and
  other tabs don't count. See README.md in this folder for the method and how to read the results.

  Close every PWA Runtime app and the manager first: the benchmark runs its own PWA Runtime hub, and
  Windows allows only one per user. Don't use the PC while it runs; windows open, minimize and
  close on their own.

.EXAMPLE
  ./docs/benchmarks/bench.ps1
.EXAMPLE
  ./docs/benchmarks/bench.ps1 -Runs 1 -ColdRuns 1 -SettleSeconds 20 -MinimizedSeconds 40   # quick check
#>
[CmdletBinding()]
param(
  [string[]]$Sites = @(
    'https://excalidraw.com/',
    'https://devdocs.io/',
    'https://squoosh.app/',
    'https://en.wikipedia.org/wiki/Main_Page',
    'https://news.ycombinator.com/',
    'https://www.youtube.com/',
    'https://www.google.com/maps'
  ),
  [ValidateSet('pwa-runtime', 'edge', 'chrome')][string[]]$Products = @('pwa-runtime', 'edge', 'chrome'),
  [ValidateSet('memory', 'cold', 'resume')][string[]]$Phases = @('memory', 'cold', 'resume'),
  # Memory runs per product. Each run opens all sites together.
  [int]$Runs = 3,
  # Cold start and resume measurements per site and product.
  [int]$ColdRuns = 5,
  # Wait after the last app opens before measuring.
  [int]$SettleSeconds = 60,
  # Wait after minimizing for the second minimized measurement. PWA Runtime sleeps apps after 30 s.
  [int]$MinimizedSeconds = 60,
  # Folder with pwa-runtime.exe and pwa-launch.exe (the installed copy by default).
  [string]$RuntimeDir = (Join-Path $env:LOCALAPPDATA 'pwa-runtime\bin'),
  [string]$WorkDir = (Join-Path $env:LOCALAPPDATA 'pwa-runtime-bench'),
  [string]$OutDir = (Join-Path $PSScriptRoot 'results'),
  [int]$DebugPort = 9333
)

$ErrorActionPreference = 'Stop'
. (Join-Path $PSScriptRoot 'lib.ps1')

$Browsers = @{
  edge   = @{ Exe = "${env:ProgramFiles(x86)}\Microsoft\Edge\Application\msedge.exe"; Name = 'msedge.exe' }
  chrome = @{ Exe = "$env:ProgramFiles\Google\Chrome\Application\chrome.exe"; Name = 'chrome.exe' }
}
$RuntimeLocal = Join-Path $WorkDir 'Local'
$RuntimeRoaming = Join-Path $WorkDir 'Roaming'
$RuntimeBin = Join-Path $RuntimeLocal 'pwa-runtime\bin'
$HubState = Join-Path $RuntimeLocal 'pwa-runtime\hub-state.json'

function Get-AppId([string]$Url) { ([uri]$Url).Host }
function Get-Origin([string]$Url) { $u = [uri]$Url; "$($u.Scheme)://$($u.Host)" }
function Get-UserDataDir([string]$Product) { Join-Path $WorkDir "$Product-profile" }

# PWA Runtime keeps everything under %LOCALAPPDATA% and its shortcuts under %APPDATA%, so pointing
# both at the work folder gives it an empty profile without touching the real installation.
function Invoke-RuntimeCommand([scriptblock]$Block, [string]$BrowserArgs) {
  $saved = $env:LOCALAPPDATA, $env:APPDATA, $env:WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS
  $env:LOCALAPPDATA = $RuntimeLocal
  $env:APPDATA = $RuntimeRoaming
  $env:WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS = $BrowserArgs
  try { & $Block } finally {
    $env:LOCALAPPDATA, $env:APPDATA, $env:WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS = $saved
  }
}

# Top processes of a product: the PWA Runtime hub, or the browser process of the benchmark profile.
function Get-Roots([string]$Product) {
  if ($Product -eq 'pwa-runtime') {
    @(Get-CimInstance Win32_Process -Filter "Name='pwa-launch.exe'" |
        Where-Object { $_.ExecutablePath -and $_.ExecutablePath.StartsWith($RuntimeBin, 'OrdinalIgnoreCase') } |
        ForEach-Object { [int]$_.ProcessId })
  } else {
    $profileDir = Get-UserDataDir $Product
    @(Get-CimInstance Win32_Process -Filter "Name='$($Browsers[$Product].Name)'" |
        Where-Object { $_.CommandLine -and $_.CommandLine.Contains($profileDir) -and $_.CommandLine -notmatch '--type=' } |
        ForEach-Object { [int]$_.ProcessId })
  }
}

function Get-ProductProcesses([string]$Product) {
  $roots = @(Get-Roots $Product)
  if ($roots.Count -eq 0) { return }
  Get-ProcessTree $roots
}

function Get-ProductWindows([string]$Product) {
  $ids = @(Get-ProductProcesses $Product)
  if ($ids.Count -eq 0) { return }
  @(Get-AppWindows $ids)
}

function Start-App([string]$Product, [string]$Url, [int]$Port = 0) {
  if ($Product -eq 'pwa-runtime') {
    $extra = if ($Port) { "--remote-debugging-port=$Port" } else { $null }
    Invoke-RuntimeCommand -BrowserArgs $extra {
      Start-Process (Join-Path $RuntimeBin 'pwa-launch.exe') -ArgumentList (Get-AppId $Url)
    }
  } else {
    $list = @(
      "--user-data-dir=`"$(Get-UserDataDir $Product)`"", '--no-first-run', '--no-default-browser-check',
      '--window-size=1200,800', "--app=$Url"
    )
    if ($Port) { $list += "--remote-debugging-port=$Port" }
    Start-Process $Browsers[$Product].Exe -ArgumentList $list
  }
}

function Wait-Windows([string]$Product, [int]$Count, [int]$TimeoutSeconds = 60) {
  $deadline = (Get-Date).AddSeconds($TimeoutSeconds)
  while ((Get-Date) -lt $deadline) {
    if (@(Get-ProductWindows $Product).Count -ge $Count) { return $true }
    Start-Sleep -Milliseconds 250
  }
  $false
}

function Start-AllApps([string]$Product, [int]$Port = 0) {
  foreach ($url in $Sites) {
    Start-App $Product $url $Port
    Start-Sleep -Seconds 3
  }
  if (-not (Wait-Windows $Product $Sites.Count)) {
    Write-Warning "$Product opened $(@(Get-ProductWindows $Product).Count) of $($Sites.Count) windows"
  }
}

# Closes every window like the user would and returns how many processes were still running after
# the grace period (those are then ended).
function Stop-Product([string]$Product, [int]$GraceSeconds = 20) {
  $ids = @(Get-ProductProcesses $Product)
  if ($ids.Count -eq 0) { return 0 }
  foreach ($w in Get-AppWindows $ids) { Close-Window $w.Hwnd }
  $deadline = (Get-Date).AddSeconds($GraceSeconds)
  while ((Get-Date) -lt $deadline -and @($ids | Where-Object { Get-Process -Id $_ -ErrorAction SilentlyContinue }).Count) {
    Start-Sleep -Milliseconds 250
  }
  $left = @($ids | Where-Object { Get-Process -Id $_ -ErrorAction SilentlyContinue })
  foreach ($id in $left) { Stop-Process -Id $id -Force -ErrorAction SilentlyContinue }
  Start-Sleep -Seconds 2
  $left.Count
}

$Results = [System.Collections.Generic.List[object]]::new()
function Add-Result([string]$Product, [string]$Phase, [string]$State, [int]$Run, [string]$Site, [string]$Metric, $Value) {
  $row = [pscustomobject]@{
    Time = (Get-Date).ToString('s'); Product = $Product; Phase = $Phase; State = $State; Run = $Run
    Site = $Site; Metric = $Metric; Value = $Value
  }
  $Results.Add($row)
  $row | Export-Csv -Path $CsvPath -Append -Encoding utf8
  Write-Host ("{0,-11} {1,-6} {2,-14} run {3} {4,-22} {5,-16} {6}" -f $Product, $Phase, $State, $Run, $Site, $Metric, $Value)
}

function Add-MemoryResult([string]$Product, [string]$State, [int]$Run) {
  $m = Measure-Memory (Get-ProductProcesses $Product)
  Add-Result $Product 'memory' $State $Run '' 'PrivateWSMiB' $m.PrivateWSMiB
  Add-Result $Product 'memory' $State $Run '' 'PrivateBytesMiB' $m.PrivateBytesMiB
  Add-Result $Product 'memory' $State $Run '' 'Processes' $m.Processes
}

function Invoke-MemoryRun([string]$Product, [int]$Run) {
  Start-AllApps $Product
  Start-Sleep -Seconds $SettleSeconds
  Add-MemoryResult $Product 'active' $Run
  foreach ($w in Get-ProductWindows $Product) { Invoke-SysCommand $w.Hwnd $SC_MINIMIZE }
  Start-Sleep -Seconds 10
  Add-MemoryResult $Product 'minimized-10s' $Run
  Start-Sleep -Seconds ($MinimizedSeconds - 10)
  Add-MemoryResult $Product "minimized-${MinimizedSeconds}s" $Run
  Add-Result $Product 'memory' 'closed' $Run '' 'LeftoverProcesses' (Stop-Product $Product)
}

function Invoke-ColdStart([string]$Product, [string]$Url, [int]$Run) {
  [void](Stop-Product $Product)
  $start = Get-EpochMs
  Start-App $Product $Url $DebugPort
  $loaded = Wait-PageLoad $DebugPort (Get-Origin $Url) $start
  if ($loaded) {
    Add-Result $Product 'cold' 'start' $Run (Get-AppId $Url) 'LoadMs' ([math]::Round($loaded - $start))
  } else {
    Write-Warning "$Product did not finish loading $Url"
  }
  [void](Stop-Product $Product 5)
}

function Get-HubStates {
  try { (Get-Content $HubState -Raw | ConvertFrom-Json).apps.PSObject.Properties | ForEach-Object { [string]$_.Value } } catch { @() }
}

function Invoke-ResumeRuns {
  Start-AllApps 'pwa-runtime' $DebugPort
  Start-Sleep -Seconds 20
  for ($run = 1; $run -le $ColdRuns; $run++) {
    foreach ($url in $Sites) {
      foreach ($w in Get-ProductWindows 'pwa-runtime') { Invoke-SysCommand $w.Hwnd $SC_MINIMIZE }
      Start-Sleep -Seconds 2
      Invoke-RuntimeCommand { & (Join-Path $RuntimeBin 'pwa-runtime.exe') sleep | Out-Null }
      $deadline = (Get-Date).AddSeconds(30)
      while ((Get-Date) -lt $deadline -and @(Get-HubStates | Where-Object { $_ -ne 'hibernated' }).Count) { Start-Sleep -Milliseconds 250 }
      Start-Sleep -Seconds 2

      $appId = Get-AppId $url
      $w = Get-ProductWindows 'pwa-runtime' | Where-Object { $_.Title -like "*$appId*" } | Select-Object -First 1
      if (-not $w) { Write-Warning "no window for $appId"; continue }
      $start = Get-EpochMs
      Invoke-SysCommand $w.Hwnd $SC_RESTORE
      [void][PwaBench.Native]::SetForegroundWindow($w.Hwnd)
      $loaded = Wait-PageLoad $DebugPort (Get-Origin $url) $start 30
      if ($loaded) {
        Add-Result 'pwa-runtime' 'resume' 'hibernated' $run $appId 'LoadMs' ([math]::Round($loaded - $start))
      } else {
        Write-Warning "pwa-runtime did not resume $appId"
      }
    }
  }
  [void](Stop-Product 'pwa-runtime')
}

function Write-Summary([string]$Path) {
  $lines = [System.Collections.Generic.List[string]]::new()
  $lines.Add('# Results')
  $lines.Add('')
  $lines.Add('Medians. Memory is the sum over all processes of each product with all sites open.')
  $memory = $Results | Where-Object Phase -EQ 'memory'
  if ($memory) {
    $lines.Add('')
    $lines.Add('| Product | State | Private working set (MiB) | Private bytes (MiB) | Processes |')
    $lines.Add('|---|---|---:|---:|---:|')
    foreach ($g in $memory | Where-Object State -NE 'closed' | Group-Object Product, State) {
      $p, $s = $g.Group[0].Product, $g.Group[0].State
      $ws = Get-Median ($g.Group | Where-Object Metric -EQ 'PrivateWSMiB' | ForEach-Object { [double]$_.Value })
      $pb = Get-Median ($g.Group | Where-Object Metric -EQ 'PrivateBytesMiB' | ForEach-Object { [double]$_.Value })
      $pc = Get-Median ($g.Group | Where-Object Metric -EQ 'Processes' | ForEach-Object { [double]$_.Value })
      $lines.Add("| $p | $s | $ws | $pb | $pc |")
    }
    $left = $memory | Where-Object Metric -EQ 'LeftoverProcesses' | Group-Object Product |
      ForEach-Object { "$($_.Name): $(($_.Group | Measure-Object { [int]$_.Value } -Sum).Sum)" }
    $lines.Add('')
    $lines.Add("Processes still running 20 s after closing every window (all runs): $($left -join ', ')")
  }
  foreach ($phase in 'cold', 'resume') {
    $rows = $Results | Where-Object Phase -EQ $phase
    if (-not $rows) { continue }
    $products = @($rows | Select-Object -ExpandProperty Product -Unique)
    $lines.Add('')
    $lines.Add($(if ($phase -eq 'cold') { '## Cold start: launch to load event (ms)' } else { '## Resume from sleep: restore to load event (ms)' }))
    $lines.Add('')
    $lines.Add("| Site | $($products -join ' | ') |")
    $lines.Add("|---|$(($products | ForEach-Object { '---:' }) -join '|')|")
    foreach ($site in $rows | Select-Object -ExpandProperty Site -Unique) {
      $cells = foreach ($p in $products) {
        Get-Median ($rows | Where-Object { $_.Product -eq $p -and $_.Site -eq $site } | ForEach-Object { [double]$_.Value })
      }
      $lines.Add("| $site | $($cells -join ' | ') |")
    }
  }
  $lines | Set-Content -Path $Path -Encoding utf8
  $lines | Write-Host
}

# --- Checks and setup ---

$other = @(Get-CimInstance Win32_Process -Filter "Name='pwa-launch.exe'" |
    Where-Object { -not ($_.ExecutablePath -and $_.ExecutablePath.StartsWith($RuntimeBin, 'OrdinalIgnoreCase')) })
if ($other.Count) { throw 'Close every PWA Runtime app and the manager first (pwa-launch.exe is running).' }
foreach ($p in $Products | Where-Object { $_ -ne 'pwa-runtime' }) {
  if (-not (Test-Path $Browsers[$p].Exe)) { throw "$p not found at $($Browsers[$p].Exe)" }
}
foreach ($f in 'pwa-runtime.exe', 'pwa-launch.exe') {
  if (-not (Test-Path (Join-Path $RuntimeDir $f))) { throw "$f not found in $RuntimeDir" }
}

foreach ($p in $Products) { [void](Stop-Product $p) }
if (Test-Path $WorkDir) { Remove-Item $WorkDir -Recurse -Force }
New-Item -ItemType Directory -Force $RuntimeBin, $RuntimeRoaming | Out-Null
Copy-Item (Join-Path $RuntimeDir 'pwa-runtime.exe'), (Join-Path $RuntimeDir 'pwa-launch.exe') $RuntimeBin

$RunDir = Join-Path $OutDir (Get-Date -Format 'yyyyMMdd-HHmm')
New-Item -ItemType Directory -Force $RunDir | Out-Null
$CsvPath = Join-Path $RunDir 'results.csv'

$os = Get-CimInstance Win32_OperatingSystem
$webview = Get-ItemProperty 'HKLM:\SOFTWARE\WOW6432Node\Microsoft\EdgeUpdate\Clients\{F3017226-FE2A-4295-8BDF-00C3A9A7E4C5}' -ErrorAction SilentlyContinue
[ordered]@{
  date        = (Get-Date).ToString('s')
  os          = "$($os.Caption) $($os.Version)"
  cpu         = (Get-CimInstance Win32_Processor | Select-Object -First 1).Name.Trim()
  memoryGiB   = [math]::Round((Get-CimInstance Win32_ComputerSystem).TotalPhysicalMemory / 1GB, 1)
  pwaRuntime  = (& (Join-Path $RuntimeBin 'pwa-runtime.exe') --version)
  webview2    = if ($webview) { $webview.pv } else { $null }
  edge        = if (Test-Path $Browsers.edge.Exe) { (Get-Item $Browsers.edge.Exe).VersionInfo.ProductVersion } else { $null }
  chrome      = if (Test-Path $Browsers.chrome.Exe) { (Get-Item $Browsers.chrome.Exe).VersionInfo.ProductVersion } else { $null }
  phases      = $Phases
  sites       = $Sites
  runs        = $Runs
  coldRuns    = $ColdRuns
  settleSeconds    = $SettleSeconds
  minimizedSeconds = $MinimizedSeconds
} | ConvertTo-Json | Set-Content (Join-Path $RunDir 'environment.json') -Encoding utf8

if ($Products -contains 'pwa-runtime') {
  Invoke-RuntimeCommand {
    foreach ($url in $Sites) {
      $out = & (Join-Path $RuntimeBin 'pwa-runtime.exe') install --url $url --yes 2>&1 | Out-String
      if ($LASTEXITCODE -ne 0) { throw "install failed for ${url}:`n$out" }
    }
  }
}

# First launch of each product creates its profile and fills caches; it isn't measured.
Write-Host 'Warming up'
foreach ($p in $Products) {
  Start-AllApps $p
  Start-Sleep -Seconds 15
  [void](Stop-Product $p)
}

# --- Measurements ---

try {
  if ($Phases -contains 'memory') {
    for ($run = 1; $run -le $Runs; $run++) { foreach ($p in $Products) { Invoke-MemoryRun $p $run } }
  }
  if ($Phases -contains 'cold') {
    for ($run = 1; $run -le $ColdRuns; $run++) {
      foreach ($url in $Sites) { foreach ($p in $Products) { Invoke-ColdStart $p $url $run } }
    }
  }
  if ($Phases -contains 'resume' -and $Products -contains 'pwa-runtime') { Invoke-ResumeRuns }
} finally {
  foreach ($p in $Products) { [void](Stop-Product $p) }
}

Write-Summary (Join-Path $RunDir 'summary.md')
Write-Host "Saved to $RunDir"
