param(
    [Parameter(Mandatory = $true, Position = 0)]
    [string]$ProjectDir,

    [Parameter(Mandatory = $false)]
    [string]$AgentDir = ""
)

$ErrorActionPreference = "Stop"

if (-not (Test-Path -Path $ProjectDir -PathType Container)) {
    Write-Error "Project directory does not exist: $ProjectDir"
    exit 1
}

$ScriptDir = Split-Path -Parent $MyInvocation.MyCommand.Path
$RootDir = (Resolve-Path (Join-Path $ScriptDir "..")).Path
$ResolvedProject = (Resolve-Path $ProjectDir).Path

if ([string]::IsNullOrWhiteSpace($AgentDir)) {
    if (Test-Path -Path (Join-Path $ResolvedProject ".agents") -PathType Container) {
        $AgentDir = ".agents"
    } elseif (Test-Path -Path (Join-Path $ResolvedProject ".agent") -PathType Container) {
        $AgentDir = ".agent"
    } else {
        $AgentDir = ".agents"
    }
}

if (-not (Get-Command cargo -ErrorAction SilentlyContinue)) {
    Write-Error "cargo not found in PATH (install Rust toolchain from https://rustup.rs)"
    exit 1
}

$Arch = $env:PROCESSOR_ARCHITECTURE
Write-Host "Building gdcontext for windows-$Arch..."
& cargo build --release --offline --manifest-path (Join-Path $RootDir "Cargo.toml")
if ($LASTEXITCODE -ne 0) {
    exit $LASTEXITCODE
}

$DestDir = Join-Path (Join-Path (Join-Path $ResolvedProject $AgentDir) "skills") "gdcontext"
if (Test-Path -Path $DestDir) {
    Remove-Item -Path $DestDir -Recurse -Force
}
New-Item -ItemType Directory -Path (Join-Path $DestDir "scripts") -Force | Out-Null
New-Item -ItemType Directory -Path (Join-Path $DestDir "references") -Force | Out-Null

Copy-Item -Path (Join-Path $RootDir "skill\SKILL.md") -Destination (Join-Path $DestDir "SKILL.md")
Copy-Item -Path (Join-Path $RootDir "skill\references\cli-reference.md") -Destination (Join-Path $DestDir "references\cli-reference.md")
Copy-Item -Path (Join-Path $RootDir "target\release\gdcontext.exe") -Destination (Join-Path $DestDir "scripts\gdcontext.exe")

$Version = & (Join-Path $DestDir "scripts\gdcontext.exe") --version
Write-Host "Installed $Version (windows-$Arch) -> $DestDir"
