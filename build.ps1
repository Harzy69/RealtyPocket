param([string]$Target="")
$ErrorActionPreference='Stop'
$root=$PSScriptRoot
$manifest=Join-Path $root 'src-tauri\Cargo.toml'
$args0=@('build','--release','--locked','--manifest-path',$manifest)
if($Target){$args0+=@('--target',$Target)}
& cargo @args0
if($LASTEXITCODE -ne 0){throw "Cargo build failed: $LASTEXITCODE"}
$targetRoot=if($env:CARGO_TARGET_DIR){$env:CARGO_TARGET_DIR}else{Join-Path $root 'src-tauri\target'}
$release=if($Target){Join-Path $targetRoot "$Target\release"}else{Join-Path $targetRoot 'release'}
$dist=Join-Path $root 'dist';New-Item -ItemType Directory -Force $dist|Out-Null
Copy-Item -LiteralPath (Join-Path $release 'realtypocket.exe') -Destination (Join-Path $dist 'RealtyPocket.exe') -Force
$loader=Join-Path $release 'WebView2Loader.dll';if(Test-Path -LiteralPath $loader){Copy-Item -LiteralPath $loader -Destination $dist -Force}
foreach($f in 'LICENSE','THIRD_PARTY_NOTICES.txt','GUIDE.md'){if(Test-Path -LiteralPath (Join-Path $root $f)){Copy-Item -LiteralPath (Join-Path $root $f) -Destination $dist -Force}}
Copy-Item -LiteralPath (Join-Path $root 'browser-extension') -Destination $dist -Recurse -Force
Write-Host "Ready: $dist\RealtyPocket.exe"
