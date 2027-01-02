# Builds a debug-signed APK: tools/android/build.ps1 [-Abi x86_64] [-Install]
# arm64-v8a is for phones, x86_64 for the emulator. Needs ANDROID_HOME with an NDK, build tools
# and a platform, a JDK, and `rustup target add aarch64-linux-android x86_64-linux-android`.
param(
    [ValidateSet('arm64-v8a', 'x86_64')] [string] $Abi = 'arm64-v8a',
    [switch] $Install
)
$ErrorActionPreference = 'Stop'

function Invoke-Tool([string] $Tool, [string[]] $Arguments) {
    & $Tool @Arguments
    if ($LASTEXITCODE -ne 0) { throw "$Tool failed with exit code $LASTEXITCODE" }
}

function Get-Newest([string] $Folder) {
    $newest = Get-ChildItem (Join-Path $env:ANDROID_HOME $Folder) -Directory |
        Sort-Object { [version] (($_.Name -replace '^android-', '') -replace '^(\d+)$', '$1.0') } |
        Select-Object -Last 1
    if (-not $newest) { throw "Nothing installed in $env:ANDROID_HOME\$Folder" }
    $newest.FullName
}

$root = (Resolve-Path "$PSScriptRoot\..\..").Path
$target = @{ 'arm64-v8a' = 'aarch64-linux-android'; 'x86_64' = 'x86_64-linux-android' }[$Abi]
$llvm = "$(Get-Newest 'ndk')\toolchains\llvm\prebuilt\windows-x86_64\bin"
$tools = Get-Newest 'build-tools'
$platform = Get-Newest 'platforms'

# 31 is minSdkVersion in the manifest.
$clang = "$llvm\${target}31-clang.cmd"
$name = $target -replace '-', '_'
Set-Item "env:CARGO_TARGET_$($name.ToUpper())_LINKER" $clang
Set-Item "env:CC_$name" $clang
Set-Item "env:AR_$name" "$llvm\llvm-ar.exe"

# A library only here, so that desktop builds do not link one as well.
Invoke-Tool cargo @('rustc', '--manifest-path', "$root\Cargo.toml", '--target-dir', "$root\target",
    '--lib', '--crate-type', 'cdylib', '--target', $target)

$out = "$root\target\android\$Abi"
if (Test-Path $out) { Remove-Item -Recurse -Force $out }
New-Item -ItemType Directory -Force "$out\lib\$Abi" | Out-Null
Invoke-Tool "$llvm\llvm-strip.exe" @('-o', "$out\lib\$Abi\libwalkr.so", "$root\target\$target\debug\libwalkr.so")

Invoke-Tool "$tools\aapt2.exe" @('link', '--debug-mode', '-I', "$platform\android.jar",
    '--manifest', "$PSScriptRoot\AndroidManifest.xml", '-A', "$root\assets", '-o', "$out\unaligned.apk")
Push-Location $out
try {
    # Stored, not compressed: Android maps the library straight from the APK.
    Invoke-Tool "$tools\aapt.exe" @('add', '-0', 'so', 'unaligned.apk', "lib/$Abi/libwalkr.so")
} finally {
    Pop-Location
}
$apk = "$out\walkr.apk"
Invoke-Tool "$tools\zipalign.exe" @('-P', '16', '4', "$out\unaligned.apk", $apk)

$keystore = "$env:USERPROFILE\.android\debug.keystore"
if (-not (Test-Path $keystore)) {
    Invoke-Tool keytool @('-genkeypair', '-keystore', $keystore, '-storepass', 'android', '-keypass', 'android',
        '-alias', 'androiddebugkey', '-keyalg', 'RSA', '-validity', '10000', '-dname', 'CN=Android Debug')
}
Invoke-Tool "$tools\apksigner.bat" @('sign', '--ks', $keystore, '--ks-pass', 'pass:android', $apk)
Write-Host "Built $apk"

if ($Install) { Invoke-Tool "$env:ANDROID_HOME\platform-tools\adb.exe" @('install', '-r', $apk) }
