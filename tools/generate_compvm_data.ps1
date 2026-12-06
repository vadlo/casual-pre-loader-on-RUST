# Regenerates src/core/compvm_data.rs from the CompVMInstaller v1.4.1 sources.
#
# Usage (from the repository root):
#   powershell -NoProfile -ExecutionPolicy Bypass -File tools\generate_compvm_data.ps1 `
#       -SourceDir 'C:\path\to\CompVMInstaller\Project\CompVMInstaller'
param(
    [string]$SourceDir,
    [string]$OutFile = ''
)

if (-not $SourceDir) {
    Write-Error 'Pass -SourceDir pointing at the CompVMInstaller `Project\CompVMInstaller` folder.'
    exit 1
}
if (-not $OutFile) { $OutFile = Join-Path $PSScriptRoot '..\src\core\compvm_data.rs' }
$designer = Join-Path $SourceDir 'Form2.Designer.vb'
$form = Join-Path $SourceDir 'Form2.vb'
$dl = Get-Content $designer
$fl = Get-Content $form

# ---- parse checkboxes from designer (multiple passes; designer assigns before declarations) ----
$cb = [ordered]@{}
foreach ($l in $dl) {
    if ($l -match 'Friend WithEvents (\w+) As CheckBox') {
        $cb[$Matches[1]] = [ordered]@{
            Name = $Matches[1]; Text = ''; Visible = $true; Enabled = $true; Checked = $false
            Group = ''; X = 0; Y = 0; Index = $cb.Count
        }
    }
}
foreach ($l in $dl) {
    if ($l -match 'Me\.(\w+)\.Text = "(.*)"') { $n=$Matches[1]; if ($cb.Contains($n)) { $cb[$n].Text = $Matches[2] } }
    if ($l -match 'Me\.(\w+)\.Visible = (True|False)') { $n=$Matches[1]; if ($cb.Contains($n)) { $cb[$n].Visible = ($Matches[2] -eq 'True') } }
    if ($l -match 'Me\.(\w+)\.Enabled = (True|False)') { $n=$Matches[1]; if ($cb.Contains($n)) { $cb[$n].Enabled = ($Matches[2] -eq 'True') } }
    if ($l -match 'Me\.(\w+)\.Checked = (True|False)') { $n=$Matches[1]; if ($cb.Contains($n)) { $cb[$n].Checked = ($Matches[2] -eq 'True') } }
    if ($l -match 'Me\.(\w+)\.Location = New System\.Drawing\.Point\((\d+), (\d+)\)') {
        $n=$Matches[1]
        if ($cb.Contains($n)) { $cb[$n].X = [int]$Matches[2]; $cb[$n].Y = [int]$Matches[3] }
    }
    if ($l -match 'Me\.(GroupBox\d+)\.Controls\.Add\(Me\.(\w+)\)') {
        $g=$Matches[1]; $n=$Matches[2]
        if ($cb.Contains($n)) { $cb[$n].Group = $g }
    }
}

# ---- group -> table, table -> parent table/tab, group text ----
$groupTable = @{}
$tableParent = @{}
$groupText = @{}
foreach ($l in $dl) {
    if ($l -match 'Me\.(TableLayoutPanel\d+)\.Controls\.Add\(Me\.(GroupBox\d+),') { $groupTable[$Matches[2]] = $Matches[1] }
    if ($l -match 'Me\.(TableLayoutPanel\d+)\.Controls\.Add\(Me\.(TableLayoutPanel\d+),') { $tableParent[$Matches[2]] = $Matches[1] }
    if ($l -match 'Me\.(\w+)\.Controls\.Add\(Me\.(TableLayoutPanel\d+)\)') { $tableParent[$Matches[2]] = $Matches[1] }
    if ($l -match 'Me\.(GroupBox\d+)\.Text = "(.*)"') { $groupText[$Matches[1]] = $Matches[2] }
}
function Get-TabForGroup([string]$g) {
    $t = $groupTable[$g]
    while ($t -and $tableParent.ContainsKey($t) -and $tableParent[$t] -match '^TableLayoutPanel') { $t = $tableParent[$t] }
    if ($t -and $tableParent.ContainsKey($t)) { return $tableParent[$t] }
    return ''
}

# ---- parse RenderFiles option -> smd list ----
$renderMap = @{}
$inRender = $false
$curClass = $null; $curOpt = $null
foreach ($l in $fl) {
    if ($l -match 'Private Sub RenderFiles') { $inRender = $true; continue }
    if ($inRender -and $l -match 'Private Sub RenderModels') { break }
    if (-not $inRender) { continue }
    if ($l -match '^\s*If (\w+)Changed Then\s*$') {
        $curClass = $Matches[1]
        if (-not $renderMap.ContainsKey($curClass)) { $renderMap[$curClass] = @{} }
        $curOpt = $null; continue
    }
    if ($l -match '^\s{12}If (\w+)\.Checked Then\s*$') {
        $curOpt = $Matches[1]
        if (-not $renderMap[$curClass].ContainsKey($curOpt)) { $renderMap[$curClass][$curOpt] = New-Object System.Collections.ArrayList }
        continue
    }
    if ($l -match '^\s*EditFile\("([^"]+)", "([^"]+)"\)') {
        if ($curOpt -and $curClass) { [void]$renderMap[$curClass][$curOpt].Add($Matches[1]) }
        continue
    }
    if ($l -match '^\s{12}End If\s*$') { $curOpt = $null; continue }
    if ($l -match '^\s{8}End If\s*$') { $curClass = $null; $curOpt = $null; continue }
}

# ---- parse guide handlers ----
$guides = @{}
$i = 0
while ($i -lt $fl.Count) {
    if ($fl[$i] -match 'Private Sub (\w+)_CheckedChanged') {
        $name = $Matches[1]
        $resources = New-Object System.Collections.ArrayList
        $j = $i + 1
        while ($j -lt $fl.Count -and $fl[$j] -notmatch '^\s*End Sub') {
            if ($fl[$j] -match 'My\.Resources\.(\w+)') { [void]$resources.Add($Matches[1]) }
            $j++
        }
        if ($resources.Count -ge 2) { $guides[$name] = $resources[1] }
        $i = $j
    }
    $i++
}

# ---- emit ----
$classOrder = @('Scout','Sniper','Soldier','Demoman','Medic','Heavy','Pyro','Spy','Engineer')
$folderMap = @{ Scout='scout'; Sniper='sniper'; Soldier='soldier'; Demoman='demo'; Medic='medic'; Heavy='heavy'; Pyro='pyro'; Spy='spy'; Engineer='engineer' }
$sb = New-Object System.Text.StringBuilder
function Add-Line([string]$s) { [void]$sb.AppendLine($s) }
function Quote([string]$s) { '"' + ($s -replace '\\','\\' -replace '"','\"') + '"' }

Add-Line '//! Data tables derived from CompVMInstaller v1.4.1.'
Add-Line '//!'
Add-Line '//! Source: `Yttrium-tYcLief/CompVMInstaller` tag `v1.4.1`, files `Form2.vb` and'
Add-Line '//! `Form2.Designer.vb` (GPL-3.0). Regenerate with `tools/generate_compvm_data.ps1`.'
Add-Line ''
Add-Line '#[derive(Debug, Clone, Copy)]'
Add-Line 'pub struct OptionDef {'
Add-Line '    /// Stable identifier used for persistence.'
Add-Line '    pub key: &''static str,'
Add-Line '    pub label: &''static str,'
Add-Line '    /// Hidden options still apply when restored from saved settings.'
Add-Line '    pub visible: bool,'
Add-Line '    pub enabled: bool,'
Add-Line '    pub default_checked: bool,'
Add-Line '    /// `studiomdl` SMD base names rewritten when this option is selected.'
Add-Line '    pub files: &''static [&''static str],'
Add-Line '    /// Guide image stem under `assets/compvm/guides/<stem>.jpg`.'
Add-Line '    pub guide: &''static str,'
Add-Line '}'
Add-Line ''
Add-Line '#[derive(Debug, Clone, Copy)]'
Add-Line 'pub struct GroupDef {'
Add-Line '    pub title: &''static str,'
Add-Line '    pub options: &''static [OptionDef],'
Add-Line '}'
Add-Line ''
Add-Line '#[derive(Debug, Clone, Copy)]'
Add-Line 'pub struct ClassDef {'
Add-Line '    pub id: &''static str,'
Add-Line '    pub name: &''static str,'
Add-Line '    /// Lower-case folder/file fragment (`c_<folder>_animations`).'
Add-Line '    pub folder: &''static str,'
Add-Line '    /// Additional SMDs rewritten whenever the class has any change.'
Add-Line '    pub always_files: &''static [&''static str],'
Add-Line '    pub groups: &''static [GroupDef],'
Add-Line '}'
Add-Line ''
Add-Line 'pub const CLASSES: &[ClassDef] = &['

foreach ($cls in $classOrder) {
    $groups = @{}
    foreach ($entry in $cb.Values) {
        if (-not $entry.Group) { continue }
        if ((Get-TabForGroup $entry.Group) -ne $cls) { continue }
        if (-not $groups.ContainsKey($entry.Group)) { $groups[$entry.Group] = New-Object System.Collections.ArrayList }
        [void]$groups[$entry.Group].Add($entry)
    }
    $folder = $folderMap[$cls]
    Add-Line ('    ClassDef {')
    Add-Line ('        id: ' + (Quote $folder) + ',')
    Add-Line ('        name: ' + (Quote $cls) + ',')
    Add-Line ('        folder: ' + (Quote $folder) + ',')
    if ($cls -eq 'Soldier') {
        Add-Line '        always_files: &["bet_idle", "bet_fire", "bet_draw", "bet_reload_start", "bet_reload_loop", "bet_reload_finish"],'
    } else {
        Add-Line '        always_files: &[],'
    }
    Add-Line '        groups: &['
    $rank = @{ 'Primary' = 0; 'Secondary' = 1; 'Melee' = 2; 'PDA' = 3 }
    $groupNums = $groups.Keys | Sort-Object @{Expression={ if ($rank.ContainsKey($groupText[$_])) { $rank[$groupText[$_]] } else { 9 } }}, @{Expression={ [int]($_ -replace '\D','') }}
    foreach ($g in $groupNums) {
        $opts = $groups[$g] | Sort-Object @{Expression={[int]$_.Y}}, @{Expression={[int]$_.X}}, @{Expression={[int]$_.Index}}
        Add-Line '            GroupDef {'
        Add-Line ('                title: ' + (Quote $groupText[$g]) + ',')
        Add-Line '                options: &['
        foreach ($o in $opts) {
            $files = @()
            if ($renderMap.ContainsKey($cls) -and $renderMap[$cls].ContainsKey($o.Name)) { $files = $renderMap[$cls][$o.Name] }
            $files = $files | Select-Object -Unique
            $fileStr = ($files | ForEach-Object { Quote $_ }) -join ', '
            $guide = $guides[$o.Name]; if (-not $guide) { $guide = ($folder + '_blank') }
            Add-Line ('                    OptionDef { key: ' + (Quote $o.Name.ToLowerInvariant()) + ', label: ' + (Quote $o.Text) + ', visible: ' + $o.Visible.ToString().ToLowerInvariant() + ', enabled: ' + $o.Enabled.ToString().ToLowerInvariant() + ', default_checked: ' + $o.Checked.ToString().ToLowerInvariant() + ', guide: ' + (Quote $guide) + ', files: &[' + $fileStr + '] },')
        }
        Add-Line '                ],'
        Add-Line '            },'
    }
    Add-Line '        ],'
    Add-Line '    },'
}
Add-Line '];'
Add-Line ''
Add-Line '/// Look up a class by its stable id.'
Add-Line 'pub fn class_by_id(id: &str) -> Option<&''static ClassDef> {'
Add-Line '    CLASSES.iter().find(|c| c.id == id)'
Add-Line '}'
Add-Line ''
Add-Line '/// All selectable options, flattened.'
Add-Line 'pub fn all_options() -> impl Iterator<Item = &''static OptionDef> {'
Add-Line '    CLASSES.iter().flat_map(|c| c.groups.iter().flat_map(|g| g.options.iter()))'
Add-Line '}'
Add-Line ''
Add-Line '/// Initial selection map matching the defaults in the original installer.'
Add-Line 'pub fn default_selections() -> std::collections::BTreeMap<String, bool> {'
Add-Line '    all_options()'
Add-Line '        .map(|option| (option.key.to_string(), option.default_checked))'
Add-Line '        .collect()'
Add-Line '}'

$text = $sb.ToString()
[System.IO.File]::WriteAllText($OutFile, $text, (New-Object System.Text.UTF8Encoding($false)))
Write-Host "wrote $OutFile ($($text.Length) chars)"
