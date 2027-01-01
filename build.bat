@echo off
setlocal
cd /d "%~dp0"
set "CSC=%WINDIR%\Microsoft.NET\Framework64\v4.0.30319\csc.exe"
if not exist "%CSC%" set "CSC=%WINDIR%\Microsoft.NET\Framework\v4.0.30319\csc.exe"
if not exist "%CSC%" (
  echo .NET Framework C# compiler not found.
  pause
  exit /b 1
)
"%CSC%" /nologo /target:winexe /optimize+ /r:System.Windows.Forms.dll /r:System.Drawing.dll /r:System.Web.Extensions.dll /r:System.IO.Compression.dll /r:System.IO.Compression.FileSystem.dll /r:System.Xml.dll /win32icon:"assets\app.ico" /out:RealtyPocket.exe RealtyPocket.cs Workspace.cs
if errorlevel 1 (
  echo Build failed.
  pause
  exit /b 1
)
echo Build complete. Run RealtyPocket.exe.
pause
