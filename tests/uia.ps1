# Run the native GUI with no extra console window and keep its diagnostics.
Add-Type -AssemblyName UIAutomationClient
Add-Type -AssemblyName UIAutomationTypes

function Invoke-UiaExample([string]$Executable, [scriptblock]$Test, [string]$Arguments = '') {
    $start = [Diagnostics.ProcessStartInfo]::new()
    $start.FileName = (Resolve-Path -LiteralPath $Executable).Path
    $start.Arguments = $Arguments
    $start.UseShellExecute = $false
    $start.CreateNoWindow = $true
    $start.RedirectStandardError = $true
    $app = [Diagnostics.Process]::Start($start)
    $stderr = $app.StandardError.ReadToEndAsync()
    try {
        & $Test $app
    } finally {
        # The editor and preview close independently.
        for ($i = 0; $i -lt 2 -and !$app.HasExited; $i++) {
            $app.Refresh()
            $null = $app.CloseMainWindow()
            $null = $app.WaitForExit(1500)
        }
        if (!$app.HasExited) { $app.Kill() }
        $app.WaitForExit()
        $diagnostics = $stderr.GetAwaiter().GetResult()
        if ($diagnostics) { [Console]::Error.WriteLine($diagnostics) }
        $app.Dispose()
    }
}

function Wait-For($App, [scriptblock]$Check, [string]$Description) {
    $deadline = [DateTime]::UtcNow.AddSeconds(30)
    do {
        if ($App.HasExited) { throw "Process $($App.Id) exited with code $($App.ExitCode) while waiting for $Description" }
        $result = & $Check
        if ($result) { return $result }
        Start-Sleep -Milliseconds 100
    } while ([DateTime]::UtcNow -lt $deadline)
    throw "Timed out waiting for $Description (process $($App.Id))"
}

function Find-Window($App, [string]$Title) {
    $processCondition = [System.Windows.Automation.PropertyCondition]::new(
        [System.Windows.Automation.AutomationElement]::ProcessIdProperty, $App.Id)
    $desktop = [System.Windows.Automation.AutomationElement]::RootElement
    $desktop.FindAll([System.Windows.Automation.TreeScope]::Children, $processCondition) |
        Where-Object { $_.Current.Name.EndsWith($Title) } | Select-Object -First 1
}

function Find-Control($Window, [string]$Name, $Type = $null) {
    if (!$Window) { return }
    $condition = [System.Windows.Automation.PropertyCondition]::new(
        [System.Windows.Automation.AutomationElement]::NameProperty, $Name)
    if ($Type) {
        $role = [System.Windows.Automation.PropertyCondition]::new(
            [System.Windows.Automation.AutomationElement]::ControlTypeProperty, $Type)
        $condition = [System.Windows.Automation.AndCondition]::new($condition, $role)
    }
    $Window.FindFirst([System.Windows.Automation.TreeScope]::Descendants, $condition)
}
