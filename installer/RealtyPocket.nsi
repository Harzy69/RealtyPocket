; RealtyPocket per-user Windows setup. Never writes to or removes the catalog.
Unicode true
RequestExecutionLevel user
SetCompressor /SOLID zlib
CRCCheck on
AllowSkipFiles off
SetOverwrite on

!include "MUI2.nsh"
!include "LogicLib.nsh"
!include "FileFunc.nsh"
!include "x64.nsh"
!include "WinVer.nsh"
!include "WordFunc.nsh"

!ifndef RP_VERSION
  !define RP_VERSION "10.0.0"
!endif
!ifndef RP_VERSION_NUM
  !define RP_VERSION_NUM "10.0.0.0"
!endif
!ifndef RP_DIST
  !error "Provide RP_DIST (the verified portable dist directory)"
!endif
!ifndef RP_OUTPUT
  !error "Provide RP_OUTPUT (absolute Setup.exe path)"
!endif
!ifndef RP_SOURCE
  !error "Provide RP_SOURCE (absolute RealtyPocket source root)"
!endif

!define UNINSTALL_KEY "Software\Microsoft\Windows\CurrentVersion\Uninstall\RealtyPocket"
!define MARKER ".realtypocket-installer"
!define NORMAL_MARK "RealtyPocket-Installer-v1"
!define QA_MARK "RealtyPocket-Installer-QA-v1"
!define QA_PREFIX "RealtyPocket-Installer-QA-"
!define WV2_KEY "Software\Microsoft\EdgeUpdate\Clients\{F3017226-FE2A-4295-8BDF-00C3A9A7E4C5}"
!define WV2_URL "https://developer.microsoft.com/microsoft-edge/webview2/"

Name "RealtyPocket ${RP_VERSION}"
OutFile "${RP_OUTPUT}"
InstallDir "$LOCALAPPDATA\Programs\RealtyPocket"
InstallDirRegKey HKCU "${UNINSTALL_KEY}" "InstallLocation"
Icon "${RP_SOURCE}\src-tauri\icons\app.ico"
UninstallIcon "${RP_SOURCE}\src-tauri\icons\app.ico"
VIProductVersion "${RP_VERSION_NUM}"
VIAddVersionKey /LANG=1033 "ProductName" "RealtyPocket"
VIAddVersionKey /LANG=1033 "FileDescription" "RealtyPocket Windows x64 Setup"
VIAddVersionKey /LANG=1033 "FileVersion" "${RP_VERSION}"
VIAddVersionKey /LANG=1033 "ProductVersion" "${RP_VERSION}"
VIAddVersionKey /LANG=1033 "CompanyName" "RealtyPocket contributors"
VIAddVersionKey /LANG=1033 "LegalCopyright" "RealtyPocket contributors"

Var QaMode
Var InstallError
Var ExistingDir

!define MUI_ABORTWARNING
!define MUI_ICON "${RP_SOURCE}\src-tauri\icons\app.ico"
!define MUI_UNICON "${RP_SOURCE}\src-tauri\icons\app.ico"
!define MUI_WELCOMEPAGE_TITLE "Установка RealtyPocket ${RP_VERSION}"
!define MUI_WELCOMEPAGE_TEXT "Мастер установит приложение для текущего пользователя Windows. Права администратора не нужны.$\r$\n$\r$\nКаталог, настройки и резервные копии хранятся отдельно в %LOCALAPPDATA%\RealtyPocket; мастер их не изменяет и не удаляет."
!insertmacro MUI_PAGE_WELCOME
!define MUI_PAGE_CUSTOMFUNCTION_LEAVE VerifyDirectory
!insertmacro MUI_PAGE_DIRECTORY
!insertmacro MUI_PAGE_INSTFILES
!define MUI_FINISHPAGE_TITLE "RealtyPocket установлен"
!define MUI_FINISHPAGE_TEXT "Запустите RealtyPocket через меню «Пуск». Ваш каталог и его резервные копии сохранены отдельно от приложения."
!insertmacro MUI_PAGE_FINISH

!insertmacro MUI_UNPAGE_CONFIRM
!insertmacro MUI_UNPAGE_INSTFILES
!insertmacro MUI_LANGUAGE "Russian"

Function .onInit
  SetShellVarContext current
  StrCpy $QaMode "0"
  ${GetParameters} $R0
  ClearErrors
  ${GetOptions} $R0 "/PORTABLEQA" $R1
  ${IfNot} ${Errors}
    StrCpy $QaMode "1"
  ${EndIf}
  ${IfNot} ${IsNativeAMD64}
    MessageBox MB_OK|MB_ICONSTOP "Этот установщик предназначен для 64-разрядной Windows на процессоре Intel или AMD (x64)." /SD IDOK
    SetErrorLevel 1
    Abort
  ${EndIf}
  ${IfNot} ${AtLeastWin10}
    MessageBox MB_OK|MB_ICONSTOP "Требуется Windows 10 или Windows 11." /SD IDOK
    SetErrorLevel 1
    Abort
  ${EndIf}
  ${If} $QaMode == "1"
    ; QA is deliberately silent and may only target an explicitly named QA folder.
    ${IfNot} ${Silent}
      MessageBox MB_OK|MB_ICONSTOP "Режим PORTABLEQA доступен только с /S и отдельной тестовой папкой." /SD IDOK
      SetErrorLevel 1
      Abort
    ${EndIf}
  ${Else}
    Call CheckWebView2
  ${EndIf}
FunctionEnd

Function CheckWebView2
  ; Per Microsoft: the 32-bit machine registry view and per-user pv version.
  SetRegView 32
  ReadRegStr $R0 HKLM "${WV2_KEY}" "pv"
  ${If} $R0 != ""
    ${VersionCompare} $R0 "0.0.0.0" $R1
    ${If} $R1 == "1"
      SetRegView 64
      Return
    ${EndIf}
  ${EndIf}
  ReadRegStr $R0 HKCU "${WV2_KEY}" "pv"
  ${If} $R0 != ""
    ${VersionCompare} $R0 "0.0.0.0" $R1
    ${If} $R1 == "1"
      SetRegView 64
      Return
    ${EndIf}
  ${EndIf}
  SetRegView 64
  MessageBox MB_YESNO|MB_ICONEXCLAMATION "Для запуска RealtyPocket требуется Microsoft Edge WebView2 Runtime.$\r$\nУстановите среду выполнения с официальной страницы и повторите установку.$\r$\n${WV2_URL}$\r$\n$\r$\nОткрыть официальную страницу?" /SD IDNO IDNO +2
  ExecShell "open" "${WV2_URL}"
  SetErrorLevel 2
  Abort
FunctionEnd

; Reject directory junctions/symlinks in the chosen path and reparse points
; in every known payload destination. This avoids following a path into the
; catalog or an unrelated folder, including during removal.
!macro CheckChildReparse REL
  System::Call 'kernel32::GetFileAttributesW(w "$INSTDIR\${REL}") i.r1'
  ${If} $1 != -1
    IntOp $2 $1 & 0x400
    ${If} $2 != 0
      StrCpy $InstallError "Папка установки или файл использует ссылку/точку повторной обработки. Выберите обычную локальную папку."
    ${EndIf}
  ${EndIf}
!macroend

!macro CheckInstallPaths
  StrCpy $R0 "$INSTDIR"
  ${DoWhile} $R0 != ""
    System::Call 'kernel32::GetFileAttributesW(w "$R0") i.r1'
    ${If} $1 != -1
      IntOp $2 $1 & 0x400
      ${If} $2 != 0
        StrCpy $InstallError "Путь установки содержит ссылку или точку повторной обработки. Выберите обычную локальную папку."
        ${ExitDo}
      ${EndIf}
    ${EndIf}
    ${GetParent} "$R0" $R1
    ${If} $R1 == $R0
      ${ExitDo}
    ${EndIf}
    StrCpy $R0 $R1
  ${Loop}
  !insertmacro CheckChildReparse "${MARKER}"
  !insertmacro CheckChildReparse "Uninstall-RealtyPocket.exe"
  !insertmacro CheckChildReparse "RealtyPocket.exe"
  !insertmacro CheckChildReparse "WebView2Loader.dll"
  !insertmacro CheckChildReparse "README.txt"
  !insertmacro CheckChildReparse "GUIDE.md"
  !insertmacro CheckChildReparse "LICENSE"
  !insertmacro CheckChildReparse "THIRD_PARTY_NOTICES.txt"
  !insertmacro CheckChildReparse "browser-extension"
  !insertmacro CheckChildReparse "browser-extension\manifest.json"
  !insertmacro CheckChildReparse "browser-extension\capture.js"
  !insertmacro CheckChildReparse "browser-extension\popup.html"
  !insertmacro CheckChildReparse "browser-extension\popup.js"
  !insertmacro CheckChildReparse "browser-extension\test.js"
  !insertmacro CheckChildReparse "font-license"
  !insertmacro CheckChildReparse "font-license\LICENSE.txt"
  !insertmacro CheckChildReparse "font-license\SOURCE.md"
  !insertmacro CheckChildReparse "installer-license"
  !insertmacro CheckChildReparse "installer-license\NSIS-COPYING.txt"
  !insertmacro CheckChildReparse "installer-license\NSIS-SOURCE.md"
!macroend

; A directory may be new/empty or an existing installation of the same kind.
; Never install into the data directory, a drive root, or an arbitrary nonempty
; folder. Known files in an existing installation can be safely updated.
Function ValidateTarget
  StrCpy $InstallError ""
  System::Call 'kernel32::GetFullPathNameW(w "$INSTDIR",i 1024,w .r4,p0) i.r0'
  ${If} $0 <= 0
  ${OrIf} $0 >= 1024
    StrCpy $InstallError "Не удалось определить путь установки."
    Return
  ${EndIf}
  StrCpy $INSTDIR $4
  !insertmacro CheckInstallPaths
  ${If} $InstallError != ""
    Return
  ${EndIf}
  ${GetRoot} "$INSTDIR" $R0
  ${If} "$INSTDIR" == "$R0"
  ${OrIf} "$INSTDIR" == "$R0\"
    StrCpy $InstallError "Выберите отдельную папку, а не корень диска."
    Return
  ${EndIf}
  System::Call 'kernel32::GetFullPathNameW(w "$LOCALAPPDATA\RealtyPocket",i 1024,w .r4,p0) i.r0'
  ${If} $0 <= 0
  ${OrIf} $0 >= 1024
    StrCpy $InstallError "Не удалось определить отдельную папку каталога."
    Return
  ${EndIf}
  StrCpy $R0 $4
  StrLen $R1 $R0
  StrCpy $R2 $INSTDIR $R1
  ${If} $R2 == $R0
    StrCpy $R3 $INSTDIR 1 $R1
    ${If} $R3 == ""
    ${OrIf} $R3 == "\"
      StrCpy $InstallError "Папка базы данных зарезервирована. Выберите отдельную папку для приложения."
      Return
    ${EndIf}
  ${EndIf}
  ${If} $QaMode == "1"
    ${GetFileName} "$INSTDIR" $R0
    StrCpy $R1 $R0 26
    ${If} $R1 != "${QA_PREFIX}"
    ${OrIf} $R0 == "${QA_PREFIX}"
      StrCpy $InstallError "PORTABLEQA допускает только отдельную папку RealtyPocket-Installer-QA-<имя>."
      Return
    ${EndIf}
  ${Else}
    ; Only one registered per-user installation. Updating a different folder
    ; would orphan the existing uninstall entry and Start menu shortcuts.
    SetRegView 64
    ReadRegStr $ExistingDir HKCU "${UNINSTALL_KEY}" "InstallLocation"
    ${If} $ExistingDir != ""
      System::Call 'kernel32::GetFullPathNameW(w "$ExistingDir",i 1024,w .r4,p0) i.r0'
      ${If} $0 <= 0
      ${OrIf} $0 >= 1024
        StrCpy $ExistingDir ""
      ${Else}
        StrCpy $ExistingDir $4
      ${EndIf}
      ${If} $ExistingDir != $INSTDIR
      ${AndIf} ${FileExists} "$ExistingDir\${MARKER}"
        StrCpy $InstallError "Найдена существующая установка: $ExistingDir.$\r$\nВыберите эту папку или сначала удалите приложение. База каталога останется."
        Return
      ${EndIf}
    ${EndIf}
  ${EndIf}
  ${If} ${FileExists} "$INSTDIR\${MARKER}"
    ClearErrors
    FileOpen $0 "$INSTDIR\${MARKER}" r
    ${If} ${Errors}
      StrCpy $InstallError "Не удалось прочитать метку существующей установки."
      Return
    ${EndIf}
    FileRead $0 $1
    FileClose $0
    ${If} $QaMode == "1"
      ${If} $1 != "${QA_MARK}"
        StrCpy $InstallError "Тестовый режим не заменяет обычную установку."
      ${EndIf}
    ${Else}
      ${If} $1 != "${NORMAL_MARK}"
        StrCpy $InstallError "Папка не содержит подходящую предыдущую установку RealtyPocket."
      ${EndIf}
    ${EndIf}
    Return
  ${EndIf}
  ; No marker: avoid replacing user documents/portable copies/other programs.
  ClearErrors
  FindFirst $0 $1 "$INSTDIR\*.*"
  ${If} ${Errors}
    ClearErrors
    Return
  ${EndIf}
  ${DoWhile} $1 != ""
    ${If} $1 != "."
    ${AndIf} $1 != ".."
      StrCpy $InstallError "Папка не пуста. Выберите новую папку, чтобы сохранить существующие файлы."
      ${ExitDo}
    ${EndIf}
    ClearErrors
    FindNext $0 $1
    ${If} ${Errors}
      ${ExitDo}
    ${EndIf}
  ${Loop}
  FindClose $0
  ClearErrors
FunctionEnd

Function VerifyDirectory
  Call ValidateTarget
  ${If} $InstallError != ""
    MessageBox MB_OK|MB_ICONSTOP "$InstallError" /SD IDOK
    Abort
  ${EndIf}
FunctionEnd

; Prevent replacing/removing an executable or DLL while it is in use.
!macro VerifyWritable FILE
  ${If} ${FileExists} "$INSTDIR\${FILE}"
    System::Call 'kernel32::CreateFileW(w "$INSTDIR\${FILE}",i 0x40000000,i 0,p0,i 3,i 0x80,p0) p.r0'
    ${If} $0 == -1
      MessageBox MB_OK|MB_ICONSTOP "Закройте RealtyPocket и программы, использующие файл ${FILE}, затем повторите операцию." /SD IDOK
      SetErrorLevel 3
      Abort
    ${EndIf}
    System::Call 'kernel32::CloseHandle(p r0)'
  ${EndIf}
!macroend

Section "RealtyPocket" SEC_REQUIRED
  SectionIn RO
  Call ValidateTarget ; also applies to /S installations, where pages are skipped
  ${If} $InstallError != ""
    MessageBox MB_OK|MB_ICONSTOP "$InstallError" /SD IDOK
    SetErrorLevel 1
    Abort
  ${EndIf}
  !insertmacro VerifyWritable "RealtyPocket.exe"
  !insertmacro VerifyWritable "WebView2Loader.dll"

  ; Mark the verified directory before extraction, so a failed copy can be
  ; repeated safely instead of treating its own partial payload as unrelated.
  SetOutPath "$INSTDIR"
  ClearErrors
  FileOpen $0 "$INSTDIR\${MARKER}" w
  ${If} ${Errors}
    MessageBox MB_OK|MB_ICONSTOP "Нет доступа к папке установки." /SD IDOK
    SetErrorLevel 3
    Abort
  ${EndIf}
  ${If} $QaMode == "1"
    FileWrite $0 "${QA_MARK}"
  ${Else}
    FileWrite $0 "${NORMAL_MARK}"
  ${EndIf}
  FileClose $0
  ${If} ${Errors}
    MessageBox MB_OK|MB_ICONSTOP "Не удалось сохранить метку установки." /SD IDOK
    SetErrorLevel 3
    Abort
  ${EndIf}
  WriteUninstaller "$INSTDIR\Uninstall-RealtyPocket.exe"
  ${If} ${Errors}
    MessageBox MB_OK|MB_ICONSTOP "Не удалось создать программу удаления." /SD IDOK
    SetErrorLevel 3
    Abort
  ${EndIf}

  ; Explicit, build-verified portable payload only. No databases, wildcard file
  ; trees, downloads, launch-on-finish, registry-wide or system changes.
  ClearErrors
  File "${RP_DIST}\RealtyPocket.exe"
  File "${RP_DIST}\WebView2Loader.dll"
  File "${RP_DIST}\README.txt"
  File "${RP_DIST}\GUIDE.md"
  File "${RP_DIST}\LICENSE"
  File "${RP_DIST}\THIRD_PARTY_NOTICES.txt"
  SetOutPath "$INSTDIR\browser-extension"
  File "${RP_DIST}\browser-extension\manifest.json"
  File "${RP_DIST}\browser-extension\capture.js"
  File "${RP_DIST}\browser-extension\popup.html"
  File "${RP_DIST}\browser-extension\popup.js"
  File "${RP_DIST}\browser-extension\test.js"
  SetOutPath "$INSTDIR\font-license"
  File "${RP_DIST}\font-license\LICENSE.txt"
  File "${RP_DIST}\font-license\SOURCE.md"
  SetOutPath "$INSTDIR\installer-license"
  File "${RP_SOURCE}\installer\NSIS-COPYING.txt"
  File "${RP_SOURCE}\installer\NSIS-SOURCE.md"
  SetOutPath "$INSTDIR"
  ${If} ${Errors}
    MessageBox MB_OK|MB_ICONSTOP "Не удалось скопировать все файлы. Повторите установку после проверки доступа к папке." /SD IDOK
    SetErrorLevel 3
    Abort
  ${EndIf}

  ${If} $QaMode != "1"
    SetShellVarContext current
    SetRegView 64
    CreateDirectory "$SMPROGRAMS\RealtyPocket"
    CreateShortCut "$SMPROGRAMS\RealtyPocket\RealtyPocket.lnk" "$INSTDIR\RealtyPocket.exe" "" "$INSTDIR\RealtyPocket.exe" 0
    CreateShortCut "$SMPROGRAMS\RealtyPocket\Удалить RealtyPocket.lnk" "$INSTDIR\Uninstall-RealtyPocket.exe"
    WriteRegStr HKCU "${UNINSTALL_KEY}" "DisplayName" "RealtyPocket"
    WriteRegStr HKCU "${UNINSTALL_KEY}" "DisplayVersion" "${RP_VERSION}"
    WriteRegStr HKCU "${UNINSTALL_KEY}" "Publisher" "RealtyPocket contributors"
    WriteRegStr HKCU "${UNINSTALL_KEY}" "InstallLocation" "$INSTDIR"
    WriteRegStr HKCU "${UNINSTALL_KEY}" "DisplayIcon" "$INSTDIR\RealtyPocket.exe,0"
    WriteRegStr HKCU "${UNINSTALL_KEY}" "UninstallString" '$\"$INSTDIR\Uninstall-RealtyPocket.exe$\"'
    WriteRegStr HKCU "${UNINSTALL_KEY}" "QuietUninstallString" '$\"$INSTDIR\Uninstall-RealtyPocket.exe$\" /S'
    WriteRegStr HKCU "${UNINSTALL_KEY}" "URLInfoAbout" "https://github.com/Harzy69/RealtyPocket"
    WriteRegDWORD HKCU "${UNINSTALL_KEY}" "NoRepair" 1
    WriteRegDWORD HKCU "${UNINSTALL_KEY}" "NoModify" 1
  ${EndIf}
  SetErrorLevel 0
SectionEnd

Function un.onInit
  SetShellVarContext current
  System::Call 'kernel32::GetFullPathNameW(w "$INSTDIR",i 1024,w .r4,p0) i.r0'
  ${If} $0 <= 0
  ${OrIf} $0 >= 1024
    SetErrorLevel 1
    Abort
  ${EndIf}
  StrCpy $INSTDIR $4
  StrCpy $InstallError ""
  !insertmacro CheckInstallPaths
  ${If} $InstallError != ""
    MessageBox MB_OK|MB_ICONSTOP "$InstallError" /SD IDOK
    SetErrorLevel 1
    Abort
  ${EndIf}
  ClearErrors
  FileOpen $0 "$INSTDIR\${MARKER}" r
  ${If} ${Errors}
    MessageBox MB_OK|MB_ICONSTOP "Это не папка установки RealtyPocket. Файлы не изменены." /SD IDOK
    SetErrorLevel 1
    Abort
  ${EndIf}
  FileRead $0 $1
  FileClose $0
  StrCpy $QaMode ""
  ${If} $1 == "${NORMAL_MARK}"
    StrCpy $QaMode "0"
  ${ElseIf} $1 == "${QA_MARK}"
    StrCpy $QaMode "1"
  ${Else}
    MessageBox MB_OK|MB_ICONSTOP "Метка установки не распознана. Файлы не изменены." /SD IDOK
    SetErrorLevel 1
    Abort
  ${EndIf}
  ${GetParameters} $R0
  ClearErrors
  ${GetOptions} $R0 "/PORTABLEQA" $R1
  ${If} $QaMode == "1"
    ${If} ${Errors}
      MessageBox MB_OK|MB_ICONSTOP "Для тестовой папки требуется /S /PORTABLEQA." /SD IDOK
      SetErrorLevel 1
      Abort
    ${EndIf}
    ${IfNot} ${Silent}
      SetErrorLevel 1
      Abort
    ${EndIf}
    ${GetFileName} "$INSTDIR" $R0
    StrCpy $R1 $R0 26
    ${If} $R1 != "${QA_PREFIX}"
    ${OrIf} $R0 == "${QA_PREFIX}"
      SetErrorLevel 1
      Abort
    ${EndIf}
  ${Else}
    ${IfNot} ${Errors}
      MessageBox MB_OK|MB_ICONSTOP "Тестовый режим не удаляет обычную установку." /SD IDOK
      SetErrorLevel 1
      Abort
    ${EndIf}
  ${EndIf}
FunctionEnd

!macro DeleteKnown FILE
  ${If} ${FileExists} "$INSTDIR\${FILE}"
    Delete "$INSTDIR\${FILE}"
  ${EndIf}
!macroend

Section "Uninstall"
  !insertmacro VerifyWritable "RealtyPocket.exe"
  !insertmacro VerifyWritable "WebView2Loader.dll"

  SetOutPath "$TEMP"
  ClearErrors
  !insertmacro DeleteKnown "RealtyPocket.exe"
  !insertmacro DeleteKnown "WebView2Loader.dll"
  !insertmacro DeleteKnown "README.txt"
  !insertmacro DeleteKnown "GUIDE.md"
  !insertmacro DeleteKnown "LICENSE"
  !insertmacro DeleteKnown "THIRD_PARTY_NOTICES.txt"
  !insertmacro DeleteKnown "browser-extension\manifest.json"
  !insertmacro DeleteKnown "browser-extension\capture.js"
  !insertmacro DeleteKnown "browser-extension\popup.html"
  !insertmacro DeleteKnown "browser-extension\popup.js"
  !insertmacro DeleteKnown "browser-extension\test.js"
  !insertmacro DeleteKnown "font-license\LICENSE.txt"
  !insertmacro DeleteKnown "font-license\SOURCE.md"
  !insertmacro DeleteKnown "installer-license\NSIS-COPYING.txt"
  !insertmacro DeleteKnown "installer-license\NSIS-SOURCE.md"
  ${If} ${Errors}
    MessageBox MB_OK|MB_ICONSTOP "Некоторые файлы приложения заняты. Закройте их и повторите удаление. Каталог не затронут." /SD IDOK
    SetErrorLevel 3
    Abort
  ${EndIf}

  ${If} $QaMode != "1"
    SetShellVarContext current
    SetRegView 64
    ReadRegStr $ExistingDir HKCU "${UNINSTALL_KEY}" "InstallLocation"
    ${If} $ExistingDir != ""
      System::Call 'kernel32::GetFullPathNameW(w "$ExistingDir",i 1024,w .r4,p0) i.r0'
      ${If} $0 <= 0
      ${OrIf} $0 >= 1024
        StrCpy $ExistingDir ""
      ${Else}
        StrCpy $ExistingDir $4
      ${EndIf}
      ; A moved/older installation cannot remove another install's shortcuts.
      ${If} $ExistingDir == $INSTDIR
        Delete "$SMPROGRAMS\RealtyPocket\RealtyPocket.lnk"
        Delete "$SMPROGRAMS\RealtyPocket\Удалить RealtyPocket.lnk"
        RMDir "$SMPROGRAMS\RealtyPocket"
        DeleteRegKey HKCU "${UNINSTALL_KEY}"
      ${EndIf}
    ${EndIf}
  ${EndIf}

  ; Non-recursive only; unrelated files and all user catalog files are preserved.
  RMDir "$INSTDIR\browser-extension"
  RMDir "$INSTDIR\font-license"
  RMDir "$INSTDIR\installer-license"
  Delete "$INSTDIR\${MARKER}"
  Delete "$INSTDIR\Uninstall-RealtyPocket.exe"
  RMDir "$INSTDIR"
  SetErrorLevel 0
SectionEnd
