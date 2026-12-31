Unicode true
RequestExecutionLevel user
SetCompressor /SOLID lzma

!include "LogicLib.nsh"
!include "MUI2.nsh"
!include "WinVer.nsh"
!include "x64.nsh"
!define MUI_ICON "..\assets\icon.ico"
!define MUI_UNICON "..\assets\icon.ico"

!define APP_NAME "RUSTEX MUSIC"
!define UNINSTALL_KEY "Software\Microsoft\Windows\CurrentVersion\Uninstall\Rustik"
!define SETTINGS_KEY "Software\Rustik"
!ifndef APP_VERSION
    !define APP_VERSION "0.3.0"
!endif
!ifndef APP_BINARY
    !define APP_BINARY "..\dist\RUSTEX MUSIC.exe"
!endif

Var CacheDir

Name "${APP_NAME}"
OutFile "..\dist\RUSTEX-MUSIC-Setup-x64.exe"
InstallDir "$LOCALAPPDATA\Programs\RUSTEX MUSIC"
VIProductVersion "${APP_VERSION}.0"
VIAddVersionKey /LANG=1049 "ProductName" "${APP_NAME}"
VIAddVersionKey /LANG=1049 "FileDescription" "Установщик RUSTEX MUSIC"
VIAddVersionKey /LANG=1049 "FileVersion" "${APP_VERSION}"
VIAddVersionKey /LANG=1049 "ProductVersion" "${APP_VERSION}"
VIAddVersionKey /LANG=1049 "LegalCopyright" ""

!define MUI_ABORTWARNING
!define MUI_FINISHPAGE_RUN "$INSTDIR\RUSTEX MUSIC.exe"
!define MUI_FINISHPAGE_RUN_TEXT "Запустить RUSTEX MUSIC"
!define MUI_FINISHPAGE_RUN_NOTCHECKED
!insertmacro MUI_PAGE_WELCOME

!define MUI_PAGE_HEADER_TEXT "Папка приложения"
!define MUI_PAGE_HEADER_SUBTEXT "Выберите, куда установить RUSTEX MUSIC."
!define MUI_DIRECTORYPAGE_TEXT_TOP "В эту папку мастер установит RUSTEX MUSIC.exe."
!define MUI_DIRECTORYPAGE_TEXT_DESTINATION "Папка приложения"
!insertmacro MUI_PAGE_DIRECTORY

!define MUI_PAGE_HEADER_TEXT "Папка кэша"
!define MUI_PAGE_HEADER_SUBTEXT "Выберите, где хранить кэш обложек."
!define MUI_DIRECTORYPAGE_VARIABLE $CacheDir
!define MUI_DIRECTORYPAGE_TEXT_TOP "RUSTEX MUSIC будет сохранять обложки в подпапку RustikCovers внутри выбранной папки."
!define MUI_DIRECTORYPAGE_TEXT_DESTINATION "Папка кэша"
!define MUI_PAGE_CUSTOMFUNCTION_SHOW ShowCachePage
!insertmacro MUI_PAGE_DIRECTORY

!insertmacro MUI_PAGE_INSTFILES
!insertmacro MUI_PAGE_FINISH
!insertmacro MUI_UNPAGE_CONFIRM
!insertmacro MUI_UNPAGE_INSTFILES
!insertmacro MUI_LANGUAGE "Russian"

Function .onInit
    ${IfNot} ${AtLeastWin10}
    ${OrIfNot} ${IsNativeAMD64}
        MessageBox MB_OK|MB_ICONSTOP "Для RUSTEX MUSIC нужна Windows 10 или 11 x64." /SD IDOK
        SetErrorLevel 1
        Abort
    ${EndIf}

    SetShellVarContext current
    SetRegView 64
    ReadRegStr $0 HKCU "${UNINSTALL_KEY}" "InstallLocation"
    ${If} $0 != ""
        StrCpy $INSTDIR $0
    ${EndIf}
    StrCpy $CacheDir "$LOCALAPPDATA\Rustik\Cache"
    ReadRegStr $0 HKCU "${SETTINGS_KEY}" "CacheDirectory"
    ${If} $0 != ""
        StrCpy $CacheDir $0
    ${EndIf}
FunctionEnd

Function ShowCachePage
    ShowWindow $mui.DirectoryPage.SpaceRequired ${SW_HIDE}
FunctionEnd

Section
    ClearErrors
    CreateDirectory "$CacheDir\RustikCovers"
    GetTempFileName $0 "$CacheDir\RustikCovers"
    ${If} ${Errors}
        MessageBox MB_OK|MB_ICONSTOP "Не удалось записать кэш в $CacheDir. Выберите папку, доступную для записи." /SD IDOK
        SetErrorLevel 1
        Abort
    ${EndIf}
    Delete "$0"

    ClearErrors
    SetOutPath "$INSTDIR"
    SetOverwrite try
    File "/oname=RUSTEX MUSIC.exe" "${APP_BINARY}"
    File "/oname=RUSTEX MUSIC.ico" "..\assets\icon.ico"
    ${If} ${Errors}
        MessageBox MB_OK|MB_ICONSTOP "Не удалось записать файлы. Если RUSTEX MUSIC открыт, закройте его и повторите установку." /SD IDOK
        SetErrorLevel 1
        Abort
    ${EndIf}

    WriteUninstaller "$INSTDIR\Uninstall.exe"
    CreateShortcut "$SMPROGRAMS\${APP_NAME}.lnk" "$INSTDIR\RUSTEX MUSIC.exe" "" "$INSTDIR\RUSTEX MUSIC.ico"
    CreateShortcut "$DESKTOP\${APP_NAME}.lnk" "$INSTDIR\RUSTEX MUSIC.exe" "" "$INSTDIR\RUSTEX MUSIC.ico"
    WriteRegStr HKCU "${UNINSTALL_KEY}" "DisplayName" "${APP_NAME}"
    WriteRegStr HKCU "${UNINSTALL_KEY}" "DisplayVersion" "${APP_VERSION}"
    WriteRegStr HKCU "${UNINSTALL_KEY}" "DisplayIcon" "$INSTDIR\RUSTEX MUSIC.ico"
    WriteRegStr HKCU "${UNINSTALL_KEY}" "InstallLocation" "$INSTDIR"
    WriteRegStr HKCU "${UNINSTALL_KEY}" "UninstallString" '$\"$INSTDIR\Uninstall.exe$\"'
    WriteRegStr HKCU "${UNINSTALL_KEY}" "QuietUninstallString" '$\"$INSTDIR\Uninstall.exe$\" /S'
    WriteRegDWORD HKCU "${UNINSTALL_KEY}" "NoModify" 1
    WriteRegDWORD HKCU "${UNINSTALL_KEY}" "NoRepair" 1
    WriteRegStr HKCU "${SETTINGS_KEY}" "CacheDirectory" "$CacheDir"
    ${If} ${Errors}
        MessageBox MB_OK|MB_ICONSTOP "Не удалось зарегистрировать RUSTEX MUSIC в Windows. Повторите установку." /SD IDOK
        SetErrorLevel 1
        Abort
    ${EndIf}
SectionEnd

Section "Uninstall"
    SetShellVarContext current
    SetRegView 64

    Delete "$INSTDIR\RUSTEX MUSIC.exe"
    ${If} ${FileExists} "$INSTDIR\RUSTEX MUSIC.exe"
        MessageBox MB_OK|MB_ICONSTOP "Закройте RUSTEX MUSIC и повторите удаление." /SD IDOK
        SetErrorLevel 1
        Abort
    ${EndIf}

    ReadRegStr $0 HKCU "${UNINSTALL_KEY}" "InstallLocation"
    ${If} $0 == $INSTDIR
        Delete "$SMPROGRAMS\${APP_NAME}.lnk"
        Delete "$DESKTOP\${APP_NAME}.lnk"
        DeleteRegKey HKCU "${UNINSTALL_KEY}"
        DeleteRegValue HKCU "${SETTINGS_KEY}" "CacheDirectory"
        DeleteRegKey /ifempty HKCU "${SETTINGS_KEY}"
    ${EndIf}
    Delete "$INSTDIR\Uninstall.exe"
    Delete "$INSTDIR\RUSTEX MUSIC.ico"
    RMDir "$INSTDIR"
SectionEnd


