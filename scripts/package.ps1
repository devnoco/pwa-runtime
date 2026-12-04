<#
.SYNOPSIS
  Builds the release packages.
    dist\pwa-runtime-<ver>-win-x64.zip        : the three executables, the extension folder (developer mode, with key), INSTALL.md / INSTALL.ko.md,
                                                LICENSE-MIT, LICENSE-APACHE, THIRD_PARTY_LICENSES.txt
    dist\pwa-runtime-<ver>-win-x64.zip.sig    : ed25519 signature of that zip (checked by runtime self-update)
    dist\pwa-runtime-extension-<ver>-store.zip : extension for store upload (manifest key removed)
.EXAMPLE
  ./scripts/package.ps1
#>
$ErrorActionPreference = 'Stop'
$root = Split-Path $PSScriptRoot -Parent
Push-Location $root
try {
  $ver =(Select-String -Path crates\cli\Cargo.toml -Pattern '^version = "(.+)"').Matches[0].Groups[1].Value
  # The runtime and the extension are released together under one version; zip names rely on it.
  $versions = [ordered]@{ 'extension/manifest.json' = (Get-Content extension\manifest.json -Raw -Encoding utf8 | ConvertFrom-Json).version }
  foreach ($toml in Get-ChildItem crates\*\Cargo.toml) {
    $versions[$toml.FullName.Substring($root.Length + 1)] = (Select-String -Path $toml -Pattern '^version = "(.+)"').Matches[0].Groups[1].Value
  }
  $mismatched = $versions.GetEnumerator() | Where-Object { $_.Value -ne $ver }
  if ($mismatched) {
    throw "version mismatch (crates/cli is $ver): " + (($mismatched | ForEach-Object { "$($_.Key)=$($_.Value)" }) -join ', ')
  }
  cargo build --release
  if ($LASTEXITCODE -ne 0) { throw "cargo build failed" }
  $dist = Join-Path $root 'dist'
  $name = "pwa-runtime-$ver-win-x64"
  $stage = Join-Path $dist $name
  if (Test-Path $stage) { Remove-Item $stage -Recurse -Force }
  New-Item -ItemType Directory -Force "$stage\extension" | Out-Null

  foreach ($exe in 'pwa-runtime.exe', 'pwa-launch.exe', 'pwa-native-host.exe') { Copy-Item "target\release\$exe" $stage }
  $extensionFiles = 'manifest.json', 'popup.html', '_locales', 'styles', 'scripts', 'fonts', 'icons'
  foreach ($f in $extensionFiles + 'EXTENSION_ID', 'README.md', 'README.ko.md') { Copy-Item "extension\$f" "$stage\extension" -Recurse }
  # The browser refuses to load an extension whose default_locale has no messages file.
  $locale = (Get-Content extension\manifest.json -Raw -Encoding utf8 | ConvertFrom-Json).default_locale
  if ($locale -and -not (Test-Path "$stage\extension\_locales\$locale\messages.json")) { throw "extension package is missing _locales\$locale\messages.json" }
  # Licenses: this project's, and notices for third-party components built into the executables.
  foreach ($f in 'LICENSE-MIT', 'LICENSE-APACHE') { Copy-Item $f $stage }
  & "$PSScriptRoot\third-party-licenses.ps1" -Out "dist\$name\THIRD_PARTY_LICENSES.txt"

  @"
# Installing PWA Runtime $ver

[한국어](INSTALL.ko.md)

Requirements: Windows 10/11 (x64) and the WebView2 Runtime (included in Windows 11)

1. Double-click pwa-runtime.exe and answer the question, or open PowerShell or cmd in this folder and run the command below. No admin rights are needed.
   ``````
   .\pwa-runtime.exe setup
   ``````
   - If a blue "Windows protected your PC" window appears, choose "More info" and then "Run anyway". The program isn't code-signed yet, so Windows doesn't recognize it.
   - Places the executables in %LOCALAPPDATA%\pwa-runtime\bin and adds that folder to PATH.
   - Registers the browser extension host and adds PWA Runtime to "Settings > Apps > Installed apps".
2. (Optional) Browser extension: add PWA Runtime Installer from the Chrome Web Store (https://chromewebstore.google.com/detail/pcmfiffemkedkkpblcnkdcbcohlopaik) or Microsoft Edge Add-ons (https://microsoftedge.microsoft.com/addons/detail/oonmdmokehjlfmgcgiaillllhknpmhee). To use the copy in this zip instead, open edge://extensions or chrome://extensions, turn on Developer mode, choose "Load unpacked" and select the extension folder.
3. Install an app: extension button > "Install as app", or in a new terminal:
   ``````
   pwa-runtime install --url https://example.com/
   ``````

Uninstall: "Settings > Apps > Installed apps > PWA Runtime > Uninstall", or ``pwa-runtime setup --uninstall``
(add ``--purge-apps`` to delete app data too)
"@ | Set-Content "$stage\INSTALL.md" -Encoding utf8

  @"
# PWA Runtime $ver 설치

[English](INSTALL.md)

요구 사항: Windows 10/11 (x64), WebView2 런타임(Windows 11 기본 포함)

1. pwa-runtime.exe를 더블클릭하고 질문에 답하거나, 이 폴더에서 PowerShell 또는 cmd를 열고 아래 명령을 실행합니다. 관리자 권한은 필요 없습니다.
   ``````
   .\pwa-runtime.exe setup
   ``````
   - 파란색 "Windows의 PC 보호" 창이 뜨면 "추가 정보"를 누르고 "실행"을 누릅니다. 아직 코드 서명을 하지 않아서 Windows가 이 프로그램을 알아보지 못해 뜨는 창입니다.
   - 실행 파일을 %LOCALAPPDATA%\pwa-runtime\bin에 배치하고 PATH에 추가합니다.
   - 브라우저 확장용 호스트를 등록하고, "설정 > 앱 > 설치된 앱"에 PWA Runtime을 등록합니다.
2. (선택) 브라우저 확장: Chrome 웹 스토어(https://chromewebstore.google.com/detail/pcmfiffemkedkkpblcnkdcbcohlopaik)나 Microsoft Edge 추가 기능(https://microsoftedge.microsoft.com/addons/detail/oonmdmokehjlfmgcgiaillllhknpmhee)에서 PWA Runtime 설치 도우미를 추가합니다. 이 zip에 든 확장을 쓰려면 edge://extensions 또는 chrome://extensions에서 개발자 모드를 켜고, "압축 풀린 확장 로드"로 extension 폴더를 선택합니다.
3. 앱 설치: 확장 버튼 > "앱으로 설치", 또는 새 터미널에서
   ``````
   pwa-runtime install --url https://example.com/
   ``````

제거: "설정 > 앱 > 설치된 앱 > PWA Runtime > 제거" 또는 ``pwa-runtime setup --uninstall``
(앱 데이터까지 지우려면 ``--purge-apps``를 붙입니다)
"@ | Set-Content "$stage\INSTALL.ko.md" -Encoding utf8

  $zip = Join-Path $dist "$name.zip"
  if (Test-Path $zip) { Remove-Item $zip }
  Compress-Archive -Path "$stage\*" -DestinationPath $zip
  # The secret key lives outside the repository (%USERPROFILE%\.pwa-runtime-release\signing.key).
  cargo run -q --release -p release-sign -- sign $zip
  if ($LASTEXITCODE -ne 0) { throw "signing failed" }
  # Check the final zip and .sig against the public key installed runtimes trust.
  cargo run -q --release -p release-sign -- verify $zip
  if ($LASTEXITCODE -ne 0) { throw "signature check failed" }

  # Store upload: without `key` the store assigns a new ID, which must be allowed with setup --extension-id.
  $storeStage = Join-Path $dist "extension-store"
  if (Test-Path $storeStage) { Remove-Item $storeStage -Recurse -Force }
  New-Item -ItemType Directory -Force $storeStage | Out-Null
  foreach ($f in $extensionFiles | Where-Object { $_ -ne 'manifest.json' }) { Copy-Item "extension\$f" $storeStage -Recurse }
  $m = Get-Content extension\manifest.json -Raw -Encoding utf8 | ConvertFrom-Json
  $m.PSObject.Properties.Remove('key')
  $m | ConvertTo-Json -Depth 10 | Set-Content "$storeStage\manifest.json" -Encoding utf8
  $storeZip = Join-Path $dist "pwa-runtime-extension-$ver-store.zip"
  if (Test-Path $storeZip) { Remove-Item $storeZip }
  Compress-Archive -Path "$storeStage\*" -DestinationPath $storeZip

  Get-ChildItem $dist -Filter *.zip | Select-Object Name, @{n = 'MB'; e = { [math]::Round($_.Length / 1MB, 2) } } | Format-Table -AutoSize
} finally {
  Pop-Location
}
