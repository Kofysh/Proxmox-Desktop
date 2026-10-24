param(
    [Parameter(Mandatory = $true)][string]$ExecutablePath,
    [string]$ScreenshotPath = "output/validation/login.png",
    [switch]$TestConsole
)
$ErrorActionPreference = 'Stop'
Add-Type -AssemblyName UIAutomationClient
Add-Type -AssemblyName UIAutomationTypes
$path = (Resolve-Path -LiteralPath $ExecutablePath).Path
foreach ($asset in @('index.html', 'client.js', 'src/main.js', 'COPYING', 'COPYING.LESSER')) {
    if (!(Test-Path -LiteralPath (Join-Path (Split-Path $path) "Assets/Spice/$asset"))) { throw "Published SPICE asset missing: $asset" }
}
if (!(Test-Path -LiteralPath (Join-Path (Split-Path $path) 'Microsoft.UI.Xaml.Controls.pri'))) {
    Write-Output '::error title=WinUI publication::Missing Microsoft.UI.Xaml.Controls.pri'
    throw 'Missing native control resources.'
}
if (!(Test-Path -LiteralPath (Join-Path (Split-Path $path) 'App.xbf'))) {
    Write-Output '::error title=WinUI publication::Missing compiled application resources: App.xbf'
    throw 'Missing compiled application resources: App.xbf'
}
foreach ($view in @('LoginWindow', 'MainWindow', 'ConsoleView')) {
    $viewPath = Join-Path (Split-Path $path) "Views/$view.xbf"
    if (!(Test-Path -LiteralPath $viewPath)) {
        Write-Output "::error title=WinUI publication::Missing compiled view: Views/$view.xbf"
        throw "Missing compiled native resource: Views/$view.xbf"
    }
}
$startupLog = Join-Path ([IO.Path]::GetTempPath()) ("proxmox-startup-" + [Guid]::NewGuid().ToString('N') + '.log')
$env:PROXMOX_STARTUP_LOG = $startupLog
$app = Start-Process -FilePath $path -WorkingDirectory (Split-Path $path) -PassThru
try {
    $deadline = [DateTime]::UtcNow.AddSeconds(45)
    do {
        Start-Sleep -Milliseconds 500
        $app.Refresh()
        if ($app.HasExited) { throw "Application exited during startup with code $($app.ExitCode)." }
    } while ($app.MainWindowHandle -eq 0 -and [DateTime]::UtcNow -lt $deadline)
    if ($app.MainWindowHandle -eq 0) { throw 'Native WinUI window did not appear.' }
    $window = [System.Windows.Automation.AutomationElement]::FromHandle($app.MainWindowHandle)
    function Find-Control([string]$id) {
        $condition = New-Object System.Windows.Automation.PropertyCondition([System.Windows.Automation.AutomationElement]::AutomationIdProperty, $id)
        $control = $window.FindFirst([System.Windows.Automation.TreeScope]::Descendants, $condition)
        if ($null -eq $control) { throw "Native login control '$id' was not found." }
        return $control
    }
    # Wait for the native XAML tree to finish loading.
    $connect = $null
    do {
        try { $connect = Find-Control 'Connect' } catch { Start-Sleep -Milliseconds 250 }
    } while ($null -eq $connect -and [DateTime]::UtcNow -lt $deadline)
    if ($null -eq $connect) { throw 'The Connect button was not exposed by UI Automation.' }
    foreach ($id in @('ServerAddress', 'ServerPort', 'AuthMode', 'RealmPicker', 'Password', 'LoadRealms')) {
        $null = Find-Control $id
    }
    $bounds = $window.Current.BoundingRectangle
    $button = $connect.Current.BoundingRectangle
    if ($connect.Current.IsOffscreen -or $button.Width -lt 100 -or $button.Height -lt 20 -or
        $button.Top -lt $bounds.Top -or $button.Bottom -gt $bounds.Bottom -or $button.Right -gt $bounds.Right) {
        throw 'Connect button is clipped or outside the native window.'
    }
    $mode = Find-Control 'AuthMode'
    $toggle = $mode.GetCurrentPattern([System.Windows.Automation.TogglePattern]::Pattern)
    $toggle.Toggle()
    Start-Sleep -Milliseconds 300
    foreach ($id in @('TokenId', 'TokenSecret')) {
        $field = Find-Control $id
        if ($field.Current.IsOffscreen) { throw "Token control '$id' is not visible after switching mode." }
    }
    $toggle.Toggle()
    Start-Sleep -Milliseconds 300
    # Optional screenshot for human visual review; it is not a visual assertion.
    try {
        Add-Type -AssemblyName System.Drawing
        $screenPath = [IO.Path]::GetFullPath($ScreenshotPath)
        $null = New-Item -ItemType Directory -Force -Path (Split-Path $screenPath)
        $bitmap = New-Object System.Drawing.Bitmap([int]$bounds.Width, [int]$bounds.Height)
        $graphics = [System.Drawing.Graphics]::FromImage($bitmap)
        try {
            $graphics.CopyFromScreen([int]$bounds.Left, [int]$bounds.Top, 0, 0, $bitmap.Size)
            $bitmap.Save($screenPath, [System.Drawing.Imaging.ImageFormat]::Png)
        } finally { $graphics.Dispose(); $bitmap.Dispose() }
    } catch { Write-Warning "Screenshot capture unavailable: $($_.Exception.Message)" }
    Write-Host 'Native WinUI startup, login controls, button bounds and token mode passed.'
    if ($TestConsole) {
        & "$PSScriptRoot/Smoke-Console.ps1" -App $app -LoginWindow $window
    }
} catch {
    $failureMessage = $_.Exception.Message + "`n" + $_.ScriptStackTrace
    if (Test-Path -LiteralPath $startupLog) { $failureMessage += "`n" + (Get-Content -LiteralPath $startupLog -Raw) }
    $diagnostic = $failureMessage.Replace('%', '%25').Replace("`r", '%0D').Replace("`n", '%0A')
    Write-Output "::error title=Native WinUI smoke test::$diagnostic"
    throw
} finally {
    Remove-Item Env:PROXMOX_STARTUP_LOG -ErrorAction SilentlyContinue
    if (!$app.HasExited) {
        $null = $app.CloseMainWindow()
        if (!$app.WaitForExit(5000)) { Stop-Process -Id $app.Id -Force }
    }
}
