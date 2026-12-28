$ErrorActionPreference = 'Stop'
Push-Location "$PSScriptRoot/.."
$oldFlags = $env:CARGO_ENCODED_RUSTFLAGS
try {
    # Preserve the workspace's MinGW linker settings when overriding Rust flags.
    $env:CARGO_ENCODED_RUSTFLAGS = @(
        '-C', 'link-self-contained=yes',
        '-C', 'link-arg=-Wl,-u,nanosleep,--defsym,nanosleep64=nanosleep',
        "--remap-path-prefix=$PWD=Horizon",
        "--remap-path-prefix=$env:USERPROFILE=.build",
        '-C', 'strip=symbols'
    ) -join [char]31
    cargo build --locked --release --workspace --target-dir target/distribution
    if ($LASTEXITCODE) { throw 'Windows build failed' }
    $compiler = if (Test-Path 'target/inno/ISCC.exe') { 'target/inno/ISCC.exe' } else { 'ISCC.exe' }
    & $compiler /Q packaging/Horizon.iss
    if ($LASTEXITCODE) { throw 'Installer packaging failed' }
    Get-FileHash dist/Horizon-Setup-0.1.0-x64.exe
} finally {
    $env:CARGO_ENCODED_RUSTFLAGS = $oldFlags
    Pop-Location
}
