<#
.SYNOPSIS
  Writes license notices for the third-party components built into the release executables.
  MIT, Apache-2.0 and similar licenses require their text to ship with binaries too.
  - Rust crates: only normal dependencies of pwa-runtime (the three executables); build and dev dependencies are left out.
  - Each distinct text appears once, under the list of crates that use it.
  - Also includes the Pretendard font (OFL) bundled in the manager UI.
.EXAMPLE
  ./scripts/third-party-licenses.ps1 -Out dist\THIRD_PARTY_LICENSES.txt
#>
param([Parameter(Mandatory)][string]$Out)
$ErrorActionPreference = 'Stop'
$root = Split-Path $PSScriptRoot -Parent
Push-Location $root
try {
  $meta = cargo metadata --format-version 1 --locked --filter-platform x86_64-pc-windows-msvc | ConvertFrom-Json
  if ($LASTEXITCODE -ne 0) { throw "cargo metadata failed" }
  $packages = @{}
  foreach ($p in $meta.packages) { $packages[$p.id] = $p }
  $nodes = @{}
  foreach ($n in $meta.resolve.nodes) { $nodes[$n.id] = $n }

  # Start from the executable crate and follow normal dependencies only.
  $start = ($meta.packages | Where-Object { $_.name -eq 'pwa-runtime' -and -not $_.source }).id
  $seen = [System.Collections.Generic.HashSet[string]]::new()
  $queue = [System.Collections.Generic.Queue[string]]::new()
  $queue.Enqueue($start)
  while ($queue.Count) {
    $id = $queue.Dequeue()
    if (-not $seen.Add($id)) { continue }
    foreach ($d in $nodes[$id].deps) {
      if ($d.dep_kinds | Where-Object { -not $_.kind }) { $queue.Enqueue($d.pkg) }
    }
  }
  $shipped = $seen | ForEach-Object { $packages[$_] } | Where-Object { $_.source } | Sort-Object name, version

  # Crates that ship no license file. Use the standard text with the copyright line from the repository's LICENSE.
  $mit = (Get-Content LICENSE-MIT -Raw -Encoding utf8) -replace 'Copyright \(c\) .*', '{0}'
  $known = @{
    'webview2-com'        = $mit -f 'Copyright (c) 2021 Bill Avery'   # github.com/wravery/webview2-rs/blob/main/LICENSE
    'webview2-com-macros' = $mit -f 'Copyright (c) 2021 Bill Avery'
    'webview2-com-sys'    = $mit -f 'Copyright (c) 2021 Bill Avery'
  }

  $texts = [ordered]@{}   # normalized text -> @{ Text; Crates }
  $missing = @()
  foreach ($p in $shipped) {
    $dir = Split-Path $p.manifest_path
    $files = @(Get-ChildItem $dir -File | Where-Object { $_.Name -match '^(LICEN[CS]E|COPYING|NOTICE)' })
    if ($p.license_file) { $files += Get-Item (Join-Path $dir $p.license_file) }
    $label = "$($p.name) $($p.version) ($($p.license))"
    $bodies = @($files | Sort-Object FullName -Unique | ForEach-Object { Get-Content $_.FullName -Raw -Encoding utf8 })
    if (-not $bodies -and $known.ContainsKey($p.name)) { $bodies = @($known[$p.name]) }
    if (-not $bodies) { $missing += $label; continue }
    foreach ($body in $bodies) {
      $text = $body.Trim()
      $key = ($text -replace '\s+', ' ')
      if (-not $texts.Contains($key)) { $texts[$key] = @{ Text = $text; Crates = [System.Collections.Generic.List[string]]::new() } }
      if (-not $texts[$key].Crates.Contains($label)) { $texts[$key].Crates.Add($label) }
    }
  }

  $rule = '=' * 78
  $sb = [System.Text.StringBuilder]::new()
  [void]$sb.AppendLine('pwa-runtime: third-party notices')
  [void]$sb.AppendLine('')
  [void]$sb.AppendLine('pwa-runtime is licensed under MIT OR Apache-2.0 (see LICENSE-MIT, LICENSE-APACHE).')
  [void]$sb.AppendLine("It includes the following $($shipped.Count) third-party Rust crates and one font.")
  [void]$sb.AppendLine('')
  foreach ($p in $shipped) { [void]$sb.AppendLine("  $($p.name) $($p.version)  $($p.license)") }
  [void]$sb.AppendLine('  Pretendard (subset, bundled in the manager UI)  OFL-1.1')
  if ($missing) {
    [void]$sb.AppendLine('')
    [void]$sb.AppendLine('Crates without a license file in their package (license by SPDX expression only):')
    foreach ($m in $missing) { [void]$sb.AppendLine("  $m") }
  }
  foreach ($entry in $texts.Values) {
    [void]$sb.AppendLine(''); [void]$sb.AppendLine($rule)
    foreach ($c in $entry.Crates) { [void]$sb.AppendLine($c) }
    [void]$sb.AppendLine($rule); [void]$sb.AppendLine('')
    [void]$sb.AppendLine($entry.Text)
  }
  [void]$sb.AppendLine(''); [void]$sb.AppendLine($rule)
  [void]$sb.AppendLine('Pretendard font (crates/manager/ui/fonts)')
  [void]$sb.AppendLine($rule); [void]$sb.AppendLine('')
  [void]$sb.AppendLine((Get-Content crates\manager\ui\fonts\OFL-Pretendard.txt -Raw -Encoding utf8).Trim())

  New-Item -ItemType Directory -Force (Split-Path $Out -Parent) | Out-Null
  [System.IO.File]::WriteAllText((Join-Path $root $Out), $sb.ToString(), [System.Text.UTF8Encoding]::new($false))
  Write-Host "$Out : $($shipped.Count) crates, $($texts.Count) distinct license texts, $($missing.Count) without a file"
} finally {
  Pop-Location
}
