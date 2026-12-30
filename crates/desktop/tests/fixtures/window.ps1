param([string]$StateFile, [string]$Title)
$ErrorActionPreference = "Stop"
Add-Type -AssemblyName System.Windows.Forms
$form = New-Object System.Windows.Forms.Form
$form.Text = $Title
$form.Width = 420
$form.Height = 320
$field = New-Object System.Windows.Forms.TextBox
$field.Width = 220
$button = New-Object System.Windows.Forms.Button
$button.Top = 32
$button.Text = "Count"
$list = New-Object System.Windows.Forms.ListBox
$list.Top = 64
$list.Width = 360
$list.Height = 180
0..99 | ForEach-Object { [void]$list.Items.Add("Row $_") }
$script:clicks = 0
$button.add_Click({
    $script:clicks++
    $button.Text = "Count $script:clicks"
})
$form.Controls.AddRange(@($field, $button, $list))
$form.add_Shown({
    $form.Activate()
    [void]$field.Focus()
})
$command = "$StateFile.cmd"
$script:last = ""
$timer = New-Object System.Windows.Forms.Timer
$timer.Interval = 40
$timer.add_Tick({
    if ([IO.File]::Exists($command)) {
        $script:last = [IO.File]::ReadAllText($command)
        [IO.File]::Delete($command)
        switch ($script:last.Split(' ')[0]) {
            restore { $form.WindowState = 'Normal'; $form.Activate() }
            list { [void]$list.Focus(); $list.SelectedIndex = 0 }
            field { [void]$field.Focus(); $field.Select($field.TextLength, 0); [Windows.Forms.Clipboard]::SetText("blank") }
            "end" { $field.Select($field.TextLength, 0) }
        }
    }
    $r = $form.Bounds
    $w = [Windows.Forms.Screen]::FromControl($form).WorkingArea
    $copied = $false
    if ($script:last.StartsWith("read ") -and [Windows.Forms.Clipboard]::ContainsText()) {
        $copied = [Windows.Forms.Clipboard]::GetText() -ceq $field.Text
    }
    $data = @{
        ack=$script:last; count=$script:clicks; text=$field.Text
        selected=@($field.SelectionStart, ($field.SelectionStart + $field.SelectionLength))
        copied=$copied; top=$list.TopIndex; frame=@($r.X,$r.Y,$r.Width,$r.Height)
        work=@($w.X,$w.Y,$w.Width,$w.Height); active=$form.ContainsFocus
        minimized=($form.WindowState -eq 'Minimized')
    }
    try { [IO.File]::WriteAllText($StateFile, ($data | ConvertTo-Json -Compress)) }
    catch [IO.IOException] { }
})
$timer.Start()
[Windows.Forms.Application]::Run($form)
