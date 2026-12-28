!include "MUI2.nsh"

Unicode True
Name "NetPulse"
OutFile "..\dist\NetPulse-Setup.exe"
InstallDir "$LOCALAPPDATA\NetPulse"
InstallDirRegKey HKCU "Software\NetPulse" "InstallDir"
RequestExecutionLevel user
SetCompressor /SOLID lzma

!define APP_NAME "NetPulse"
!define APP_VERSION "0.3.1"
!define APP_PUBLISHER "NetPulse"
!define APP_EXE "NetPulse.exe"
!define UNINSTALL_REG_KEY "Software\Microsoft\Windows\CurrentVersion\Uninstall\NetPulse"

; Modern UI configuration
!define MUI_ABORTWARNING
!define MUI_ICON "..\assets\netpulse.ico"
!define MUI_UNICON "..\assets\netpulse.ico"
!define MUI_FINISHPAGE_RUN "$INSTDIR\${APP_EXE}"
!define MUI_FINISHPAGE_RUN_TEXT "Abrir o NetPulse agora"

; Installer pages
!insertmacro MUI_PAGE_WELCOME
!insertmacro MUI_PAGE_DIRECTORY
!insertmacro MUI_PAGE_INSTFILES
!insertmacro MUI_PAGE_FINISH

; Uninstaller pages
!insertmacro MUI_UNPAGE_CONFIRM
!insertmacro MUI_UNPAGE_INSTFILES

; Language
!insertmacro MUI_LANGUAGE "PortugueseBR"

VIProductVersion "0.3.1.0"
VIAddVersionKey /LANG=${LANG_PORTUGUESEBR} "ProductName" "NetPulse"
VIAddVersionKey /LANG=${LANG_PORTUGUESEBR} "CompanyName" "NetPulse"
VIAddVersionKey /LANG=${LANG_PORTUGUESEBR} "LegalCopyright" "MIT License - NetPulse"
VIAddVersionKey /LANG=${LANG_PORTUGUESEBR} "FileDescription" "Instalador do NetPulse - Gaming Telemetry & DNS Monitor"
VIAddVersionKey /LANG=${LANG_PORTUGUESEBR} "FileVersion" "0.3.1.0"
VIAddVersionKey /LANG=${LANG_PORTUGUESEBR} "ProductVersion" "0.3.1"

Section "NetPulse (obrigatório)" SecMain
    SectionIn RO
    SetOutPath "$INSTDIR"

    File "..\dist\NetPulse.exe"
    File "..\assets\netpulse.ico"

    WriteRegStr HKCU "Software\NetPulse" "InstallDir" "$INSTDIR"

    ; Write uninstaller
    WriteUninstaller "$INSTDIR\Uninstall.exe"

    ; Start Menu shortcuts
    CreateDirectory "$SMPROGRAMS\${APP_NAME}"
    CreateShortcut "$SMPROGRAMS\${APP_NAME}\${APP_NAME}.lnk" "$INSTDIR\${APP_EXE}" "" "$INSTDIR\netpulse.ico" 0
    CreateShortcut "$SMPROGRAMS\${APP_NAME}\Desinstalar ${APP_NAME}.lnk" "$INSTDIR\Uninstall.exe" "" "$INSTDIR\netpulse.ico" 0

    ; Desktop shortcut
    CreateShortcut "$DESKTOP\${APP_NAME}.lnk" "$INSTDIR\${APP_EXE}" "" "$INSTDIR\netpulse.ico" 0

    ; Register in Windows Apps & Features (per-user, no admin required)
    WriteRegStr HKCU "${UNINSTALL_REG_KEY}" "DisplayName" "${APP_NAME} ${APP_VERSION}"
    WriteRegStr HKCU "${UNINSTALL_REG_KEY}" "DisplayVersion" "${APP_VERSION}"
    WriteRegStr HKCU "${UNINSTALL_REG_KEY}" "Publisher" "${APP_PUBLISHER}"
    WriteRegStr HKCU "${UNINSTALL_REG_KEY}" "DisplayIcon" "$INSTDIR\${APP_EXE}"
    WriteRegStr HKCU "${UNINSTALL_REG_KEY}" "UninstallString" "$\"$INSTDIR\Uninstall.exe$\""
    WriteRegDWORD HKCU "${UNINSTALL_REG_KEY}" "NoModify" 1
    WriteRegDWORD HKCU "${UNINSTALL_REG_KEY}" "NoRepair" 1
SectionEnd

Section "Uninstall"
    Delete "$DESKTOP\${APP_NAME}.lnk"
    Delete "$SMPROGRAMS\${APP_NAME}\${APP_NAME}.lnk"
    Delete "$SMPROGRAMS\${APP_NAME}\Desinstalar ${APP_NAME}.lnk"
    RMDir "$SMPROGRAMS\${APP_NAME}"

    Delete "$INSTDIR\${APP_EXE}"
    Delete "$INSTDIR\netpulse.ico"
    Delete "$INSTDIR\Uninstall.exe"
    RMDir "$INSTDIR"

    DeleteRegKey HKCU "${UNINSTALL_REG_KEY}"
    DeleteRegKey HKCU "Software\NetPulse"
SectionEnd
