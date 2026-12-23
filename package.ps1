# Builds a self-contained, distributable copy — everything a tester needs and nothing else.
#
#   .\package.ps1                 build and stage into dist\, then zip it
#   .\package.ps1 -Version 0.3.0  name the zip for that version instead of the date
#   .\package.ps1 -NoZip          stage only, for looking at what would ship
#   .\package.ps1 -NoBuild        package whatever is already in target\release
#   .\package.ps1 -Commit 6c95c8b name the build in the README for that commit (CI passes the
#                                 run's own); left out, it is this checkout's, marked -modified
#                                 when the working tree has uncommitted changes
#
# The layout is the one the app already expects when it is started with no arguments: it
# looks for `modules` NEXT TO THE EXECUTABLE (registry::modules_dir), so a tester runs the
# .exe and gets every module without a command line. Settings and logs are written beside
# the executable too, which is why the folder has to be somewhere writable — extracting into
# Program Files will not do.
[CmdletBinding()]
param(
  [string]$Version,
  [switch]$NoZip,
  [switch]$NoBuild,
  [string]$Commit
)

$ErrorActionPreference = "Stop"
$root = $PSScriptRoot
$rel = Join-Path $root "target\release"

# The build this package is, so that a report can be matched to the download it came from. It
# goes into the README's `Build:` line below. The application names its build itself, in the
# header every session writes to its log and in the title of its Modules window: the commit
# compiled into the executable (crates/app/src/main.rs, crates/host/src/build_info.rs). No
# build-info.txt is written beside it, because this script packages the executable of the
# checkout it runs in, so the two are the same build.
#
# Asked the same way the executable asks when it is compiled, so a package made here from a
# clean checkout names the same build in its README as the executable inside it does.
if (-not $Commit) {
  try { $Commit = (git -C $root describe --always --abbrev=7 --dirty=-modified '--exclude=*' 2>$null) } catch { $Commit = $null }
  if (-not $Commit) { $Commit = "unknown" }
  # A failed lookup is allowed; see the prism tag below for why the exit code is reset.
  $global:LASTEXITCODE = 0
}
$Commit = "$Commit".Trim()
# It is what a tester quotes from the README, so a value no build could have is refused here
# rather than shipped.
if ($Commit -notmatch '^[A-Za-z0-9._+-]{1,64}$') {
  throw "-Commit '$Commit' is not a commit: letters, digits and -._+ only, at most 64"
}

# The neural text recogniser's licences, asked for before anything is built. ONNX Runtime is
# linked into the executable and the model is embedded in it, so their licences go out with it,
# as both ask: ONNX Runtime's MIT licence with Microsoft's notices for what it is built from, and
# the model's Apache-2.0 licence with the notice that says which model it is. `ort`'s download
# carries neither of ONNX Runtime's files, so they are kept in the repository; a package without
# one of them, or without DirectML's two below, is not one that may be handed on, so it is
# refused, as a missing DLL is below.
#
# ONNX Runtime's notices are one release's, the release the ort-sys they were taken for links
# (crates\host\licences\onnxruntime\SOURCE.txt). Another ort-sys in Cargo.lock links another
# ONNX Runtime, so a package of that build with these notices is refused too.
$ortNotices = Join-Path $root "crates\host\licences\onnxruntime"
$models = Join-Path $root "crates\host\models"
$recogniserLicences = @(
  @{ From = (Join-Path $ortNotices "LICENSE");               To = "onnxruntime-MIT.txt" },
  @{ From = (Join-Path $ortNotices "ThirdPartyNotices.txt"); To = "onnxruntime-ThirdPartyNotices.txt" },
  @{ From = (Join-Path $models "LICENSE-Apache-2.0.txt");    To = "paddleocr-model-Apache-2.0.txt" },
  @{ From = (Join-Path $models "NOTICE.txt");                To = "paddleocr-model-NOTICE.txt" }
)
# And DirectML's, Windows only: DirectML.dll goes out beside the executable (below), under
# Microsoft's own terms for it, the LICENSE.txt and ThirdPartyNotices.txt of the NuGet package of
# its release, which `ort`'s download does not carry either (crates\host\licences\directml\SOURCE.txt
# says where they come from). Checked with the others, before anything is built.
$dmlTerms = Join-Path $root "crates\host\licences\directml"
$recogniserLicences += @(
  @{ From = (Join-Path $dmlTerms "LICENSE.txt");           To = "directml-LICENSE.txt" },
  @{ From = (Join-Path $dmlTerms "ThirdPartyNotices.txt"); To = "directml-ThirdPartyNotices.txt" }
)
$absent = @($recogniserLicences | Where-Object { -not (Test-Path $_.From -PathType Leaf) } | ForEach-Object { $_.From })
$ortSourceFile = Join-Path $ortNotices "SOURCE.txt"
if (-not (Test-Path $ortSourceFile -PathType Leaf)) { $absent += $ortSourceFile }
$dmlSourceFile = Join-Path $dmlTerms "SOURCE.txt"
if (-not (Test-Path $dmlSourceFile -PathType Leaf)) { $absent += $dmlSourceFile }
if ($absent) {
  throw "the neural text recogniser's licences are not all there, and a package without them may not be handed on:`n  " + ($absent -join "`n  ")
}
# key=value, one a line, `#` a comment: both SOURCE.txt files.
function Read-SourceFile([string]$path) {
  $kv = @{}
  foreach ($line in Get-Content $path) {
    if ($line -match '^\s*#') { continue }
    if ($line -match '^\s*([a-z0-9-]+)=(.*)$') { $kv[$Matches[1]] = $Matches[2].Trim() }
  }
  return $kv
}
$dmlSource = Read-SourceFile $dmlSourceFile
if (-not $dmlSource["version"] -or $dmlSource["sha256"] -notmatch '^[0-9A-Fa-f]{64}$') {
  throw "$dmlSourceFile names no DirectML release (version=) or no SHA-256 of its DLL (sha256=), so whose its terms are is not known"
}
$ortSource = Read-SourceFile $ortSourceFile
if (-not $ortSource["version"] -or -not $ortSource["ort-sys"]) {
  throw "$ortSourceFile names no ONNX Runtime (version=) or no ort-sys (ort-sys=), so whose its notices are is not known"
}
# Asked here, and again after the build: the build can rewrite Cargo.lock (an `ort` raised in
# Cargo.toml is locked only by the next cargo command), so the lock read here need not be the
# one the executable is built from.
function Assert-OrtSysOfNotices {
  $lock = Get-Content (Join-Path $root "Cargo.lock") -Raw
  $ortSys = if ($lock -match '(?m)^name = "ort-sys"\r?\nversion = "([^"]+)"') { $Matches[1] } else { $null }
  if (-not $ortSys) { throw "Cargo.lock builds no ort-sys, so which ONNX Runtime the executable links is not known" }
  if ($ortSys -ne $ortSource["ort-sys"]) {
    throw ("ONNX Runtime's notices in crates\host\licences\onnxruntime are those of ONNX Runtime " +
      "$($ortSource['version']), for ort-sys $($ortSource['ort-sys']), and Cargo.lock builds ort-sys " +
      "${ortSys}: replace LICENSE and ThirdPartyNotices.txt with those of the ONNX Runtime it links " +
      "(ort-sys's dist.txt names the release), from that release's tag, and both lines in SOURCE.txt")
  }
}
Assert-OrtSysOfNotices

if (-not $NoBuild) {
  # wxDragon needs this; set here rather than expecting a configured shell, exactly as
  # run-dev.ps1 does.
  if (-not $env:LIBCLANG_PATH) {
    $llvm = "C:\Program Files\Microsoft Visual Studio\18\Community\VC\Tools\Llvm\x64\bin"
    if (Test-Path $llvm) { $env:LIBCLANG_PATH = $llvm }
  }
  # A running copy holds its own .exe open, and cargo reports that as a link error that
  # looks nothing like "the app is running".
  Get-Process -Name automation-platform -ErrorAction SilentlyContinue | Stop-Process -Force
  Start-Sleep -Milliseconds 500
  Push-Location $root
  try { cargo build --release } finally { Pop-Location }
  if ($LASTEXITCODE -ne 0) { throw "build failed" }
  Assert-OrtSysOfNotices
}

# What has to be there, by name. Checked rather than copied blindly, because a missing one
# is only found by whoever starts the package: the executable imports DirectML.dll (the
# ONNX Runtime linked in does), so without it Windows does not start the application at all,
# and its log stays empty.
#
# The two speech client DLLs used to be here. They are not any more: prism reaches NVDA over
# raw RPC with stubs compiled into the binary, and is linked statically, so there is nothing
# beside the executable for speech at all.
$required = @(
  @{ Name = "automation-platform.exe";      Why = "the application" },
  @{ Name = "DirectML.dll";                 Why = "the second OCR engine (small text)" }
)

$stage = Join-Path $root "dist\AutomationPlatform"
if (Test-Path (Join-Path $root "dist")) { Remove-Item (Join-Path $root "dist") -Recurse -Force }
New-Item -ItemType Directory -Path $stage -Force | Out-Null

$missing = @()
foreach ($item in $required) {
  $src = Join-Path $rel $item.Name
  if (Test-Path $src) { Copy-Item $src $stage }
  else { $missing += "$($item.Name)  ($($item.Why))" }
}
if ($missing) {
  throw "not in target\release, so the package would be broken:`n  " + ($missing -join "`n  ")
}
# The DirectML.dll shipped is the one its terms are for: the release SOURCE.txt names, by the
# FileVersion it carries (1.15.4+241025-…), and that very file, by its hash. Another `ort` can
# bring another DirectML, whose package's terms are to be taken instead, and both lines changed.
$dmlShipped = Join-Path $stage "DirectML.dll"
$dmlVersion = (Get-Item $dmlShipped).VersionInfo.FileVersion
$dmlHash = (Get-FileHash $dmlShipped -Algorithm SHA256).Hash
if (-not "$dmlVersion".StartsWith("$($dmlSource['version'])+") -and "$dmlVersion" -ne $dmlSource['version']) {
  throw ("DirectML.dll in target\release is version '$dmlVersion', and the terms in " +
    "crates\host\licences\directml are those of DirectML $($dmlSource['version']): replace LICENSE.txt " +
    "and ThirdPartyNotices.txt with those of the NuGet package Microsoft.AI.DirectML of its release, " +
    "and version= and sha256= in SOURCE.txt")
}
if ($dmlHash -ne $dmlSource['sha256'].ToUpperInvariant()) {
  throw ("DirectML.dll in target\release (SHA-256 $dmlHash) is not the file crates\host\licences\directml\" +
    "SOURCE.txt names ($($dmlSource['sha256'])), although its version is: compare it with the DLL of the " +
    "NuGet package Microsoft.AI.DirectML $($dmlSource['version']) before changing sha256=")
}

# The modules, minus what only a developer needs. `calibration` is the big one: 123 captured
# screenshots and 66 MB, all of them evidence for coordinates rather than anything the app
# reads at runtime.
$skipDirs = @("calibration")
$modulesOut = Join-Path $stage "modules"
New-Item -ItemType Directory -Path $modulesOut -Force | Out-Null

$shipped = 0
Get-ChildItem (Join-Path $root "modules") -Directory |
  Where-Object { Test-Path (Join-Path $_.FullName "module.toml") } |
  ForEach-Object {
    $dest = Join-Path $modulesOut $_.Name
    Copy-Item $_.FullName $dest -Recurse
    foreach ($skip in $skipDirs) {
      $junk = Join-Path $dest $skip
      if (Test-Path $junk) { Remove-Item $junk -Recurse -Force }
    }
    $shipped++
  }
if ($shipped -eq 0) { throw "no modules found under $root\modules" }

# The documentation, made to work from the folder rather than from a web server — see
# docs-offline.ps1 for why that is a conversion and not a copy. Skipped rather than fatal when
# the site has never been built: a tester without docs still has a working application, and
# failing the whole package over them would be the wrong trade.
$docsOut = Join-Path $stage "docs"
if (Test-Path (Join-Path $root "docs-site\build")) {
  & (Join-Path $root "docs-offline.ps1") -Out $docsOut
} else {
  Write-Host "No built docs at docs-site\build — packaging without them."
  Write-Host "  Build them once with:  cd docs-site; npm run build"
}

# The licences. This is not paperwork for its own sake: the application is GPL-3.0-or-later
# and links prism, which is MPL-2.0, and MPL-2.0 section 3.2 requires that whoever receives
# the executable is told how to get the source of the covered files. prism's own NOTICE names
# every library it carries, since 1.0.0, but not their licence texts, which the Apache, MIT, BSD
# and Zlib ones ask to be passed on, so its whole LICENSES tree is shipped with it.
$licences = Join-Path $stage "licences"
New-Item -ItemType Directory -Path $licences -Force | Out-Null
Copy-Item (Join-Path $root "LICENSE") (Join-Path $licences "automation-platform-GPL-3.0.txt")
# By the names a macOS package gives them (package-macos.sh), checked at the top.
foreach ($item in $recogniserLicences) { Copy-Item $item.From (Join-Path $licences $item.To) }

$vendor = Join-Path $root "crates\prism-sys\vendor"
if (Test-Path (Join-Path $vendor "LICENSE")) {
  Copy-Item (Join-Path $vendor "LICENSE") (Join-Path $licences "prism-MPL-2.0.txt")
  Copy-Item (Join-Path $vendor "NOTICE")  (Join-Path $licences "prism-NOTICE.txt")
  Copy-Item (Join-Path $vendor "LICENSES") (Join-Path $licences "prism") -Recurse
  Push-Location $vendor
  $prismSha = (git rev-parse HEAD).Trim()
  # A tag is a nicety; its absence must not fail the packaging. `actions/checkout` fetches
  # submodules without tags, so on CI this finds nothing, leaves $LASTEXITCODE at 128 — and
  # because it is the last native command in this script, PowerShell then reports the whole
  # step as failed AFTER it has successfully written the zip. Reset deliberately, not
  # accidentally: the value belongs to a lookup that was allowed to come up empty.
  $prismTag = (git describe --tags 2>$null)
  if (-not $prismTag) { $prismTag = "no tag on this checkout" }
  $global:LASTEXITCODE = 0
  Pop-Location
} else {
  Write-Warning "crates\prism-sys\vendor is empty (git submodule update --init) — shipping without prism's licences"
  $prismSha = "unknown"
  $prismTag = "unknown"
}

@"
Licences
========

Automation Platform is free software under the GNU General Public License, version 3 or
later. The full text is in automation-platform-GPL-3.0.txt. The source is at
https://github.com/Timtam/osap

Speech on Windows goes through PRISM, which is used under the Mozilla Public License 2.0
(prism-MPL-2.0.txt). MPL-2.0 section 3.2 asks that you be told where its source is:

    https://github.com/ethindp/prism
    commit $prismSha  ($prismTag)

That commit is what this build was compiled from. prism in turn carries the libraries
whose licences are in the prism\ folder beside this file — fmt 12.2.2, highway 1.4.0,
simdutf 9.5.1, concurrentqueue, moderncom, djinni, wayland-protocols, NVGT, and NV
Access's NVDA controller RPC definitions — and its own NOTICE, in prism-NOTICE.txt,
says which of them is used on which system.

The neural text recogniser runs on ONNX Runtime $($ortSource['version']) by Microsoft, used under the
MIT licence (onnxruntime-MIT.txt), which is built from the projects whose notices are in
onnxruntime-ThirdPartyNotices.txt; it is linked into automation-platform.exe, from
https://github.com/microsoft/onnxruntime. Its model, inside the executable as well, is
PaddleOCR's, used under the Apache License 2.0 (paddleocr-model-Apache-2.0.txt), from
https://github.com/PaddlePaddle/PaddleOCR; paddleocr-model-NOTICE.txt says which.

DirectML.dll, beside the executable, is Microsoft's DirectML $($dmlSource['version']), the
redistributable library through which the neural text recogniser uses the graphics card. It is
Windows only, and it is not covered by the GPL: it is used under Microsoft's own terms for it,
in directml-LICENSE.txt, with the notices in directml-ThirdPartyNotices.txt, both from the
NuGet package Microsoft.AI.DirectML $($dmlSource['version']), $($dmlSource['nuget']).

The VPS Avenger preset database (modules\vps-avenger-presets\data) comes from the
avenger_control project, whose developer gave it to this project without restriction; it is
under the GPL like the rest. See modules\vps-avenger-presets\NOTICE.
"@ | Set-Content (Join-Path $licences "README.txt") -Encoding UTF8

# A note for whoever unpacks it. Short on purpose: the two things that actually go wrong are
# extracting somewhere unwritable and expecting a console window. The build comes first,
# because it is what a report has to name.
@"
Automation Platform — test build

Build: $Commit
The application names the same build at the start of every session in its log,
automation-platform.log, and in the title of its Modules window. Please mention it
when you report something.

To run: extract this folder somewhere you can write to (Documents or the Desktop —
NOT Program Files) and start automation-platform.exe.

There is no console window. The application runs in the system tray, and writes its
log to automation-platform.log beside the executable. Settings go to settings.toml in
the same place, so the whole folder is portable and can be deleted to reset.

Speech goes through whichever screen reader is running — NVDA, JAWS or ZoomText —
and through the system voice when there is none. Nothing has to be installed for
that: it is all inside the executable.

Licences are in the licences folder, including where to get the source.

The documentation is in docs\index.html — open it in a browser. It works from
this folder; no internet connection and no server are needed.

$shipped module(s) included.
"@ | Set-Content (Join-Path $stage "README.txt") -Encoding UTF8

$label = if ($Version) { $Version } else { Get-Date -Format "yyyy-MM-dd" }
$size = "{0:N1} MB" -f ((Get-ChildItem $stage -Recurse -File | Measure-Object Length -Sum).Sum / 1MB)
Write-Host "Staged $shipped module(s) into $stage  ($size), build $Commit"

if (-not $NoZip) {
  $zip = Join-Path $root "dist\AutomationPlatform-$label.zip"
  Compress-Archive -Path $stage -DestinationPath $zip -CompressionLevel Optimal
  $zipSize = "{0:N1} MB" -f ((Get-Item $zip).Length / 1MB)
  Write-Host "Wrote $zip  ($zipSize)"
}
