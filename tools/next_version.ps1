# Next release number: the last published one plus one. With no release yet, the Cargo.toml one.
param([string]$Last, [string]$First, [string[]]$Labels = @())

if (-not $Last) { return $First }
$v = [version]$Last.TrimStart('v')
if ($Labels -contains 'release:major') { "$($v.Major + 1).0.0" }
elseif ($Labels -contains 'release:minor') { "$($v.Major).$($v.Minor + 1).0" }
else { "$($v.Major).$($v.Minor).$($v.Build + 1)" }
