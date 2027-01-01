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
$fontLicense=Join-Path $dist 'font-license';New-Item -ItemType Directory -Force $fontLicense|Out-Null
foreach($f in 'LICENSE.txt','SOURCE.md'){Copy-Item -LiteralPath (Join-Path $root "src-tauri\fonts\$f") -Destination $fontLicense -Force}
$notice="RealtyPocket — Windows x64`r`nРаспакуйте все файлы. Запустите RealtyPocket.exe. Оставьте WebView2Loader.dll рядом, если файл присутствует.`r`nДокументация: GUIDE.md. MIT; шрифты: font-license.`r`nhttps://github.com/Harzy69/RealtyPocket`r`n"
[IO.File]::WriteAllText((Join-Path $dist 'README.txt'),$notice,(New-Object Text.UTF8Encoding($false)))
Write-Host "Ready: $dist\RealtyPocket.exe"
