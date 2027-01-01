# NSIS installer runtime and reproducible tooling

The RealtyPocket Windows setup/uninstaller is generated using the official
NSIS (Nullsoft Scriptable Install System) 3.13 Windows ZIP, released on
2026-09-27. The compiler is a build tool, not bundled in the installed app.
The setup wrapper uses the official 32-bit Unicode NSIS stub and installs
the native x64 (AMD64) application, explicitly rejecting unsupported Windows
architectures. The project selects the zlib compressor (not LZMA).

Official project: https://nsis.sourceforge.io/
Release archive and published SHA-256:
https://sourceforge.net/projects/nsis/files/NSIS%203/3.13/nsis-3.13.zip/download
Official source release:
https://sourceforge.net/projects/nsis/files/NSIS%203/3.13/nsis-3.13-src.tar.bz2/download

| Original file | SHA-256 |
| --- | --- |
| nsis-3.13.zip (published by official SourceForge project, independently matched locally) | BA63DFFC4410EE89193E1CB5A41989991BD77C61068DA17E3156D136B7B0B3D8 |
| Bin/makensis.exe | 65343C225EC88393CC4453B0963CAF63F763F42F48CB55736D51893FF2E29D4A |
| Stubs/zlib_solid-x86-unicode | 5C376C4B417D81CB17FCB576471B64ABB49D6D99EF75699D4968D803EA5D5F4E |
| Plugins/x86-unicode/System.dll | AFE032F942E2ED0BF7494EC08BA813F5739FB522C640BDE81D30ECAF9F894432 |
| COPYING (copied unmodified to NSIS-COPYING.txt) | 388357C1215FF403C5EBDE3A5ECD273E68F8B79A579996775245D1EE65442ABA |

NSIS source, plugins, and the zlib compression module are provided under
the zlib/libpng license as described in the official COPYING document.
The source file NSIS-COPYING.txt preserves the full upstream copyright
and license texts, including notices for the optional compressors. NSIS
is not authored by RealtyPocket; our installer script is MIT-licensed
alongside the application, while the NSIS runtime retains its original
license. RealtyPocket does not distribute the compiler itself.

WebView2 detection follows Microsoft's official Runtime deployment guidance:
https://learn.microsoft.com/en-us/microsoft-edge/webview2/concepts/distribution#detect-if-a-webview2-runtime-is-already-installed
If the runtime is missing, setup informs the user and offers the official
download page without downloading or installing anything automatically:
https://developer.microsoft.com/microsoft-edge/webview2/