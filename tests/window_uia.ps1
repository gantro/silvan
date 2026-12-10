# Run after building the editor_preview example with accessibility enabled.
param([string]$Executable = "$PSScriptRoot/../target/debug/examples/editor_preview.exe")
$ErrorActionPreference = 'Stop'
Add-Type -AssemblyName UIAutomationClient
Add-Type -AssemblyName UIAutomationTypes

function Wait-For([scriptblock]$Check, [string]$Description) {
    $deadline = [DateTime]::UtcNow.AddSeconds(12)
    do {
        if ($demo.HasExited) { throw "Editor and preview exited with code $($demo.ExitCode)" }
        $result = & $Check
        if ($result) { return $result }
        Start-Sleep -Milliseconds 100
    } while ([DateTime]::UtcNow -lt $deadline)
    throw "Timed out waiting for $Description"
}
function Find-Control($Window, [string]$Name, $Type = $null) {
    $condition = [System.Windows.Automation.PropertyCondition]::new(
        [System.Windows.Automation.AutomationElement]::NameProperty, $Name)
    if ($Type) {
        $role = [System.Windows.Automation.PropertyCondition]::new(
            [System.Windows.Automation.AutomationElement]::ControlTypeProperty, $Type)
        $condition = [System.Windows.Automation.AndCondition]::new($condition, $role)
    }
    $Window.FindFirst([System.Windows.Automation.TreeScope]::Descendants, $condition)
}
function Invoke-Control($Window, [string]$Name) {
    $control = Wait-For { Find-Control $Window $Name } $Name
    $control.GetCurrentPattern([System.Windows.Automation.InvokePattern]::Pattern).Invoke()
}
$demo = Start-Process -FilePath (Resolve-Path -LiteralPath $Executable) -PassThru -WindowStyle Hidden
try {
    $application = [System.Windows.Automation.PropertyCondition]::new(
        [System.Windows.Automation.AutomationElement]::ProcessIdProperty, $demo.Id)
    $desktop = [System.Windows.Automation.AutomationElement]::RootElement
    function Find-Window([string]$Title) {
        $desktop.FindAll([System.Windows.Automation.TreeScope]::Children, $application) |
            Where-Object { $_.Current.Name.EndsWith($Title) } | Select-Object -First 1
    }
    $editor = Wait-For { Find-Window 'Field notes' } 'editor window'
    $preview = Wait-For { Find-Window 'Reading copy' } 'preview window'
    $field = Wait-For { Find-Control $editor 'Draft' ([System.Windows.Automation.ControlType]::Edit) } 'editable draft'
    $field.GetCurrentPattern([System.Windows.Automation.ValuePattern]::Pattern).SetValue('Field test revision')
    Invoke-Control $editor 'Send to preview'
    Wait-For { Find-Control $preview 'Field test revision' } 'worker result in preview' | Out-Null
    Invoke-Control $editor 'About'
    Wait-For { Find-Control $editor 'Back to draft' } 'editor dialog' | Out-Null
    if (Find-Control $editor 'Send to preview') { throw 'Editor exposed controls outside its modal' }
    $before = (Find-Control $preview 'Field test revision').Current.BoundingRectangle.Height
    Invoke-Control $preview 'Change type size'
    Wait-For {
        $copy = Find-Control $preview 'Field test revision'
        $copy -and $copy.Current.BoundingRectangle.Height -gt $before
    } 'preview type size change while editor is modal' | Out-Null
    Invoke-Control $editor 'Back to draft'
    Wait-For { Find-Control $editor 'Send to preview' } 'restored editor tree' | Out-Null
    Write-Output 'Windows UI Automation verified independent editor and preview trees, a worker revision, and preview input while the editor was modal.'
} finally {
    for ($i = 0; $i -lt 2 -and !$demo.HasExited; $i++) {
        $demo.Refresh()
        $null = $demo.CloseMainWindow()
        $null = $demo.WaitForExit(1500)
    }
    if (!$demo.HasExited) { $demo.Kill() }
    $demo.Dispose()
}
