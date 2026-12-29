$ErrorActionPreference = 'Stop'
function Assert($expected, $actual) {
    if ($expected -ne $actual) { throw "expected $expected, got $actual" }
}
$next = "$PSScriptRoot\next_version.ps1"
Assert '0.1.0' (& $next -First '0.1.0')
Assert '0.1.10' (& $next -Last 'v0.1.9' -First '0.1.0')
Assert '0.2.0' (& $next -Last 'v0.1.9' -Labels 'release:minor', 'bug')
Assert '1.0.0' (& $next -Last 'v0.1.9' -Labels 'release:minor', 'release:major')
'next_version: ok'
