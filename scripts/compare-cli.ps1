# Offline CLI regression check. Both releases run with an isolated profile.
param(
    [Parameter(Mandatory)][string]$Baseline,
    [string]$Candidate = "$PSScriptRoot\..\target\release\framebird-cli.exe",
    [string]$Tool = "$HOME\.cargo\bin\rust-anything.exe"
)
$ErrorActionPreference = 'Stop'
$baselinePath = (Resolve-Path -LiteralPath $Baseline).Path
$candidatePath = (Resolve-Path -LiteralPath $Candidate).Path
$toolPath = (Resolve-Path -LiteralPath $Tool).Path
$work = New-Item -ItemType Directory -Path "$PSScriptRoot\..\target\rust-anything-$([guid]::NewGuid().ToString('N'))"
$previous = $env:FRAMEBIRD_HOME
Push-Location $work.FullName
try {
    $env:FRAMEBIRD_HOME = Join-Path $work.FullName 'baseline-profile'
    @(
        '{"name":"help","args":["--help"]}'
        '{"name":"short-help","args":["-h"]}'
        '{"name":"sources","args":["sources"]}'
        '{"name":"missing-tags-value","args":["search","--tags"]}'
        '{"name":"invalid-limit","args":["search","--limit","abc"]}'
        '{"name":"unknown-command","args":["invalid-command"]}'
        '{"name":"unknown-option","args":["search","--invalid","x"]}'
    ) | ForEach-Object {
        $case = $_ | ConvertFrom-Json
        $case | Add-Member -NotePropertyName env -NotePropertyValue @{ FRAMEBIRD_HOME = (Join-Path $work.FullName $case.name) }
        $case | ConvertTo-Json -Depth 4 -Compress
    } | Set-Content -Encoding utf8NoBOM inputs.jsonl
    & $toolPath app record . --no-traps --inputs inputs.jsonl --timeout 15 -- $baselinePath
    if ($LASTEXITCODE) {throw 'Could not record baseline'}
    foreach ($case in 'help','short-help','sources','missing-tags-value','invalid-limit','unknown-command','unknown-option') {
        $expected = if ($case -in 'help','short-help','sources') {0} else {1}
        if (!(Select-String -Quiet -Path "rust/app-cases/$case.toml" -Pattern "^status\.code = $expected$")) {
            throw "Invalid baseline exit code for $case"
        }
    }
    & $toolPath app replay .
    if ($LASTEXITCODE) {throw 'Unstable baseline'}
    # Each recorded case sets its own profile for both builds.
    & $toolPath app replay . --build ('"' + $candidatePath.Replace('\','/') + '"')
    if ($LASTEXITCODE) {throw 'CLI behavior differs. Review the replay report.'}
} finally {
    Pop-Location
    $env:FRAMEBIRD_HOME = $previous
}


