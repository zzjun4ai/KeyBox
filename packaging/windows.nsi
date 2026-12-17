Unicode true
!include "MUI2.nsh"
!include "x64.nsh"
!ifndef VERSION
  !error "VERSION is required"
!endif
Name "KeyBox"
OutFile "${OUTPUT_FILE}"
InstallDir "$LOCALAPPDATA\KeyBox"
InstallDirRegKey HKCU "Software\Microsoft\Windows\CurrentVersion\Uninstall\KeyBox" "InstallLocation"
RequestExecutionLevel user
SetCompressor /SOLID lzma
Icon "${__FILEDIR__}\..\assets\icon.ico"
UninstallIcon "${__FILEDIR__}\..\assets\icon.ico"
VIProductVersion "${VERSION}.0"
VIAddVersionKey /LANG=1033 "ProductName" "KeyBox"
VIAddVersionKey /LANG=1033 "FileDescription" "KeyBox Installer"
VIAddVersionKey /LANG=1033 "FileVersion" "${VERSION}"
VIAddVersionKey /LANG=1033 "LegalCopyright" "zzjun4ai"
!define MUI_ABORTWARNING
!insertmacro MUI_PAGE_WELCOME
!insertmacro MUI_PAGE_DIRECTORY
!insertmacro MUI_PAGE_INSTFILES
!insertmacro MUI_PAGE_FINISH
!insertmacro MUI_UNPAGE_CONFIRM
!insertmacro MUI_UNPAGE_INSTFILES
!insertmacro MUI_LANGUAGE "English"
!insertmacro MUI_LANGUAGE "SimpChinese"

Function .onInit
  ${IfNot} ${RunningX64}
    MessageBox MB_OK|MB_ICONSTOP "KeyBox requires 64-bit Windows."
    SetErrorLevel 2
    Quit
  ${EndIf}
FunctionEnd

Section "KeyBox"
  SetShellVarContext current
  SetOutPath "$INSTDIR"
  SetOverwrite on
  ClearErrors
  File /oname=keybox.exe "${APP_EXE}"
  IfErrors 0 copied
    SetErrorLevel 2
    Quit
  copied:
  File /oname=vcruntime140.dll "${CRT_DLL}"
  WriteUninstaller "$INSTDIR\uninstall.exe"
  CreateDirectory "$SMPROGRAMS\KeyBox"
  CreateShortcut "$SMPROGRAMS\KeyBox\KeyBox.lnk" "$INSTDIR\keybox.exe"
  WriteRegStr HKCU "Software\Microsoft\Windows\CurrentVersion\Uninstall\KeyBox" "DisplayName" "KeyBox"
  WriteRegStr HKCU "Software\Microsoft\Windows\CurrentVersion\Uninstall\KeyBox" "DisplayVersion" "${VERSION}"
  WriteRegStr HKCU "Software\Microsoft\Windows\CurrentVersion\Uninstall\KeyBox" "Publisher" "zzjun4ai"
  WriteRegStr HKCU "Software\Microsoft\Windows\CurrentVersion\Uninstall\KeyBox" "InstallLocation" "$INSTDIR"
  WriteRegStr HKCU "Software\Microsoft\Windows\CurrentVersion\Uninstall\KeyBox" "DisplayIcon" "$INSTDIR\keybox.exe"
  WriteRegStr HKCU "Software\Microsoft\Windows\CurrentVersion\Uninstall\KeyBox" "UninstallString" '"$INSTDIR\uninstall.exe"'
  WriteRegStr HKCU "Software\Microsoft\Windows\CurrentVersion\Uninstall\KeyBox" "QuietUninstallString" '"$INSTDIR\uninstall.exe" /S'
  WriteRegDWORD HKCU "Software\Microsoft\Windows\CurrentVersion\Uninstall\KeyBox" "NoModify" 1
  WriteRegDWORD HKCU "Software\Microsoft\Windows\CurrentVersion\Uninstall\KeyBox" "NoRepair" 1
SectionEnd

Section "Uninstall"
  SetShellVarContext current
  Delete "$INSTDIR\keybox.exe"
  Delete "$INSTDIR\vcruntime140.dll"
  Delete "$INSTDIR\uninstall.exe"
  RMDir "$INSTDIR"
  Delete "$SMPROGRAMS\KeyBox\KeyBox.lnk"
  RMDir "$SMPROGRAMS\KeyBox"
  DeleteRegKey HKCU "Software\Microsoft\Windows\CurrentVersion\Uninstall\KeyBox"
SectionEnd
