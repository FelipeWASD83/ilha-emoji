# Publishes the current version as a GitHub release (the in-app "Check for updates" reads it).
# Publishing is the owner's decision: run it by hand when you want the release out.
#   powershell -ExecutionPolicy Bypass -File ferramentas\publicar-versao.ps1
# Needs: gh logged in to the account that owns the repository, the version commit already pushed.
#
# -SoGerar <folder>: does not talk to GitHub. Builds IlhaEmoji-<version>-win-x64.zip (and its .sha256) into that
# folder from the last commit (work not committed yet stays out), the same package a release carries. The Desktop
# Glow setup uses it. The cargo target folder stays in <folder>\target, so the next run only rebuilds what changed.
param([string]$SoGerar = '')
$ErrorActionPreference = "Stop"
$root = Split-Path -Parent $PSScriptRoot
Set-Location $root
$repo = "FelipeWASD83/ilha-emoji"

$version = (Select-String -Path "app\Cargo.toml" -Pattern '^version\s*=\s*"([^"]+)"').Matches[0].Groups[1].Value
$log = Get-Content -Raw -Encoding UTF8 "CHANGELOG.md"
$top = [regex]::Match($log, '(?m)^## ([0-9]+\.[0-9]+\.[0-9]+)')
if (-not $top.Success -or $top.Groups[1].Value -ne $version) { throw "app\Cargo.toml says $version but the top of CHANGELOG.md does not." }

if ($SoGerar) {
    $out = [IO.Path]::GetFullPath($SoGerar)
    New-Item -ItemType Directory -Force $out | Out-Null
    $source = Join-Path $out 'source'
    if (Test-Path $source) { Remove-Item $source -Recurse -Force }
    New-Item -ItemType Directory -Force $source | Out-Null
    # the last commit, nothing that only exists in the folder (the Windows tar: Git Bash's would come first in its PATH)
    $tar = Join-Path $out 'source.tar'
    & git archive --format=tar -o $tar HEAD
    if ($LASTEXITCODE -ne 0) { throw "git archive failed" }
    & "$env:SystemRoot\System32\tar.exe" -xf $tar -C $source
    if ($LASTEXITCODE -ne 0) { throw "could not unpack the exported commit" }
    Remove-Item $tar -Force
    $committed = (Select-String -Path (Join-Path $source "app\Cargo.toml") -Pattern '^version\s*=\s*"([^"]+)"').Matches[0].Groups[1].Value
    if ($committed -ne $version) { throw "app\Cargo.toml says $version but the last commit says $committed. Commit the version first." }
    $env:CARGO_TARGET_DIR = Join-Path $out 'target'
    & powershell -NoProfile -ExecutionPolicy Bypass -File (Join-Path $source "ferramentas\build.ps1") | Out-Host
    if ($LASTEXITCODE -ne 0) { throw "the build failed (see above)" }
    $zipName = "IlhaEmoji-$version-win-x64.zip"
    foreach ($f in $zipName, "$zipName.sha256") { Move-Item -Force (Join-Path $source "dist\$f") (Join-Path $out $f) }
    Remove-Item $source -Recurse -Force
    Write-Host "package: $(Join-Path $out $zipName)"
    exit 0
}

if ((git status --porcelain)) { throw "There are uncommitted changes. Commit before publishing." }
& (Join-Path $PSScriptRoot "build.ps1")
$zip = "dist\IlhaEmoji-$version-win-x64.zip"
$m = [regex]::Match($log, "(?ms)^## $([regex]::Escape($version)) .*?(?=^## |\z)")
$notes = if ($m.Success) { $m.Value.Trim() } else { "Island Emoji $version" }
$notesFile = Join-Path $env:TEMP "ilha-emoji-notes-$version.md"
[IO.File]::WriteAllText($notesFile, $notes)
gh release create "v$version" $zip "$zip.sha256" --repo $repo --title "Island Emoji $version" --notes-file $notesFile
Remove-Item $notesFile
