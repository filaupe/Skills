[CmdletBinding()]
param([string]$DockerContext = "", [switch]$StageUnixExecutables)
$ErrorActionPreference = "Stop"
$repo = $PSScriptRoot
$stage = Join-Path ([IO.Path]::GetTempPath()) ("docatlas-build-" + [guid]::NewGuid().ToString("N"))
$container = "docatlas-build-" + [guid]::NewGuid().ToString("N")
$image = "ghcr.io/rust-cross/cargo-zigbuild@sha256:3abe26afb5537ea225c223c6790c1bf056271ef51ea52d2c4e343c569c8f129a"
$dockerArgs = @()
if ($DockerContext) { $dockerArgs += @("--context", $DockerContext) }
function Invoke-Checked([string]$Program, [string[]]$Arguments) {
    & $Program @Arguments
    if ($LASTEXITCODE -ne 0) { throw "$Program failed: $LASTEXITCODE" }
}
$created = $false
$oldFlags = $env:RUSTFLAGS
Push-Location $repo
try {
    $env:RUSTFLAGS = "-C target-feature=+crt-static"
    Invoke-Checked "cargo" @("test","--locked")
    Invoke-Checked "cargo" @("build","--release","--locked","--target","x86_64-pc-windows-msvc")
    $native = Join-Path $repo "target/x86_64-pc-windows-msvc/release/docatlas.exe"
    Invoke-Checked $native @("--version")
    Invoke-Checked $native @("validate","--root","examples/doc-atlas/large-project")
    [IO.Directory]::CreateDirectory($stage) | Out-Null
    foreach ($entry in @("Cargo.toml","Cargo.lock","src","tests","examples")) {
        Copy-Item -LiteralPath (Join-Path $repo $entry) -Destination $stage -Recurse
    }
    $script = [IO.File]::ReadAllText((Join-Path $repo "scripts/build-cross.sh")).Replace([string][char]13, "")
    [IO.File]::WriteAllText((Join-Path $stage "build-cross.sh"),$script,[Text.UTF8Encoding]::new($false))
    Invoke-Checked "docker" ($dockerArgs + @("create","--name",$container,"--workdir","/work","--entrypoint","/bin/bash",$image,"/work/build-cross.sh"))
    $created = $true
    Invoke-Checked "docker" ($dockerArgs + @("cp","$stage/.",($container + ":/work")))
    Invoke-Checked "docker" ($dockerArgs + @("start","-a",$container))
    $out = Join-Path $stage "out"
    [IO.Directory]::CreateDirectory($out) | Out-Null
    Invoke-Checked "docker" ($dockerArgs + @("cp",($container + ":/work/out/."),$out))
    $status = Get-Content -LiteralPath (Join-Path $out "build-status.tsv")
    foreach ($platform in @("linux-x64","linux-arm64","macos-x64","macos-arm64","windows-arm64")) {
        if (!($status -match ("^" + $platform + "\t.+\tbuilt$"))) { throw "Build missing: $platform" }
    }
    foreach ($platform in @("linux-x64","linux-arm64")) {
        if (!($status -match ("^" + $platform + "\truntime\tpassed$"))) { throw "Runtime test missing: $platform" }
    }
    $platforms = @("windows-x64","windows-arm64","linux-x64","linux-arm64","macos-x64","macos-arm64")
    $bin = Join-Path $repo "plugins/doc-atlas/skills/doc-atlas/bin"
    foreach ($platform in $platforms) {
        $exe = if ($platform.StartsWith("windows-")) { "docatlas.exe" } else { "docatlas" }
        $source = if ($platform -eq "windows-x64") { $native } else { Join-Path $out "$platform/$exe" }
        if (!(Test-Path -LiteralPath $source -PathType Leaf)) { throw "Missing executable: $source" }
        $destination = Join-Path $bin $platform
        [IO.Directory]::CreateDirectory($destination) | Out-Null
        Copy-Item -LiteralPath $source -Destination (Join-Path $destination $exe) -Force
    }
    $lines = foreach ($platform in ($platforms | Sort-Object)) {
        $exe = if ($platform.StartsWith("windows-")) { "docatlas.exe" } else { "docatlas" }
        $hash = (Get-FileHash -LiteralPath (Join-Path $bin "$platform/$exe") -Algorithm SHA256).Hash.ToLowerInvariant()
        "$hash  $platform/$exe"
    }
    [IO.File]::WriteAllText((Join-Path $bin "SHA256SUMS"),(($lines -join [char]10) + [char]10),[Text.UTF8Encoding]::new($false))
    if ($StageUnixExecutables) {
        foreach ($platform in @("linux-x64","linux-arm64","macos-x64","macos-arm64")) {
            Invoke-Checked "git" @("add","--chmod=+x","--","plugins/doc-atlas/skills/doc-atlas/bin/$platform/docatlas")
        }
    }
    $status
    Write-Host "All six executables packaged: $bin"
    Write-Host "macOS and Windows ARM64 need runtime tests on their target platforms."
}
finally {
    if ($created) { & docker @dockerArgs rm -f $container | Out-Null }
    $env:RUSTFLAGS = $oldFlags
    Pop-Location
    Write-Host "Build staging: $stage"
}
