param([string]$OutputDirectory="dist")
$ErrorActionPreference='Stop'
$priorTarget=$env:CARGO_TARGET_DIR
$priorFlags=$env:RUSTFLAGS
$priorEncoded=$env:CARGO_ENCODED_RUSTFLAGS
Push-Location (Join-Path $PSScriptRoot '..')
try {
    # Keep both Rust and native dependency paths free of the Windows profile name.
    if (!$priorTarget) { $env:CARGO_TARGET_DIR=Join-Path (Get-Location).Drive.Root "FramebirdBuild" }
    if (!$priorFlags) {
        $env:CARGO_ENCODED_RUSTFLAGS="--remap-path-prefix=$HOME=build" + [char]31 + "--remap-path-prefix=$PWD=project"
    }
    cargo fmt --check
    if ($LASTEXITCODE) {throw "Formatting failed"}
    cargo clippy --locked --all-targets --release -- -D warnings
    if ($LASTEXITCODE) {throw "Clippy failed"}
    cargo test --locked --release
    if ($LASTEXITCODE) {throw "Tests failed"}
    cargo build --locked --release
    if ($LASTEXITCODE) {throw "Build failed"}
    $version=(cargo metadata --no-deps --format-version 1 --locked | ConvertFrom-Json).packages[0].version
    $releaseName="Framebird-$version-Windows-x64"
    $package=New-Item -ItemType Directory -Path (Join-Path $OutputDirectory $releaseName) -Force
    $files=@('assets/framebird.ico', (Join-Path $env:CARGO_TARGET_DIR "release/framebird-cli.exe"),'LICENSE','NOTICE','README.txt')
    Copy-Item -LiteralPath $files -Destination $package.FullName -Force
    $app=Join-Path $package.FullName 'Framebird.exe'
    Copy-Item -LiteralPath (Join-Path $env:CARGO_TARGET_DIR "release/framebird.exe") -Destination $app -Force
    $metadata=cargo metadata --format-version 1 --locked --filter-platform x86_64-pc-windows-msvc | ConvertFrom-Json
    if($LASTEXITCODE){throw "Could not enumerate dependencies"}
    $notices=foreach($dep in $metadata.packages | Sort-Object name,version){
        if(!$dep.source){continue}
        "$($dep.name) $($dep.version)  $($dep.license)  $($dep.repository)"
        $dir=Split-Path $dep.manifest_path
        Get-ChildItem -LiteralPath $dir -File | Where-Object {$_.Name -match '^(LICENSE|COPYING|NOTICE|COPYRIGHT)([-.].*)?$'} | ForEach-Object {Get-Content $_.FullName -Raw -Encoding UTF8}
    }
    $notices | Set-Content -LiteralPath (Join-Path $package.FullName "THIRD-PARTY.txt") -Encoding UTF8
    $output=@($app) + @($files | ForEach-Object {Join-Path $package.FullName (Split-Path $_ -Leaf)}) + (Join-Path $package.FullName 'THIRD-PARTY.txt')
    foreach ($item in $output) {
        $raw=[Text.Encoding]::ASCII.GetString([IO.File]::ReadAllBytes($item)).Replace("`0","")
        if ($raw -match '(?i)[a-z]:[\\/]Users[\\/]|github_pat_|gh[pousr]_[a-z0-9]{30,}|-----BEGIN [A-Z ]*PRIVATE KEY-----') {
            throw "Release privacy check failed for $(Split-Path $item -Leaf)"
        }
    }
    $zip=Join-Path $OutputDirectory "$releaseName.zip"
    Compress-Archive -LiteralPath $output -DestinationPath $zip -Force
    $hash=(Get-FileHash $zip).Hash.ToLowerInvariant()
    "$hash  $releaseName.zip" | Set-Content -LiteralPath "$zip.sha256" -Encoding ascii
    Write-Output "$releaseName.zip  $hash"
} finally {
    $env:CARGO_TARGET_DIR=$priorTarget
    $env:CARGO_ENCODED_RUSTFLAGS=$priorEncoded
    Pop-Location
}

