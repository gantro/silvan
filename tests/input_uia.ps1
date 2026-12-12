# Run after cargo build --locked -p silvan --example input_gallery on Windows.
param([string]$Executable = "$PSScriptRoot/../target/debug/examples/input_gallery.exe")
$ErrorActionPreference = 'Stop'
. "$PSScriptRoot/uia.ps1"

Invoke-UiaExample $Executable {
    param($gallery)
    $field = Wait-For $gallery {
        Find-Control (Find-Window $gallery 'Input gallery') 'Site name' ([System.Windows.Automation.ControlType]::Edit)
    } 'the accessible site name field'
    $window = Find-Window $gallery 'Input gallery'
    $password = Find-Control $window 'Demo password' ([System.Windows.Automation.ControlType]::Edit)
    if (!$password.Current.IsPassword -or $field.Current.IsPassword) {
        throw 'Expected only the demo password to be protected'
    }
    $masked = $password.GetCurrentPattern([System.Windows.Automation.ValuePattern]::Pattern)
    if ($masked.Current.Value -ne ([string][char]0x2022 * 8)) {
        throw 'Unexpected password presentation'
    }
    $masked.SetValue('Demo123')
    Wait-For $gallery { $masked.Current.Value -eq ([string][char]0x2022 * 7) } 'the masked edit' | Out-Null
    $value = $field.GetCurrentPattern([System.Windows.Automation.ValuePattern]::Pattern)
    $value.SetValue('Glacier station')
    Wait-For $gallery { $value.Current.Value -eq 'Glacier station' } 'the edited value' | Out-Null
    $flag = Find-Control $window 'Flag for follow-up' ([System.Windows.Automation.ControlType]::CheckBox)
    $toggle = $flag.GetCurrentPattern([System.Windows.Automation.TogglePattern]::Pattern)
    $toggle.Toggle()
    Wait-For $gallery { $toggle.Current.ToggleState -eq 'On' } 'the checked state' | Out-Null
    $toggle.Toggle()
    Wait-For $gallery { $toggle.Current.ToggleState -eq 'Off' } 'the unchecked state' | Out-Null
    $selection = [System.Windows.Automation.SelectionItemPattern]::Pattern
    $radio = [System.Windows.Automation.ControlType]::RadioButton
    $first = (Find-Control $window 'First visit' $radio).GetCurrentPattern($selection)
    $repeat = (Find-Control $window 'Return visit' $radio).GetCurrentPattern($selection)
    if (!$first.Current.IsSelected -or $repeat.Current.IsSelected) { throw 'Unexpected initial visit type' }
    $repeat.Select()
    Wait-For $gallery { $repeat.Current.IsSelected -and !$first.Current.IsSelected } 'the new visit type' | Out-Null
    $combo = Find-Control $window 'Habitat' ([System.Windows.Automation.ControlType]::ComboBox)
    $popup = $combo.GetCurrentPattern([System.Windows.Automation.ExpandCollapsePattern]::Pattern)
    $popup.Expand()
    $wetland = Wait-For $gallery {
        Find-Control $window 'Wetland' ([System.Windows.Automation.ControlType]::ListItem)
    } 'the habitat options'
    $wetland.GetCurrentPattern($selection).Select()
    Wait-For $gallery { $popup.Current.ExpandCollapseState -eq 'Collapsed' } 'habitat selection' | Out-Null
    $popup.Expand()
    $chosen = Wait-For $gallery {
        Find-Control $window 'Wetland' ([System.Windows.Automation.ControlType]::ListItem)
    } 'the reopened habitat options'
    if (!$chosen.GetCurrentPattern($selection).Current.IsSelected) { throw 'Habitat selection was lost' }
    $popup.Collapse()
    $open = Find-Control $window 'Preview observation'
    $open.GetCurrentPattern([System.Windows.Automation.InvokePattern]::Pattern).Invoke()
    $close = Wait-For $gallery { Find-Control $window 'Back to notebook' } 'the modal dialog'
    if (Find-Control $window 'Site name') { throw 'Background controls remained accessible while modal' }
    $close.GetCurrentPattern([System.Windows.Automation.InvokePattern]::Pattern).Invoke()
    Wait-For $gallery { Find-Control $window 'Site name' } 'return to the form' | Out-Null
    Write-Output 'Windows UI Automation verified password masking, text editing, checkbox, radio and option selection, modal scope and dismissal.'
}
