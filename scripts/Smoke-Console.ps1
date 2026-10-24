param(
    [Parameter(Mandatory = $true)]$App,
    [Parameter(Mandatory = $true)]$LoginWindow
)
$ErrorActionPreference = 'Stop'
$fixtureDirectory = Join-Path ([IO.Path]::GetTempPath()) ('proxmox-console-' + [Guid]::NewGuid().ToString('N'))
$null = New-Item -ItemType Directory -Path $fixtureDirectory
$fixtureScript = Join-Path $PSScriptRoot 'console_fixture.py'
$quotedScript = '"' + $fixtureScript + '"'
$quotedDirectory = '"' + $fixtureDirectory + '"'
$fixture = Start-Process python -ArgumentList @($quotedScript, '--directory', $quotedDirectory) -PassThru -WindowStyle Hidden
try {
    $ready = Join-Path $fixtureDirectory 'ready.json'
    $deadline = [DateTime]::UtcNow.AddSeconds(30)
    while (!(Test-Path $ready)) {
        if ($fixture.HasExited -or [DateTime]::UtcNow -gt $deadline) { throw 'Local HTTPS console fixture did not start.' }
        Start-Sleep -Milliseconds 250
    }
    $port = (Get-Content $ready -Raw | ConvertFrom-Json).port
    function Find-In($root, [string]$id) {
        $condition = New-Object System.Windows.Automation.PropertyCondition([System.Windows.Automation.AutomationElement]::AutomationIdProperty, $id)
        return $root.FindFirst([System.Windows.Automation.TreeScope]::Descendants, $condition)
    }
    function Set-Field([string]$id, [string]$value) {
        $control = Find-In $LoginWindow $id
        if ($null -eq $control) { throw "Login control '$id' was not found." }
        $control.GetCurrentPattern([System.Windows.Automation.ValuePattern]::Pattern).SetValue($value)
    }
    Set-Field 'ServerAddress' '127.0.0.1'
    Set-Field 'ServerPort' "$port"
    Set-Field 'Username' 'smoke'
    $ssl = Find-In $LoginWindow 'SkipSsl'
    $ssl.GetCurrentPattern([System.Windows.Automation.TogglePattern]::Pattern).Toggle()
    Set-Field 'Password' 'test-only'
    $loadRealms = Find-In $LoginWindow 'LoadRealms'
    $loadRealms.GetCurrentPattern([System.Windows.Automation.InvokePattern]::Pattern).Invoke()
    $connect = Find-In $LoginWindow 'Connect'
    $deadline = [DateTime]::UtcNow.AddSeconds(20)
    while (!$connect.Current.IsEnabled -and [DateTime]::UtcNow -lt $deadline) { Start-Sleep -Milliseconds 250 }
    if (!$connect.Current.IsEnabled) { throw 'Connect remained disabled after loading the local test realm.' }
    $connect.GetCurrentPattern([System.Windows.Automation.InvokePattern]::Pattern).Invoke()

    foreach ($vmid in @(101, 102)) {
        $deadline = [DateTime]::UtcNow.AddSeconds(60)
        $button = $null
        do {
            $condition = New-Object System.Windows.Automation.PropertyCondition([System.Windows.Automation.AutomationElement]::ProcessIdProperty, $App.Id)
            $windows = [System.Windows.Automation.AutomationElement]::RootElement.FindAll([System.Windows.Automation.TreeScope]::Children, $condition)
            foreach ($candidate in $windows) {
                $button = Find-In $candidate "Console-$vmid"
                if ($null -ne $button) { break }
            }
            if ($null -eq $button) { Start-Sleep -Milliseconds 250 }
        } while ($null -eq $button -and [DateTime]::UtcNow -lt $deadline)
        if ($null -eq $button) { throw "Console action for test machine $vmid was not found after login." }
        $button.GetCurrentPattern([System.Windows.Automation.InvokePattern]::Pattern).Invoke()
        $statePath = Join-Path $fixtureDirectory 'state.json'
        $deadline = [DateTime]::UtcNow.AddSeconds(60)
        do {
            Start-Sleep -Milliseconds 250
            $state = if (Test-Path $statePath) { Get-Content $statePath -Raw | ConvertFrom-Json } else { $null }
            if ($state -and $state.failures.Count -gt 0) { throw ($state.failures -join '; ') }
        } while ((!$state -or $state.confirmed -notcontains $vmid) -and [DateTime]::UtcNow -lt $deadline)
        if (!$state -or $state.confirmed -notcontains $vmid -or $state.websockets -notcontains $vmid) {
            throw "Authenticated WebView2 document/API/WebSocket flow did not complete for $vmid. State: $(if ($state) { $state | ConvertTo-Json -Compress })"
        }
    }
    $destination = Join-Path (Get-Location) 'output/validation/console-transport.json'
    $null = New-Item -ItemType Directory -Force -Path (Split-Path $destination)
    Copy-Item -LiteralPath $statePath -Destination $destination
    Write-Host 'Published WinUI app: VM and LXC HTTPS pages, JavaScript cookie access, CSRF API calls and authenticated WebSocket messages passed.'
} finally {
    if (!$fixture.HasExited) { Stop-Process -Id $fixture.Id -Force }
    Remove-Item -LiteralPath $fixtureDirectory -Recurse -Force
}
