param(
    [Parameter(Mandatory = $true, Position = 0)]
    [string]$ProjectDir,

    [Parameter(Mandatory = $false)]
    [string]$AgentDir = ".agents",

    [Parameter(Mandatory = $false)]
    [string]$Version = "latest",

    [Parameter(Mandatory = $false)]
    [string]$Repo = "quijoo/godot-context",

    [Parameter(Mandatory = $false)]
    [switch]$FromSource
)

$ErrorActionPreference = "Stop"

if (-not (Test-Path -Path $ProjectDir -PathType Container)) {
    Write-Error "Project directory does not exist: $ProjectDir"
    exit 1
}

$ResolvedProject = (Resolve-Path $ProjectDir).Path
$DestDir = Join-Path (Join-Path (Join-Path $ResolvedProject $AgentDir) "skills") "gdcontext"

if ($FromSource) {
    $ScriptPath = $MyInvocation.MyCommand.Path
    if ([string]::IsNullOrWhiteSpace($ScriptPath) -or -not (Test-Path -Path $ScriptPath)) {
        Write-Error "-FromSource must be run from a local checkout of gdcontext"
        exit 1
    }
    $ScriptDir = Split-Path -Parent $ScriptPath
    $RootDir = (Resolve-Path (Join-Path $ScriptDir "..")).Path

    if (-not (Get-Command cargo -ErrorAction SilentlyContinue)) {
        Write-Error "cargo not found in PATH (install Rust toolchain from https://rustup.rs)"
        exit 1
    }

    $Arch = $env:PROCESSOR_ARCHITECTURE
    Write-Host "Building gdcontext from source (windows-$Arch)..."
    & cargo build --release --offline --manifest-path (Join-Path $RootDir "Cargo.toml")
    if ($LASTEXITCODE -ne 0) {
        exit $LASTEXITCODE
    }

    if (Test-Path -Path $DestDir) {
        Remove-Item -Path $DestDir -Recurse -Force
    }
    New-Item -ItemType Directory -Path (Join-Path $DestDir "scripts") -Force | Out-Null
    New-Item -ItemType Directory -Path (Join-Path $DestDir "references") -Force | Out-Null

    Copy-Item -Path (Join-Path $RootDir "skill\SKILL.md") -Destination (Join-Path $DestDir "SKILL.md")
    Copy-Item -Path (Join-Path $RootDir "skill\references\*") -Destination (Join-Path $DestDir "references") -Recurse
    Copy-Item -Path (Join-Path $RootDir "target\release\gdcontext.exe") -Destination (Join-Path $DestDir "scripts\gdcontext.exe")

    $InstalledVersion = & (Join-Path $DestDir "scripts\gdcontext.exe") --version
    Write-Host "Installed $InstalledVersion (source) -> $DestDir"
    exit 0
}

$Arch = $env:PROCESSOR_ARCHITECTURE
if ($Arch -ne "AMD64" -and $Arch -ne "x86_64") {
    Write-Error "Unsupported prebuilt architecture: windows-$Arch (supported: windows-x86_64). Clone the repository and pass -FromSource to build locally with cargo."
    exit 1
}

$Platform = "windows-x86_64"
$AssetName = "gdcontext-$Platform.zip"
$DownloadUrl = "https://github.com/$Repo/releases/download/$Version/$AssetName"

$TmpDir = Join-Path ([System.IO.Path]::GetTempPath()) ("gdcontext-install-" + [System.Guid]::NewGuid().ToString("N"))
New-Item -ItemType Directory -Path $TmpDir -Force | Out-Null

try {
    $ArchivePath = Join-Path $TmpDir $AssetName
    $ExtractDir = Join-Path $TmpDir "extract"

    Write-Host "Downloading $AssetName ($Version) from $Repo..."
    Invoke-WebRequest -Uri $DownloadUrl -OutFile $ArchivePath -UseBasicParsing

    Expand-Archive -Path $ArchivePath -DestinationPath $ExtractDir -Force

    $BundleDir = Join-Path $ExtractDir "gdcontext"
    $BinSource = Join-Path $BundleDir "scripts\gdcontext.exe"
    $SkillSource = Join-Path $BundleDir "SKILL.md"

    if (-not (Test-Path -Path $SkillSource) -or -not (Test-Path -Path $BinSource)) {
        Write-Error "Downloaded archive is missing expected skill files"
        exit 1
    }

    if (Test-Path -Path $DestDir) {
        Remove-Item -Path $DestDir -Recurse -Force
    }
    New-Item -ItemType Directory -Path (Join-Path $DestDir "scripts") -Force | Out-Null
    New-Item -ItemType Directory -Path (Join-Path $DestDir "references") -Force | Out-Null

    Copy-Item -Path $SkillSource -Destination (Join-Path $DestDir "SKILL.md")
    Copy-Item -Path (Join-Path $BundleDir "references\*") -Destination (Join-Path $DestDir "references") -Recurse
    Copy-Item -Path $BinSource -Destination (Join-Path $DestDir "scripts\gdcontext.exe")

    $InstalledVersion = & (Join-Path $DestDir "scripts\gdcontext.exe") --version
    Write-Host "Installed $InstalledVersion ($Platform) -> $DestDir"
} finally {
    if (Test-Path -Path $TmpDir) {
        Remove-Item -Path $TmpDir -Recurse -Force
    }
}
