# Builds IlhaEmoji.exe (release) and the package dist\IlhaEmoji-<version>-win-x64.zip with its .sha256.
#   powershell -ExecutionPolicy Bypass -File ferramentas\build.ps1 [-NoZip]
# Two build jobs at Idle priority: a long build on every core is avoided on this PC.
param([switch]$NoZip)
$ErrorActionPreference = "Stop"
$root = Split-Path -Parent $PSScriptRoot
Set-Location $root

$version = (Select-String -Path "app\Cargo.toml" -Pattern '^version\s*=\s*"([^"]+)"').Matches[0].Groups[1].Value
if (-not $env:CARGO_BUILD_JOBS) { $env:CARGO_BUILD_JOBS = "2" }
$p = Start-Process cargo -ArgumentList "build", "--release", "--manifest-path", "app\Cargo.toml" -NoNewWindow -PassThru
$null = $p.Handle  # Windows PowerShell 5.1 leaves ExitCode empty unless the handle was taken before the exit
try { $p.PriorityClass = "Idle" } catch {}
$p.WaitForExit()
if ($p.ExitCode -ne 0) { throw "cargo build failed" }
$targetDir = if ($env:CARGO_TARGET_DIR) { $env:CARGO_TARGET_DIR } else { "app\target" }
$exe = Join-Path $targetDir "release\IlhaEmoji.exe"
Write-Host "built: $exe ($version)"
if ($NoZip) { exit 0 }

$dist = Join-Path $root "dist"
$stage = Join-Path $dist "stage"
if (Test-Path $stage) { Remove-Item $stage -Recurse -Force }
New-Item -ItemType Directory -Force $stage | Out-Null
Copy-Item $exe, "ferramentas\install.ps1", "README.md", "LICENSE", "LICENSE-GRAPHICS.txt", "CHANGELOG.md" $stage

$zip = Join-Path $dist "IlhaEmoji-$version-win-x64.zip"
if (Test-Path $zip) { Remove-Item $zip -Force }
Add-Type -AssemblyName System.IO.Compression.FileSystem
# entry by entry: ZipFile.CreateFromDirectory in Windows PowerShell 5.1 writes the names with backslashes
$archive = [IO.Compression.ZipFile]::Open($zip, "Create")
try {
    foreach ($file in Get-ChildItem $stage -File) {
        [IO.Compression.ZipFileExtensions]::CreateEntryFromFile($archive, $file.FullName, $file.Name, [IO.Compression.CompressionLevel]::Optimal) | Out-Null
    }
} finally { $archive.Dispose() }
Remove-Item $stage -Recurse -Force
$hash = (Get-FileHash -Algorithm SHA256 $zip).Hash.ToLower()
[IO.File]::WriteAllText("$zip.sha256", "$hash  $(Split-Path -Leaf $zip)`n")
Write-Host ("package: {0} ({1:N1} MB)" -f $zip, ((Get-Item $zip).Length / 1MB))
