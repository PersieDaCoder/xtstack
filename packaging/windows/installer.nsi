Unicode true
!include "MUI2.nsh"
!include "WinMessages.nsh"
!include "StrFunc.nsh"

${StrStr}
${UnStrStr}
${UnStrRep}

!define NAME "XTStack"
!define KEY "Software\Microsoft\Windows\CurrentVersion\Uninstall\XTStack"

Name "${NAME}"
OutFile "${OUTFILE}"
InstallDir "$LOCALAPPDATA\Programs\${NAME}"
InstallDirRegKey HKCU "${KEY}" "InstallLocation"
RequestExecutionLevel user
SetCompressor /SOLID lzma

!define MUI_ICON "${ICON}"
!define MUI_UNICON "${ICON}"
!define MUI_FINISHPAGE_RUN "$INSTDIR\XTStack.exe"
!insertmacro MUI_PAGE_WELCOME
!insertmacro MUI_PAGE_DIRECTORY
!insertmacro MUI_PAGE_INSTFILES
!insertmacro MUI_PAGE_FINISH
!insertmacro MUI_UNPAGE_CONFIRM
!insertmacro MUI_UNPAGE_INSTFILES
!insertmacro MUI_LANGUAGE "English"

Function AddToUserPath
  ReadRegStr $0 HKCU "Environment" "Path"
  StrCpy $1 "$INSTDIR\cli"
  StrCpy $3 ";$0;"
  ${StrStr} $2 "$3" ";$1;"
  StrCmp $2 "" 0 done
  StrCmp $0 "" 0 append
  WriteRegExpandStr HKCU "Environment" "Path" "$1"
  Goto done
  append:
  WriteRegExpandStr HKCU "Environment" "Path" "$0;$1"
  done:
  SendMessage ${HWND_BROADCAST} ${WM_SETTINGCHANGE} 0 "STR:Environment" /TIMEOUT=5000
FunctionEnd

Function un.RemoveFromUserPath
  ReadRegStr $0 HKCU "Environment" "Path"
  StrCpy $1 "$INSTDIR\cli"
  StrCpy $3 ";$0;"
  ${UnStrStr} $2 "$3" ";$1;"
  StrCmp $2 "" done
  ${UnStrRep} $0 "$0" ";$1;" ";"
  ${UnStrRep} $0 "$0" ";$1" ""
  ${UnStrRep} $0 "$0" "$1;" ""
  StrCmp $0 "$1" 0 not_only
  StrCpy $0 ""
  not_only:
  StrCmp $0 "" 0 write
  DeleteRegValue HKCU "Environment" "Path"
  Goto done
  write:
  WriteRegExpandStr HKCU "Environment" "Path" "$0"
  done:
  SendMessage ${HWND_BROADCAST} ${WM_SETTINGCHANGE} 0 "STR:Environment" /TIMEOUT=5000
FunctionEnd

VIProductVersion "${VERSION}.0"
VIAddVersionKey "ProductName" "${NAME}"
VIAddVersionKey "FileDescription" "${NAME} installer"
VIAddVersionKey "FileVersion" "${VERSION}"
VIAddVersionKey "ProductVersion" "${VERSION}"
VIAddVersionKey "LegalCopyright" ""

Section "Install"
  SetOutPath "$INSTDIR"
  File /r "${SOURCE}\*.*"
  WriteUninstaller "$INSTDIR\Uninstall.exe"
  CreateShortcut "$SMPROGRAMS\${NAME}.lnk" "$INSTDIR\XTStack.exe"
  CreateShortcut "$DESKTOP\${NAME}.lnk" "$INSTDIR\XTStack.exe"
  WriteRegStr HKCU "${KEY}" "DisplayName" "${NAME}"
  WriteRegStr HKCU "${KEY}" "DisplayVersion" "${VERSION}"
  WriteRegStr HKCU "${KEY}" "DisplayIcon" "$INSTDIR\XTStack.exe"
  WriteRegStr HKCU "${KEY}" "Publisher" "PersieDaCoder"
  WriteRegStr HKCU "${KEY}" "InstallLocation" "$INSTDIR"
  WriteRegStr HKCU "${KEY}" "UninstallString" '"$INSTDIR\Uninstall.exe"'
  WriteRegStr HKCU "${KEY}" "QuietUninstallString" '"$INSTDIR\Uninstall.exe" /S'
  WriteRegDWORD HKCU "${KEY}" "NoModify" 1
  WriteRegDWORD HKCU "${KEY}" "NoRepair" 1
  Call AddToUserPath
SectionEnd

Section "Uninstall"
  Call un.RemoveFromUserPath
  Delete "$SMPROGRAMS\${NAME}.lnk"
  Delete "$DESKTOP\${NAME}.lnk"
  Delete "$INSTDIR\XTStack.exe"
  Delete "$INSTDIR\cli\xtstack.exe"
  RMDir "$INSTDIR\cli"
  Delete "$INSTDIR\README.txt"
  Delete "$INSTDIR\THIRD-PARTY.md"
  RMDir /r "$INSTDIR\fonts"
  RMDir /r "$INSTDIR\licenses"
  Delete "$INSTDIR\Uninstall.exe"
  RMDir "$INSTDIR"
  DeleteRegKey HKCU "${KEY}"
SectionEnd
