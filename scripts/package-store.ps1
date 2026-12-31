# Creates an unsigned MSIX for later Microsoft Store submission. No account,
# certificate, Store API, privilege changes or uploads; invoke on Windows only
# after the actual Partner Center product identity has been provided.
[CmdletBinding()]
param(
  [Parameter(Mandatory=$true)][string] $Binary,
  [Parameter(Mandatory=$true)][string] $Output
)
$ErrorActionPreference = 'Stop'
Set-StrictMode -Version Latest
if ($env:OS -ne 'Windows_NT') { throw 'The Windows SDK is required.' }
$root = Split-Path -Parent $PSScriptRoot
$manifestScript = Join-Path $PSScriptRoot 'store-manifest.py'
& python $manifestScript --validate-only
if ($LASTEXITCODE -ne 0) { throw 'Actual Partner Center identity and Store version are required.' }
if ($env:PIDAILEY_STORE_AUMID -cne "$($env:MS_STORE_PACKAGE_FAMILY)!Pidailey") {
  throw 'The Store build environment requires the exact package-specific notification identity.'
}
$binaryPath = (Resolve-Path -LiteralPath $Binary).Path
$binaryName = Split-Path -Leaf $binaryPath
if ($binaryName -notin @('pidailey-desktop.exe','Pidailey.exe')) {
  throw 'Expected the standalone Pidailey executable, not an installer.'
}
if (-not (Test-Path -LiteralPath $binaryPath -PathType Leaf)) { throw 'Binary is missing.' }

# Verify the x64 Windows PE header rather than assuming the extension.
$reader = [System.IO.BinaryReader]::new([System.IO.File]::OpenRead($binaryPath))
try {
  if ($reader.BaseStream.Length -lt 128 -or $reader.ReadUInt16() -ne 0x5a4d) { throw 'Invalid executable.' }
  $reader.BaseStream.Position = 0x3c
  $offset = $reader.ReadUInt32()
  if ($offset -gt $reader.BaseStream.Length - 24) { throw 'Invalid PE offset.' }
  $reader.BaseStream.Position = $offset
  if ($reader.ReadUInt32() -ne 0x00004550 -or $reader.ReadUInt16() -ne 0x8664) {
    throw 'Expected an x64 Windows PE executable.'
  }
  $reader.BaseStream.Position = $offset + 22
  if (($reader.ReadUInt16() -band 0x2000) -ne 0) { throw 'A DLL is not a standalone application.' }
} finally { $reader.Dispose() }

$sdkRoot = Join-Path ${env:ProgramFiles(x86)} 'Windows Kits\10\bin'
$sdk = Get-ChildItem -LiteralPath $sdkRoot -Directory |
  Where-Object { $_.Name -match '^10\.\d+\.\d+\.\d+$' } |
  Sort-Object { [version]$_.Name } -Descending |
  Where-Object { Test-Path -LiteralPath (Join-Path $_.FullName 'x64\makeappx.exe') -PathType Leaf } |
  Select-Object -First 1
if (-not $sdk) { throw 'Windows SDK MakeAppx.exe was not found.' }
$makeappx = Join-Path $sdk.FullName 'x64\makeappx.exe'

# Never overwrite a previously prepared package.
$outputDir = [System.IO.Path]::GetFullPath($Output)
if (Test-Path -LiteralPath $outputDir) { throw 'Choose a fresh output directory.' }
$workspace = Join-Path ([System.IO.Path]::GetTempPath()) ('pidailey-msix-' + [guid]::NewGuid().ToString('N'))
$stage = Join-Path $workspace 'stage'
$unpacked = Join-Path $workspace 'unpacked'
try {
  New-Item -ItemType Directory -Path (Join-Path $stage 'Assets') -Force | Out-Null
  Copy-Item -LiteralPath $binaryPath -Destination (Join-Path $stage 'Pidailey.exe')
  # Windows Tauri resolves Resource to the directory containing the EXE.
  # Do not rely on --no-bundle to place resources or copy target directories.
  $verifyResources = Join-Path $PSScriptRoot 'verify-bundled-resources.py'
  & python -B $verifyResources --platform windows --resource-root (Join-Path $root 'src-tauri') --copy-to $stage
  if ($LASTEXITCODE -ne 0) { throw 'Store resource closure staging failed.' }
  & python $manifestScript --output (Join-Path $stage 'AppxManifest.xml')
  if ($LASTEXITCODE -ne 0) { throw 'Manifest generation failed.' }

  # Exact existing app logo, resized to the three required Store assets.
  Add-Type -AssemblyName System.Drawing
  $assetSizes = [ordered]@{ 'Square44x44Logo.png'=44; 'Square150x150Logo.png'=150; 'StoreLogo.png'=50 }
  $logo = [Drawing.Image]::FromFile((Join-Path $root 'src-tauri\icons\icon.png'))
  try {
    foreach ($name in $assetSizes.Keys) {
      $size = $assetSizes[$name]
      $bitmap = [Drawing.Bitmap]::new($size,$size,[Drawing.Imaging.PixelFormat]::Format32bppArgb)
      try {
        $graphics = [Drawing.Graphics]::FromImage($bitmap)
        try {
          $graphics.Clear([Drawing.Color]::Transparent)
          $graphics.InterpolationMode = [Drawing.Drawing2D.InterpolationMode]::HighQualityBicubic
          $graphics.DrawImage($logo,0,0,$size,$size)
        } finally { $graphics.Dispose() }
        $bitmap.Save((Join-Path (Join-Path $stage 'Assets') $name), [Drawing.Imaging.ImageFormat]::Png)
      } finally { $bitmap.Dispose() }
    }
  } finally { $logo.Dispose() }

  $filename = 'Pidailey-store-' + $env:MS_STORE_VERSION + '-x64.msix'
  $package = Join-Path $workspace $filename
  & $makeappx pack /d $stage /p $package
  if ($LASTEXITCODE -ne 0 -or -not (Test-Path -LiteralPath $package -PathType Leaf)) {
    throw 'MSIX packaging/validation failed.'
  }
  & $makeappx unpack /p $package /d $unpacked
  if ($LASTEXITCODE -ne 0) { throw 'MSIX unpack verification failed.' }

  $sourceHash = (Get-FileHash -Algorithm SHA256 -LiteralPath $binaryPath).Hash
  $packagedHash = (Get-FileHash -Algorithm SHA256 -LiteralPath (Join-Path $unpacked 'Pidailey.exe')).Hash
  if ($sourceHash -ne $packagedHash) { throw 'Packaged executable differs.' }
  & python -B $verifyResources --platform windows --resource-root $unpacked
  if ($LASTEXITCODE -ne 0) { throw 'Store packaged resource closure differs.' }
  & python $manifestScript --verify (Join-Path $unpacked 'AppxManifest.xml')
  if ($LASTEXITCODE -ne 0) { throw 'Packaged manifest differs; review rather than publishing.' }
  foreach ($name in $assetSizes.Keys) {
    $original = Join-Path (Join-Path $stage 'Assets') $name
    $copy = Join-Path (Join-Path $unpacked 'Assets') $name
    if ((Get-FileHash -LiteralPath $original).Hash -ne (Get-FileHash -LiteralPath $copy).Hash) {
      throw 'Packaged logo differs.'
    }
    $img = [Drawing.Image]::FromFile($copy)
    try {
      if ($img.Width -ne $assetSizes[$name] -or $img.Height -ne $assetSizes[$name]) { throw 'Logo size differs.' }
    } finally { $img.Dispose() }
  }

  New-Item -ItemType Directory -Path $outputDir | Out-Null
  Copy-Item -LiteralPath $package -Destination (Join-Path $outputDir $filename)
  $hash = (Get-FileHash -Algorithm SHA256 -LiteralPath (Join-Path $outputDir $filename)).Hash.ToLowerInvariant()
  Set-Content -LiteralPath (Join-Path $outputDir 'SHA256SUMS.txt') -Value ("$hash  $filename") -Encoding ascii
  Write-Output 'Unsigned Microsoft Store submission package verified locally; not signed, installed, or submitted.'
} finally {
  # Only the unique temporary workspace created above is disposable.
  if (Test-Path -LiteralPath $workspace) { Remove-Item -LiteralPath $workspace -Recurse -Force }
}
