param(
    [ValidateSet('Restore', 'Build', 'Publish')][string]$Mode = 'Build',
    [string]$OutputPath = 'output/ProxmoxDesktop'
)
$ErrorActionPreference = 'Stop'
$project = 'Proxmox Desktop/ProxmoxDesktop.csproj'
switch ($Mode) {
    'Restore' { $dotnetArgs = @('restore', $project, '-p:Platform=x64') }
    'Build' { $dotnetArgs = @('build', $project, '-c', 'Release', '--no-restore', '-p:Platform=x64') }
    'Publish' { $dotnetArgs = @('publish', $project, '-c', 'Release', '-r', 'win-x64', '--self-contained', 'true', '-p:Platform=x64', '-p:PublishReadyToRun=true', '-o', $OutputPath) }
}
# Capture build diagnostics in the public run summary, keeping the real exit status.
# No environment or authentication values are included.
$ErrorActionPreference = 'Continue'
& dotnet @dotnetArgs 2>&1 | Tee-Object -Variable commandOutput
$commandExit = $LASTEXITCODE
$ErrorActionPreference = 'Stop'
if ($env:GITHUB_STEP_SUMMARY) {
    $lines = @("## Native WinUI $Mode", "Exit code: $commandExit", '', '```text')
    $lines += @($commandOutput | ForEach-Object { $_.ToString() })
    $lines += '```'
    Add-Content -LiteralPath $env:GITHUB_STEP_SUMMARY -Value ($lines -join "`n") -Encoding utf8
}
exit $commandExit
