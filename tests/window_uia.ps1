# Run after building the editor_preview example with accessibility enabled.
param([string]$Executable = "$PSScriptRoot/../target/debug/examples/editor_preview.exe")
$ErrorActionPreference = 'Stop'
. "$PSScriptRoot/uia.ps1"

function Invoke-Control($App, $Window, [string]$Name) {
    $control = Wait-For $App { Find-Control $Window $Name } $Name
    $control.GetCurrentPattern([System.Windows.Automation.InvokePattern]::Pattern).Invoke()
}

Invoke-UiaExample $Executable {
    param($demo)
    $editor = Wait-For $demo { Find-Window $demo 'Field notes' } 'editor window'
    $preview = Wait-For $demo { Find-Window $demo 'Reading copy' } 'preview window'
    $field = Wait-For $demo { Find-Control $editor 'Draft' ([System.Windows.Automation.ControlType]::Edit) } 'editable draft'
    $field.GetCurrentPattern([System.Windows.Automation.ValuePattern]::Pattern).SetValue('Field test revision')
    Invoke-Control $demo $editor 'Send to preview'
    Wait-For $demo { Find-Control $preview 'Field test revision' } 'worker result in preview' | Out-Null
    Invoke-Control $demo $editor 'About'
    Wait-For $demo { Find-Control $editor 'Back to draft' } 'editor dialog' | Out-Null
    if (Find-Control $editor 'Send to preview') { throw 'Editor exposed controls outside its modal' }
    $before = (Find-Control $preview 'Field test revision').Current.BoundingRectangle.Height
    Invoke-Control $demo $preview 'Change type size'
    Wait-For $demo {
        $copy = Find-Control $preview 'Field test revision'
        $copy -and $copy.Current.BoundingRectangle.Height -gt $before
    } 'preview type size change while editor is modal' | Out-Null
    Invoke-Control $demo $editor 'Back to draft'
    Wait-For $demo { Find-Control $editor 'Send to preview' } 'restored editor tree' | Out-Null
    Write-Output 'Windows UI Automation verified independent editor and preview trees, a worker revision, and preview input while the editor was modal.'
}
