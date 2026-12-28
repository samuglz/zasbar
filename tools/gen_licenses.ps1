# Reúne en THIRD-PARTY-LICENSES.txt los avisos de todo lo que va dentro de zasbar.exe.
#   pwsh tools/gen_licenses.ps1
$ErrorActionPreference = 'Stop'
$root = Split-Path $PSScriptRoot
Set-Location $root
$env:PATH += ";$env:USERPROFILE\.cargo\bin"

# Solo lo que acaba en el ejecutable: sin lo que se usa para compilar o probar.
$used = @{}
cargo tree --edges normal --target x86_64-pc-windows-msvc --prefix none --format '{p}' |
    ForEach-Object { $name, $version = $_ -split ' '; $used["$name $($version.TrimStart('v'))"] = $true }
$packages = (cargo metadata --format-version 1 | ConvertFrom-Json).packages |
    Where-Object { $_.name -ne 'zasbar' -and $used["$($_.name) $($_.version)"] } | Sort-Object name, version

$out = [Text.StringBuilder]::new()
function Add($text) { [void]$out.AppendLine($text) }
function Section($title) { Add ''; Add ('=' * 78); Add $title; Add ('=' * 78); Add '' }

Add 'Avisos de terceros incluidos en Zasbar.'
Section 'Tipografía Inter'
Add (Get-Content ui\fonts\LICENSE.txt -Raw -Encoding utf8)
Section 'Datos de emojis (Unicode CLDR y gemoji)'
Add (Get-Content src\features\emoji\LICENSE.txt -Raw -Encoding utf8)

Section 'Librerías de Rust'
Add 'Slint se usa con la licencia LicenseRef-Slint-Royalty-free-2.0: https://slint.dev'
Add 'Donde una librería ofrece varias licencias, se puede usar cualquiera de ellas.'
Add ''
$texts = [ordered]@{}
foreach ($p in $packages) {
    Add ("- {0} {1}: {2}  {3}" -f $p.name, $p.version, $p.license, $p.repository)
    if ($p.license -match 'Slint') { continue }
    $files = Get-ChildItem (Split-Path $p.manifest_path) -File |
        Where-Object Name -match '^(LICEN[CS]E|COPYING|NOTICE|UNLICENSE|COPYRIGHT)'
    if (-not $files) {
        # Sin archivo propio: constan sus autores y el texto va con el de las demás.
        Add ("    (sin archivo de licencia; autores: {0})" -f ($p.authors -join ', '))
        continue
    }
    foreach ($f in $files) {
        $text = (Get-Content $f.FullName -Raw -Encoding utf8).Replace("`r`n", "`n").Trim()
        if (-not $texts.Contains($text)) { $texts[$text] = [Collections.Generic.List[string]]::new() }
        $texts[$text].Add("$($p.name) $($p.version) ($($f.Name))")
    }
}
foreach ($text in $texts.Keys) {
    Section ($texts[$text] -join "`n")
    Add $text
}
# Las que solo admiten MIT y no traen su texto: va el estándar, con sus autores.
$mit = (Get-Content LICENSE -Raw -Encoding utf8) -replace '(?s)^.*?(?=Permission is hereby)', ''
foreach ($p in $packages) {
    if ($p.license -ne 'MIT') { continue }
    if (Get-ChildItem (Split-Path $p.manifest_path) -File | Where-Object Name -match '^(LICEN[CS]E|COPYING)') { continue }
    Section "$($p.name) $($p.version)"
    Add ("Copyright (c) {0}`n`n{1}" -f ($p.authors -join ', '), $mit)
}
[IO.File]::WriteAllText("$root\THIRD-PARTY-LICENSES.txt", $out.ToString())
"$($packages.Count) librerías, $($texts.Count) textos distintos"
