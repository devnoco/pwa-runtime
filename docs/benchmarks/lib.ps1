# Helpers for bench.ps1: process trees, memory counters, top-level windows and the DevTools protocol.

Set-StrictMode -Version 3.0

if (-not ('PwaBench.Native' -as [type])) {
  Add-Type -Namespace PwaBench -Name Native -MemberDefinition @'
public delegate bool EnumProc(IntPtr hWnd, IntPtr lParam);
[DllImport("user32.dll")] public static extern bool EnumWindows(EnumProc cb, IntPtr lParam);
[DllImport("user32.dll")] public static extern uint GetWindowThreadProcessId(IntPtr hWnd, out uint pid);
[DllImport("user32.dll", CharSet = CharSet.Unicode)] public static extern int GetWindowText(IntPtr hWnd, System.Text.StringBuilder s, int n);
[DllImport("user32.dll")] public static extern bool IsWindowVisible(IntPtr hWnd);
[DllImport("user32.dll")] public static extern IntPtr GetWindow(IntPtr hWnd, uint cmd);
[DllImport("user32.dll")] public static extern bool PostMessage(IntPtr hWnd, uint msg, IntPtr w, IntPtr l);
[DllImport("user32.dll")] public static extern bool SetForegroundWindow(IntPtr hWnd);
'@
}

$WM_CLOSE = 0x0010
$WM_SYSCOMMAND = 0x0112
$SC_MINIMIZE = 0xF020
$SC_RESTORE = 0xF120

function Get-EpochMs { [DateTimeOffset]::UtcNow.ToUnixTimeMilliseconds() }

# The given processes and all their descendants. A child must be newer than its parent, so a reused
# process ID is not mistaken for a child.
function Get-ProcessTree([int[]]$RootIds) {
  $all = @(Get-CimInstance Win32_Process -Property ProcessId, ParentProcessId, CreationDate)
  $byId = @{}
  $byParent = @{}
  foreach ($p in $all) {
    $byId[[int]$p.ProcessId] = $p
    $parent = [int]$p.ParentProcessId
    if (-not $byParent.ContainsKey($parent)) { $byParent[$parent] = [System.Collections.Generic.List[object]]::new() }
    $byParent[$parent].Add($p)
  }
  $seen = [System.Collections.Generic.HashSet[int]]::new()
  $queue = [System.Collections.Generic.Queue[object]]::new()
  foreach ($id in $RootIds) { if ($byId.ContainsKey($id)) { $queue.Enqueue($byId[$id]) } }
  while ($queue.Count) {
    $p = $queue.Dequeue()
    if (-not $seen.Add([int]$p.ProcessId)) { continue }
    $kids = $byParent[[int]$p.ProcessId]
    if ($kids) { foreach ($c in $kids) { if ($c.CreationDate -ge $p.CreationDate) { $queue.Enqueue($c) } } }
  }
  [int[]]@($seen)
}

# Private working set is the "Memory" column of Task Manager; private bytes is committed memory,
# including what Windows has paged out.
function Measure-Memory([int[]]$ProcessIds) {
  $set = [System.Collections.Generic.HashSet[int]]::new()
  foreach ($id in $ProcessIds) { [void]$set.Add($id) }
  $rows = @(Get-CimInstance Win32_PerfRawData_PerfProc_Process -Property IDProcess, WorkingSetPrivate, PrivateBytes |
      Where-Object { $_.IDProcess -ne 0 -and $set.Contains([int]$_.IDProcess) })
  [double]$ws = 0
  [double]$bytes = 0
  foreach ($r in $rows) {
    $ws += $r.WorkingSetPrivate
    $bytes += $r.PrivateBytes
  }
  [pscustomobject]@{
    Processes       = $rows.Count
    PrivateWSMiB    = [math]::Round($ws / 1MB, 1)
    PrivateBytesMiB = [math]::Round($bytes / 1MB, 1)
  }
}

# Visible, titled, unowned top-level windows of the given processes.
function Get-AppWindows([int[]]$ProcessIds) {
  $set = [System.Collections.Generic.HashSet[int]]::new()
  foreach ($id in $ProcessIds) { [void]$set.Add($id) }
  $found = [System.Collections.Generic.List[object]]::new()
  $callback = {
    param($hwnd, $unused)
    $procId = [uint32]0
    [void][PwaBench.Native]::GetWindowThreadProcessId($hwnd, [ref]$procId)
    if ($set.Contains([int]$procId) -and [PwaBench.Native]::IsWindowVisible($hwnd) -and
        [PwaBench.Native]::GetWindow($hwnd, 4) -eq [IntPtr]::Zero) {
      $text = [System.Text.StringBuilder]::new(512)
      [void][PwaBench.Native]::GetWindowText($hwnd, $text, 512)
      if ($text.Length -gt 0) { $found.Add([pscustomobject]@{ Hwnd = $hwnd; Title = $text.ToString() }) }
    }
    $true
  }.GetNewClosure()
  [void][PwaBench.Native]::EnumWindows([PwaBench.Native+EnumProc]$callback, [IntPtr]::Zero)
  $found.ToArray()
}

# Same message the title bar buttons send.
function Invoke-SysCommand([IntPtr]$Hwnd, [int]$Command) {
  [void][PwaBench.Native]::PostMessage($Hwnd, $WM_SYSCOMMAND, [IntPtr]$Command, [IntPtr]::Zero)
}

function Close-Window([IntPtr]$Hwnd) {
  [void][PwaBench.Native]::PostMessage($Hwnd, $WM_CLOSE, [IntPtr]::Zero, [IntPtr]::Zero)
}

function Get-CdpPages([int]$Port) {
  # The reply is a JSON array, which Invoke-RestMethod passes on as one object; unroll it first.
  try {
    $targets = Invoke-RestMethod "http://127.0.0.1:$Port/json/list" -TimeoutSec 2
    @($targets | ForEach-Object { $_ } | Where-Object { $_.PSObject.Properties['type'] -and $_.type -eq 'page' })
  } catch { @() }
}

function Invoke-CdpEvaluate([string]$WebSocketUrl, [string]$Expression) {
  $ws = [System.Net.WebSockets.ClientWebSocket]::new()
  $cts = [System.Threading.CancellationTokenSource]::new(5000)
  try {
    [void]$ws.ConnectAsync([uri]$WebSocketUrl, $cts.Token).GetAwaiter().GetResult()
    $request = @{ id = 1; method = 'Runtime.evaluate'; params = @{ expression = $Expression; returnByValue = $true } } |
      ConvertTo-Json -Compress -Depth 5
    $bytes = [Text.Encoding]::UTF8.GetBytes($request)
    [void]$ws.SendAsync([ArraySegment[byte]]::new($bytes), 'Text', $true, $cts.Token).GetAwaiter().GetResult()
    $buffer = [byte[]]::new(65536)
    while ($true) {
      $text = [System.Text.StringBuilder]::new()
      do {
        $r = $ws.ReceiveAsync([ArraySegment[byte]]::new($buffer), $cts.Token).GetAwaiter().GetResult()
        [void]$text.Append([Text.Encoding]::UTF8.GetString($buffer, 0, $r.Count))
      } until ($r.EndOfMessage)
      $reply = $text.ToString() | ConvertFrom-Json
      if ($reply.PSObject.Properties['id'] -and $reply.id -eq 1) {
        if ($reply.PSObject.Properties['result'] -and $reply.result.result.PSObject.Properties['value']) { return $reply.result.result.value }
        return $null
      }
    }
  } catch {
    return $null
  } finally {
    $ws.Dispose()
    $cts.Dispose()
  }
}

# Waits for a page on the origin whose load event ended after SinceMs and returns that time (Unix ms).
function Wait-PageLoad([int]$Port, [string]$Origin, [double]$SinceMs, [int]$TimeoutSeconds = 60) {
  # The target's URL already names the site while the document is still the initial about:blank
  # (PWA Runtime creates every window that way), so the document itself must be on the origin.
  $expression = "(() => { if (location.origin !== '$Origin') return 0; " +
    "const n = performance.getEntriesByType('navigation')[0]; " +
    "return n && n.loadEventEnd > 0 ? performance.timeOrigin + n.loadEventEnd : 0 })()"
  $deadline = (Get-Date).AddSeconds($TimeoutSeconds)
  while ((Get-Date) -lt $deadline) {
    foreach ($page in Get-CdpPages $Port) {
      if (-not $page.url.StartsWith($Origin)) { continue }
      $loaded = Invoke-CdpEvaluate $page.webSocketDebuggerUrl $expression
      if ($loaded -and [double]$loaded -gt $SinceMs) { return [double]$loaded }
    }
    Start-Sleep -Milliseconds 100
  }
  $null
}

function Get-Median([double[]]$Values) {
  if (-not $Values -or $Values.Count -eq 0) { return $null }
  $sorted = @($Values | Sort-Object)
  $mid = [int][math]::Floor($sorted.Count / 2)
  if ($sorted.Count % 2) { $sorted[$mid] } else { ($sorted[$mid - 1] + $sorted[$mid]) / 2 }
}
