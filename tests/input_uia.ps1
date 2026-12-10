# Run after cargo build --locked -p silvan --example input_gallery on Windows.
param([string]$Executable = "$PSScriptRoot/../target/debug/examples/input_gallery.exe")
$ErrorActionPreference = 'Stop'
Add-Type -AssemblyName UIAutomationClient
Add-Type -AssemblyName UIAutomationTypes

function Wait-For([scriptblock]$Check, [string]$Description) {
    $deadline = [DateTime]::UtcNow.AddSeconds(12)
    do {
        $result = & $Check
        if ($result) { return $result }
        Start-Sleep -Milliseconds 100
    } while ([DateTime]::UtcNow -lt $deadline)
    throw "Timed out waiting for $Description"
}
function Find-Control([string]$Name, $Type = $null) {
    $condition = [System.Windows.Automation.PropertyCondition]::new(
        [System.Windows.Automation.AutomationElement]::NameProperty, $Name)
    if ($Type) {
        $role = [System.Windows.Automation.PropertyCondition]::new(
            [System.Windows.Automation.AutomationElement]::ControlTypeProperty, $Type)
        $condition = [System.Windows.Automation.AndCondition]::new($condition, $role)
    }
    $window.FindFirst([System.Windows.Automation.TreeScope]::Descendants, $condition)
}
$gallery = Start-Process -FilePath (Resolve-Path -LiteralPath $Executable) -PassThru -WindowStyle Hidden
try {
    $handle = Wait-For {
        $gallery.Refresh()
        if ($gallery.HasExited) { throw "Gallery exited with code $($gallery.ExitCode)" }
        if ($gallery.MainWindowHandle -ne [IntPtr]::Zero) { $gallery.MainWindowHandle }
    } 'the gallery window'
    $window = [System.Windows.Automation.AutomationElement]::FromHandle($handle)
    $field = Wait-For { Find-Control 'Site name' ([System.Windows.Automation.ControlType]::Edit) } 'the accessible site name field'
    $value = $field.GetCurrentPattern([System.Windows.Automation.ValuePattern]::Pattern)
    $value.SetValue('Glacier station')
    Wait-For { $value.Current.Value -eq 'Glacier station' } 'the edited value' | Out-Null
    $flag = Find-Control 'Flag for follow-up' ([System.Windows.Automation.ControlType]::CheckBox)
    $toggle = $flag.GetCurrentPattern([System.Windows.Automation.TogglePattern]::Pattern)
    $toggle.Toggle()
    Wait-For { $toggle.Current.ToggleState -eq 'On' } 'the checked state' | Out-Null
    $open = Find-Control 'Preview observation'
    $open.GetCurrentPattern([System.Windows.Automation.InvokePattern]::Pattern).Invoke()
    $close = Wait-For { Find-Control 'Back to notebook' } 'the modal dialog'
    if (Find-Control 'Site name') { throw 'Background controls remained accessible while modal' }
    $close.GetCurrentPattern([System.Windows.Automation.InvokePattern]::Pattern).Invoke()
    Wait-For { Find-Control 'Site name' } 'return to the form' | Out-Null
    Write-Output 'Windows UI Automation verified text editing, toggle, modal scope and dismissal.'
} finally {
    if (!$gallery.HasExited) {
        $null = $gallery.CloseMainWindow()
        if (!$gallery.WaitForExit(4000)) { $gallery.Kill() }
    }
    $gallery.Dispose()
}
