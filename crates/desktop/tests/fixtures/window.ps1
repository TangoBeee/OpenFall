param([string]$StateFile, [string]$Title)
$ErrorActionPreference = "Stop"
Add-Type -AssemblyName System.Windows.Forms
$form = New-Object System.Windows.Forms.Form
$form.Text = $Title
$field = New-Object System.Windows.Forms.TextBox
$field.Width = 220
$button = New-Object System.Windows.Forms.Button
$button.Top = 40
$button.Text = "Count"
$script:clicks = 0
function Write-FixtureState {
    [IO.File]::WriteAllText($StateFile, "$script:clicks" + ":" + $field.Text)
}
$field.add_TextChanged({ Write-FixtureState })
$button.add_Click({
    $script:clicks++
    $button.Text = "Count $script:clicks"
    Write-FixtureState
})
$form.Controls.Add($field)
$form.Controls.Add($button)
$form.add_Shown({
    $form.Activate()
    [void]$field.Focus()
    Write-FixtureState
})
[Windows.Forms.Application]::Run($form)
