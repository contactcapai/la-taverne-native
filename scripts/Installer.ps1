# Run through Installer-La-Taverne.cmd after extracting the complete test package.
param([string]$PackageRoot=$PSScriptRoot,[string]$PreviewPath)
Set-StrictMode -Version Latest
$ErrorActionPreference = 'Stop'
try {
    Add-Type -AssemblyName System.Windows.Forms
    Add-Type -AssemblyName System.Drawing
    Import-Module (Join-Path $PSScriptRoot 'Installer.Core.psm1') -Force
    # Integrity is checked after the button click, with a visible progress message.
    [Windows.Forms.Application]::EnableVisualStyles()
    $form = New-Object Windows.Forms.Form
    $form.Text = 'Installer La Taverne — Aventures (test)'
    $form.ClientSize = New-Object Drawing.Size(620, 405)
    $form.StartPosition = 'CenterScreen'
    $form.FormBorderStyle = 'FixedDialog'
    $form.MaximizeBox = $false
    $form.Font = New-Object Drawing.Font('Segoe UI', 10)
    $form.BackColor = [Drawing.Color]::FromArgb(16, 32, 35)
    $form.ForeColor = [Drawing.Color]::FromArgb(240, 235, 216)
    function Label([string]$Text, [int]$Y, [int]$Height=28) {
        $label = New-Object Windows.Forms.Label
        $label.Text=$Text; $label.Location=New-Object Drawing.Point(24,$Y); $label.Size=New-Object Drawing.Size(570,$Height)
        $form.Controls.Add($label); return $label
    }
    $title = Label 'Votre Taverne, prête à jouer' 20 34
    $title.Font = New-Object Drawing.Font('Segoe UI', 18, [Drawing.FontStyle]::Bold)
    $title.ForeColor = [Drawing.Color]::FromArgb(218,178,101)
    $null=Label 'Application + raccourci + addon WoW, sans compte administrateur.' 65
    $null=Label 'Version de test : votre installation habituelle reste séparée.' 95
    $check = New-Object Windows.Forms.CheckBox
    $check.Text='Installer aussi lʼaddon La Taverne dans WoW Forever'; $check.Checked=$true
    $check.Location=New-Object Drawing.Point(24,140);$check.Size=New-Object Drawing.Size(565,28);$form.Controls.Add($check)
    $folder = New-Object Windows.Forms.TextBox
    $folder.Location=New-Object Drawing.Point(24,177);$folder.Size=New-Object Drawing.Size(440,27);$form.Controls.Add($folder)
    $choose = New-Object Windows.Forms.Button
    $choose.Text='Choisir…';$choose.Location=New-Object Drawing.Point(477,175);$choose.Size=New-Object Drawing.Size(116,30);$form.Controls.Add($choose)
    $choose.Add_Click({
        $dialog=New-Object Windows.Forms.FolderBrowserDialog
        $dialog.Description='Choisissez World of Warcraft ou son sous-dossier _forever_.'
        $dialog.ShowNewFolderButton=$false
        if ($folder.Text -and (Test-Path -LiteralPath $folder.Text)) {$dialog.SelectedPath=$folder.Text}
        if ($dialog.ShowDialog($form) -eq [Windows.Forms.DialogResult]::OK) {$folder.Text=$dialog.SelectedPath}
        $dialog.Dispose()
    })
    $check.Add_CheckedChanged({$folder.Enabled=$check.Checked;$choose.Enabled=$check.Checked})
    $candidates=@('D:\World of Warcraft','C:\World of Warcraft',(Join-Path ${env:ProgramFiles(x86)} 'World of Warcraft'))
    foreach ($candidate in $candidates) {try {$null=Resolve-WowClient $candidate;$folder.Text=$candidate;break}catch{}}
    $hint=Label 'Fermez WoW et La Taverne avant lʼinstallation. Les sauvegardes WTF restent intactes.' 221 46
    $status=Label '' 278 44
    $status.ForeColor=[Drawing.Color]::FromArgb(218,178,101)
    $install=New-Object Windows.Forms.Button
    $install.Text='Installer / mettre à jour';$install.Location=New-Object Drawing.Point(24,342);$install.Size=New-Object Drawing.Size(250,38)
    $install.BackColor=[Drawing.Color]::FromArgb(218,178,101);$install.ForeColor=[Drawing.Color]::FromArgb(16,32,35);$form.Controls.Add($install)
    $close=New-Object Windows.Forms.Button
    $close.Text='Fermer';$close.Location=New-Object Drawing.Point(477,342);$close.Size=New-Object Drawing.Size(116,38);$form.Controls.Add($close)
    $close.Add_Click({$form.Close()})
    $install.Add_Click({
        $install.Enabled=$false;$choose.Enabled=$false;$check.Enabled=$false;$close.Enabled=$false
        try {
            if ($check.Checked -and [string]::IsNullOrWhiteSpace($folder.Text)) {throw 'Choisissez le dossier WoW ou décochez lʼinstallation de lʼaddon.'}
            $status.Text='Vérification et installation…';$form.Refresh()
            $wow = if ($check.Checked) {$folder.Text} else {''}
            $result=Install-TavernePackage -PackageRoot $PackageRoot -InstallRoot (Join-Path $env:LOCALAPPDATA 'Programs\LaTaverneAventures') -WowFolder $wow -ShortcutFolder ([Environment]::GetFolderPath('Desktop'))
            $status.Text='Installation terminée. Raccourci : La Taverne - Aventures (test).'
            $install.Text='Installation terminée'
            $detail="Lʼapplication est prête dans :`r`n$($result.InstallPath)`r`n`r`nRaccourci : $($result.Shortcut)"
            if ($result.AddonPath) {$detail += "`r`n`r`nAddon installé. Relancez WoW puis cliquez sur la chope de mini-carte pour actualiser."}
            $null=[Windows.Forms.MessageBox]::Show($form,$detail,'La Taverne est prête',[Windows.Forms.MessageBoxButtons]::OK,[Windows.Forms.MessageBoxIcon]::Information)
        } catch {
            $status.Text='Installation non terminée. Votre version précédente a été conservée ou restaurée.'
            $null=[Windows.Forms.MessageBox]::Show($form,$_.Exception.Message,'Installation à reprendre',[Windows.Forms.MessageBoxButtons]::OK,[Windows.Forms.MessageBoxIcon]::Warning)
            $install.Enabled=$true;$choose.Enabled=$check.Checked;$check.Enabled=$true
        } finally {$close.Enabled=$true}
    })
    if ($PreviewPath) {
        $install.Enabled=$false
        $status.Text='Aperçu de lʼassistant — aucune installation effectuée.'
        $form.Opacity=0
        $form.ShowInTaskbar=$false
        $form.Show()
        [Windows.Forms.Application]::DoEvents()
        $form.CreateControl()
        foreach($control in $form.Controls){$control.CreateControl()}
        $form.PerformLayout()
        $bitmap=New-Object Drawing.Bitmap($form.Width,$form.Height)
        try {
            $form.DrawToBitmap($bitmap,(New-Object Drawing.Rectangle(0,0,$form.Width,$form.Height)))
            $bitmap.Save([IO.Path]::GetFullPath($PreviewPath),[Drawing.Imaging.ImageFormat]::Png)
        } finally {$bitmap.Dispose()}
    } else { $null=$form.ShowDialog() }
    $form.Dispose()
} catch {
    Write-Error $_
    exit 1
}
