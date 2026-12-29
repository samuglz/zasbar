# Genera las listas de src/features/emoji/ a partir de los archivos de Unicode.
# Para añadir un idioma: descargar sus dos XML de CLDR y ponerlo en $Languages.
#   $Source debe tener emoji-test.txt, gemoji.json, <idioma>.xml y <idioma>-derived.xml
param([Parameter(Mandatory)][string]$Source, [string[]]$Languages = @('en', 'es'))
$ErrorActionPreference = 'Stop'
$out = Join-Path $PSScriptRoot '..\src\features\emoji'
New-Item -ItemType Directory -Force $out | Out-Null

# Segoe UI Emoji no tiene los posteriores ni las banderas de países.
$MaxVersion = [version]'15.1'
function Key($s) { $s.Replace([string][char]0xFE0F, '') }

$names = @{}
foreach ($l in $Languages) {
    $names[$l] = [Collections.Generic.Dictionary[string, hashtable]]::new([StringComparer]::Ordinal)
    foreach ($file in "$l.xml", "$l-derived.xml") {
        [xml]$xml = Get-Content (Join-Path $Source $file) -Raw -Encoding utf8
        foreach ($a in $xml.ldml.annotations.annotation) {
            $key = Key $a.cp
            if (-not $names[$l].ContainsKey($key)) { $names[$l][$key] = @{ name = ''; words = '' } }
            if ($a.type -eq 'tts') { $names[$l][$key].name = $a.'#text' }
            else { $names[$l][$key].words = ($a.'#text' -split '\s*\|\s*') -join '|' }
        }
    }
}

$list = [Collections.Generic.List[string]]::new()
$tones = [Collections.Generic.Dictionary[string, Collections.Generic.List[string]]]::new([StringComparer]::Ordinal)
$seen = [Collections.Generic.HashSet[string]]::new([StringComparer]::Ordinal)
$group = ''; $sub = ''
# Categorías del panel, en el orden de features/emoji/mod.rs.
$categories = @{ 'Smileys & Emotion' = 0; 'People & Body' = 0; 'Animals & Nature' = 1; 'Food & Drink' = 2; 'Travel & Places' = 3; 'Activities' = 4; 'Objects' = 5; 'Symbols' = 6; 'Flags' = 7 }
$category = [Collections.Generic.Dictionary[string, int]]::new([StringComparer]::Ordinal)
foreach ($line in Get-Content (Join-Path $Source 'emoji-test.txt') -Encoding utf8) {
    if ($line -match '^# group: (.*)') { $group = $Matches[1]; continue }
    if ($line -match '^# subgroup: (.*)') { $sub = $Matches[1]; continue }
    if ($line -notmatch '^([0-9A-F ]+?)\s*; fully-qualified\s*# \S+ E(\d+\.\d+)') { continue }
    $hex, $version = $Matches[1], [version]$Matches[2]
    $points = $hex -split ' ' | ForEach-Object { [Convert]::ToInt32($_, 16) }
    $glyph = -join ($points | ForEach-Object { [char]::ConvertFromUtf32($_) })
    [void]$seen.Add((Key $glyph))
    if ($version -gt $MaxVersion -or $group -eq 'Component' -or $sub -in 'country-flag', 'subdivision-flag') { continue }
    $skin = @($points | Where-Object { $_ -ge 0x1F3FB -and $_ -le 0x1F3FF })
    if ($skin.Count -eq 0) { $list.Add($glyph); $category[$glyph] = $categories[$group]; continue }
    # Solo variantes de un único tono; las de dos personas con tonos distintos se omiten.
    if (@($skin | Select-Object -Unique).Count -ne 1) { continue }
    $base = Key (-join ($points | Where-Object { $_ -lt 0x1F3FB -or $_ -gt 0x1F3FF } | ForEach-Object { [char]::ConvertFromUtf32($_) }))
    if (-not $tones.ContainsKey($base)) { $tones[$base] = [Collections.Generic.List[string]]::new() }
    $tones[$base].Add($glyph)
}

# Símbolos (flechas, moneda, matemáticas…): lo que CLDR nombra y no es un emoji.
[xml]$xml = Get-Content (Join-Path $Source "$($Languages[0]).xml") -Raw -Encoding utf8
foreach ($a in $xml.ldml.annotations.annotation | Where-Object type -eq 'tts') {
    $key = Key $a.cp
    $code = [char]::ConvertToUtf32($a.cp, 0)
    if (-not $seen.Contains($key) -and $code -gt 0x20 -and $code -lt 0x1F000 -and -not ($code -ge 0xFE00 -and $code -le 0xFE0F) -and $a.cp.Length -le 2) {
        $list.Add($a.cp)
        $category[$a.cp] = 6
    }
}

$list = @($list | Where-Object { $k = Key $_; @($Languages | Where-Object { -not $names[$_].ContainsKey($k) -or -not $names[$_][$k].name }).Count -eq 0 })
$utf8 = [Text.UTF8Encoding]::new($false)
$rows = foreach ($glyph in $list) {
    $k = Key $glyph
    $variants = if ($tones.ContainsKey($k) -and $tones[$k].Count -eq 5) { $tones[$k] -join ' ' } else { '' }
    "$glyph`t$variants`t$($category[$glyph])"
}
[IO.File]::WriteAllText("$out\emojis.tsv", ($rows -join "`n") + "`n", $utf8)
foreach ($l in $Languages) {
    $rows = foreach ($glyph in $list) { $n = $names[$l][(Key $glyph)]; "$($n.name)`t$($n.words)" }
    [IO.File]::WriteAllText("$out\names_$l.tsv", ($rows -join "`n") + "`n", $utf8)
}
"$($list.Count) emojis y símbolos, $(@($tones.Keys).Count) con tonos"

# Códigos :así: (los de GitHub), en el orden de emojis.tsv; vacío si no tiene.
$codes = [Collections.Generic.Dictionary[string, string]]::new([StringComparer]::Ordinal)
foreach ($e in Get-Content (Join-Path $Source 'gemoji.json') -Raw -Encoding utf8 | ConvertFrom-Json) {
    $codes[(Key $e.emoji)] = $e.aliases -join ' '
}
$rows = foreach ($glyph in $list) { "$($codes[(Key $glyph)])" }
[IO.File]::WriteAllText("$out\codes.tsv", ($rows -join "`n") + "`n", $utf8)
"$(@($rows | Where-Object { $_ }).Count) con código :así:"
