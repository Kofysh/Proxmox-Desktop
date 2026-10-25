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
                $button = Find-In $candidate "Machine-$vmid"
                if ($null -ne $button) { $main = $candidate; break }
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
        $embedded = Find-In $main 'EmbeddedConsole'
        if ($null -eq $embedded) { throw 'Console is not hosted in the main machine detail view.' }
        if ($embedded.Current.Name -ne 'Console') { throw 'The console exposes an implementation label.' }
        # Save the published console appearance for review alongside the login capture.
        try {
            Add-Type -AssemblyName System.Drawing
            $bounds = $main.Current.BoundingRectangle
            $capturePath = [IO.Path]::GetFullPath("output/validation/console-$vmid.png")
            $null = New-Item -ItemType Directory -Force -Path (Split-Path $capturePath)
            $bitmap = New-Object System.Drawing.Bitmap([int]$bounds.Width, [int]$bounds.Height)
            $graphics = [System.Drawing.Graphics]::FromImage($bitmap)
            try {
                $graphics.CopyFromScreen([int]$bounds.Left, [int]$bounds.Top, 0, 0, $bitmap.Size)
                $bitmap.Save($capturePath, [System.Drawing.Imaging.ImageFormat]::Png)
            } finally { $graphics.Dispose(); $bitmap.Dispose() }
        } catch { Write-Warning "Console screenshot unavailable: $($_.Exception.Message)" }
        $summary = Find-In $main 'MachineSummaryTab'
        $summary.GetCurrentPattern([System.Windows.Automation.SelectionItemPattern]::Pattern).Select()
        $deadline = [DateTime]::UtcNow.AddSeconds(20)
        do {
            Start-Sleep -Milliseconds 200
            $state = Get-Content $statePath -Raw | ConvertFrom-Json
        } while ($state.history -notcontains $vmid -and [DateTime]::UtcNow -lt $deadline)
        if ($state.history -notcontains $vmid) { throw "The details view did not request recorded history for $vmid." }
        if ($null -eq (Find-In $main 'ResourceHistoryChart')) { throw 'Resource history chart was not mounted in the details view.' }
        $visible = @($windows | Where-Object { $_.Current.ControlType -eq [System.Windows.Automation.ControlType]::Window -and !$_.Current.IsOffscreen })
        if ($visible.Count -ne 1) { throw 'Opening a machine created a separate console window.' }

        $back = Find-In $main 'BackToMachines'
        $back.GetCurrentPattern([System.Windows.Automation.InvokePattern]::Pattern).Invoke()
        Start-Sleep -Milliseconds 300
        if ($null -ne (Find-In $main 'EmbeddedConsole')) { throw 'Returning to the list did not close the console control.' }
    }
    function Select-Page([string]$id, [string]$expectedPath) {
        $nav = Find-In $main $id
        if (!$nav -or !$nav.Current.IsEnabled) { throw "Administration navigation $id is unavailable." }
        $nav.GetCurrentPattern([System.Windows.Automation.SelectionItemPattern]::Pattern).Select()
        $deadline = [DateTime]::UtcNow.AddSeconds(25)
        do {
            Start-Sleep -Milliseconds 200
            $state = Get-Content $statePath -Raw | ConvertFrom-Json
            $count = Find-In $main 'AdminCount'
        } while ((!$count -or $count.Current.Name -notmatch '^\d+ resource' -or $state.resources -notcontains $expectedPath) -and [DateTime]::UtcNow -lt $deadline)
        if (!$count -or $count.Current.Name -notmatch '^\d+ resource') { throw "Administration page $id did not display its resources." }
        if ($state.resources -notcontains $expectedPath) { throw "Administration page $id did not request the expected Proxmox endpoint." }
    }
    Select-Page 'NavigateNodes' 'nodes'
    Select-Page 'NavigateCluster' '/api2/json/cluster/status'
    Select-Page 'NavigatePools' '/api2/json/pools'
    Select-Page 'NavigateHighAvailability' '/api2/json/cluster/ha/resources'
    Select-Page 'NavigateReplication' '/api2/json/cluster/replication'
    Select-Page 'NavigateBackupJobs' '/api2/json/cluster/backup'
    Select-Page 'NavigateFirewall' '/api2/json/cluster/firewall/rules'
    Select-Page 'NavigateNetwork' '/api2/json/nodes/pve/network'
    Select-Page 'NavigateBackups' '/api2/json/nodes/pve/storage/local/content'
    Select-Page 'NavigateUsers' '/api2/json/access/users'
    Select-Page 'NavigateTasks' '/api2/json/nodes/pve/tasks'
    Select-Page 'NavigateStorage' '/api2/json/storage'
    $create = Find-In $main 'AdminCreate'
    $create.GetCurrentPattern([System.Windows.Automation.InvokePattern]::Pattern).Invoke()
    $deadline = [DateTime]::UtcNow.AddSeconds(10)
    do { Start-Sleep -Milliseconds 200; $storageId = Find-In $main 'AdminField-storage' } while (!$storageId -and [DateTime]::UtcNow -lt $deadline)
    if (!$storageId) { throw 'The native storage creation dialog did not open.' }
    $storageId.GetCurrentPattern([System.Windows.Automation.ValuePattern]::Pattern).SetValue('smoke-storage')
    $directory = Find-In $main 'AdminField-path'
    $directory.GetCurrentPattern([System.Windows.Automation.ValuePattern]::Pattern).SetValue('/test-only')
    $save = Find-In $main 'PrimaryButton'
    if (!$save) { throw 'The native storage dialog Save button was not found.' }
    $save.GetCurrentPattern([System.Windows.Automation.InvokePattern]::Pattern).Invoke()
    $deadline = [DateTime]::UtcNow.AddSeconds(20)
    do { Start-Sleep -Milliseconds 200; $state = Get-Content $statePath -Raw | ConvertFrom-Json } while ($state.changes -notcontains 'create-storage' -and [DateTime]::UtcNow -lt $deadline)
    if ($state.changes -notcontains 'create-storage') { throw 'The native storage form did not submit the authenticated change.' }
    $nav = Find-In $main 'NavigateFullAdministration'
    $nav.GetCurrentPattern([System.Windows.Automation.SelectionItemPattern]::Pattern).Select()
    $deadline = [DateTime]::UtcNow.AddSeconds(25)
    do { Start-Sleep -Milliseconds 200; $state = Get-Content $statePath -Raw | ConvertFrom-Json } while ($state.pages -notcontains 'administration' -and [DateTime]::UtcNow -lt $deadline)
    if ($state.pages -notcontains 'administration') { throw 'The full administration view did not authenticate its first browser request.' }
    if ($state.failures.Count -gt 0) { throw ($state.failures -join '; ') }
    $destination = Join-Path (Get-Location) 'output/validation/console-transport.json'
    $null = New-Item -ItemType Directory -Force -Path (Split-Path $destination)
    Copy-Item -LiteralPath $statePath -Destination $destination
    Write-Host 'Published WinUI app: embedded VM/LXC consoles, resource history, administration pages and native storage creation passed against the loopback fixture.'
} finally {
    if (!$fixture.HasExited) { Stop-Process -Id $fixture.Id -Force }
    Remove-Item -LiteralPath $fixtureDirectory -Recurse -Force
}
