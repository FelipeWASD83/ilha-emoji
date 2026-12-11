# Installs Island Emoji (Emojis da Ilha) for the current user, without admin:
#   %LOCALAPPDATA%\Programs\IlhaEmoji\IlhaEmoji.exe
#   a Start Menu shortcut with the app's own icon
# Installing changes nothing in Windows: the emoji only change when you press Apply in the app (that one asks for
# admin permission). -NoStart: does not open the app at the end.
#
# From the source folder:       powershell -ExecutionPolicy Bypass -File ferramentas\install.ps1
# From an unpacked release zip: powershell -ExecutionPolicy Bypass -File install.ps1
# Uninstall:                    powershell -ExecutionPolicy Bypass -File ferramentas\install.ps1 -Remove
#   (if the emoji are swapped, it first puts the Windows ones back: one admin prompt. Cancel it and nothing is
#   removed.)
#
# For installers that test in a throwaway folder (the Desktop Glow setup): -Root and -ShortcutDir move the install
# folder and the shortcut folder. Without them everything goes where it always went.
param(
    [string]$From = "",
    [switch]$Remove,
    [switch]$NoStart,
    [string]$Root = "",
    [string]$ShortcutDir = ""
)
$ErrorActionPreference = "Stop"

$root = if ($Root) { $Root } else { Join-Path $env:LOCALAPPDATA "Programs\IlhaEmoji" }
$menuDir = if ($ShortcutDir) { $ShortcutDir } else { [Environment]::GetFolderPath("Programs") }
$pt = (Get-UICulture).Name -like "pt*"
$name = if ($pt) { "Emojis da Ilha" } else { "Island Emoji" }
$menu = Join-Path $menuDir "$name.lnk"
$exe = Join-Path $root "IlhaEmoji.exe"

function Stop-App {
    if (Test-Path $exe) {
        & $exe --quit | Out-Null
        Start-Sleep -Milliseconds 400
    }
    Get-Process -Name "IlhaEmoji" -ErrorAction SilentlyContinue | Where-Object { $_.Path -and $_.Path.StartsWith($root, [StringComparison]::OrdinalIgnoreCase) } | Stop-Process -Force
}

if ($Remove) {
    if (Test-Path $exe) {
        # piping makes PowerShell wait for a window program and fills $LASTEXITCODE
        $status = (& $exe status --json | Out-String) | ConvertFrom-Json
        if ($status.state -ne "original") {
            Write-Host "Os emojis estao trocados; voltando aos do Windows antes de desinstalar (vai pedir permissao)."
            & $exe revert | Out-Host
            if ($LASTEXITCODE -eq 3) { Write-Host "Cancelado. Nada foi removido."; exit 3 }
            if ($LASTEXITCODE -ne 0) { throw "Nao consegui voltar ao original (codigo $LASTEXITCODE). Nada foi removido." }
        }
    }
    Stop-App
    foreach ($n in "Emojis da Ilha", "Island Emoji") { Remove-Item -Force (Join-Path $menuDir "$n.lnk") -ErrorAction SilentlyContinue }
    Remove-Item -Recurse -Force $root -ErrorAction SilentlyContinue
    Write-Host "Emojis da Ilha removido."
    exit 0
}

if (-not $From -and (Test-Path (Join-Path $PSScriptRoot "IlhaEmoji.exe"))) {
    # running from an unpacked release zip
    $From = $PSScriptRoot
}
if (-not $From) {
    $source = Split-Path -Parent $PSScriptRoot
    $From = Join-Path $source "app\target\release"
    if (-not (Test-Path (Join-Path $From "IlhaEmoji.exe"))) {
        & (Join-Path $PSScriptRoot "build.ps1") -NoZip
    }
}
$newExe = Join-Path $From "IlhaEmoji.exe"
if (-not (Test-Path $newExe)) { throw "IlhaEmoji.exe not found in $From" }
$version = (Get-Item $newExe).VersionInfo.ProductVersion
if (-not ($version -match '^\d+\.\d+\.\d+$')) { throw "could not read the version of IlhaEmoji.exe" }

Stop-App
New-Item -ItemType Directory -Force $root | Out-Null
Copy-Item $newExe $exe -Force
foreach ($f in "README.md", "LICENSE", "LICENSE-GRAPHICS.txt", "CHANGELOG.md") {
    $p = Join-Path $From $f
    if (-not (Test-Path $p)) { $p = Join-Path (Split-Path -Parent $PSScriptRoot) $f }
    if (Test-Path $p) { Copy-Item $p $root -Force }
}

$shell = New-Object -ComObject WScript.Shell
New-Item -ItemType Directory -Force $menuDir | Out-Null
foreach ($n in "Emojis da Ilha", "Island Emoji") { Remove-Item -Force (Join-Path $menuDir "$n.lnk") -ErrorAction SilentlyContinue }
$lnk = $shell.CreateShortcut($menu)
$lnk.TargetPath = $exe
$lnk.WorkingDirectory = $root
$lnk.IconLocation = "$exe,0"
$lnk.Description = if ($pt) { "Troca os emojis do Windows pelo Twemoji" } else { "Swaps the Windows emoji for Twemoji" }
$lnk.Save()

Write-Host "Instalado: $exe ($version)"
Write-Host "Atalho: $menu"
if (-not $NoStart) { Start-Process $exe }
