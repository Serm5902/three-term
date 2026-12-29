# Downloads Windows Terminal's ConPTY into vendor/conpty. Run it once per clone, then build:
# crates/threeterm-engine/build.rs copies the files next to the binary. See docs/conpty.md.
#
# To update it, change the version and the hash, and repeat the tests in docs/conpty.md.

$ErrorActionPreference = 'Stop'

$version = '1.25.261218001'
$sha256 = '86e2d70f26646b6d717471d31d3c66651de9c2d96fd3e893a798e1682c9054ed'
$url = "https://www.nuget.org/api/v2/package/Microsoft.Windows.Console.ConPTY/$version"
# shortcut: x64 only, add the arm64 files when ThreeTerm is built for it.
$files = 'runtimes/win-x64/native/conpty.dll', 'build/native/runtimes/x64/OpenConsole.exe'

$destination = Join-Path $PSScriptRoot '../vendor/conpty'
$temp = Join-Path ([IO.Path]::GetTempPath()) "threeterm-conpty-$([guid]::NewGuid())"
New-Item -ItemType Directory $temp | Out-Null

try {
    # A NuGet package is a zip file.
    $package = Join-Path $temp 'conpty.zip'
    Invoke-WebRequest $url -OutFile $package -UseBasicParsing

    $actual = (Get-FileHash $package -Algorithm SHA256).Hash
    if ($actual -ne $sha256) {
        throw "The package does not have the expected SHA-256: $actual"
    }

    Expand-Archive $package (Join-Path $temp 'package')
    New-Item -ItemType Directory -Force $destination | Out-Null
    foreach ($file in $files) {
        Copy-Item (Join-Path $temp "package/$file") $destination -Force
    }
}
finally {
    Remove-Item $temp -Recurse -Force
}

Write-Output "ConPTY $version is in $(Resolve-Path $destination)"
