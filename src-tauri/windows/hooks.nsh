; Fixed protected installation; no shell commands or automatic process termination.
!define MUI_DIRECTORYPAGE_TEXT_TOP "Приложение устанавливается для всех пользователей в защищённую папку Program Files. Это необходимо для безопасных операций с правами администратора."
!include nsDialogs.nsh

!define ZAPRET_OPTIONS_KEY "Software\ZapretGui\Installer"
Var ZapretVideoCheckbox
Var ZapretWarpCheckbox
Var ZapretVideoPassword
Var ZapretOptions
Var ZapretOptionsConfirmed

Page custom ZapretOptionsPage ZapretOptionsLeave

Function ZapretOptionsPage
  Call SkipIfPassive
  ${If} $ZapretOptionsConfirmed != 1
    ReadRegDWORD $ZapretOptions HKLM64 "${ZAPRET_OPTIONS_KEY}" "Options"
  ${EndIf}

  nsDialogs::Create 1018
  Pop $0
  StrCmp $0 error 0 +2
  Abort
  !insertmacro MUI_HEADER_TEXT "Дополнительные возможности" "Выберите опции ZAPRET GUI"

  ${NSD_CreateCheckbox} 0 7u 100% 14u "Разрешить видео в качестве фона"
  Pop $ZapretVideoCheckbox
  IntOp $0 $ZapretOptions & 1
  ${If} $0 = 1
    ${NSD_Check} $ZapretVideoCheckbox
  ${EndIf}
  ${NSD_OnClick} $ZapretVideoCheckbox ZapretVideoToggle

  ${NSD_CreateLabel} 12u 26u 95% 11u "Код для видеофона"
  Pop $0
  ${NSD_CreatePassword} 12u 39u 142u 14u ""
  Pop $ZapretVideoPassword
  ${NSD_Edit_SetTextLimit} $ZapretVideoPassword 64
  ${NSD_GetState} $ZapretVideoCheckbox $0
  EnableWindow $ZapretVideoPassword $0

  ${NSD_CreateCheckbox} 0 65u 100% 14u "Добавить WARP-варианты в список ALT"
  Pop $ZapretWarpCheckbox
  IntOp $0 $ZapretOptions & 2
  ${If} $0 = 2
    ${NSD_Check} $ZapretWarpCheckbox
  ${EndIf}
  nsDialogs::Show
FunctionEnd

Function ZapretVideoToggle
  Pop $0
  ${NSD_GetState} $ZapretVideoCheckbox $0
  EnableWindow $ZapretVideoPassword $0
  ${If} $0 = ${BST_CHECKED}
    ${NSD_SetFocus} $ZapretVideoPassword
  ${Else}
    ${NSD_SetText} $ZapretVideoPassword ""
  ${EndIf}
FunctionEnd

Function ZapretOptionsLeave
  StrCpy $1 0
  ${NSD_GetState} $ZapretVideoCheckbox $0
  ${If} $0 = ${BST_CHECKED}
    ${NSD_GetText} $ZapretVideoPassword $0
    Push $0
    StrCpy $0 ""
    Call ZapretCheckVideoCode
    Pop $0
    StrCmp $0 32 code_valid
    MessageBox MB_OK|MB_ICONEXCLAMATION "Введите правильный код для видеофона или снимите галочку."
    ${NSD_SetFocus} $ZapretVideoPassword
    Abort
code_valid:
    StrCpy $0 ""
    StrCpy $1 1
  ${EndIf}
  ${NSD_GetState} $ZapretWarpCheckbox $0
  ${If} $0 = ${BST_CHECKED}
    IntOp $1 $1 | 2
  ${EndIf}
  StrCpy $ZapretOptions $1
  StrCpy $ZapretOptionsConfirmed 1
FunctionEnd

; Compare the SHA-256 of the UTF-16LE input against the stored digest.
Function ZapretCheckVideoCode
  Pop $R0
  StrLen $R1 $R0
  IntOp $R1 $R1 * 2
  StrCpy $R6 0
  System::Call 'bcrypt::BCryptOpenAlgorithmProvider(*p.R2, w "SHA256", p 0, i 0)i.R3'
  ${If} $R3 = 0
    System::Alloc 32
    Pop $R4
    System::Call '*(i 0x36ea8e25, i 0x4b497ced, i 0x783ed41e, i 0x4c9e2609, i 0x36c985c3, i 0xc19aaf88, i 0x3afdf698, i 0xbf608260)p.R5'
    ${If} $R4 != 0
    ${AndIf} $R5 != 0
      System::Call 'bcrypt::BCryptHash(p R2, p 0, i 0, w R0, i R1, p R4, i 32)i.R3'
      ${If} $R3 = 0
        System::Call 'ntdll::RtlCompareMemory(p R4, p R5, p 32)p.R6'
      ${EndIf}
    ${EndIf}
    System::Free $R5
    System::Free $R4
    System::Call 'bcrypt::BCryptCloseAlgorithmProvider(p R2, i 0)'
  ${EndIf}
  StrCpy $R0 ""
  Push $R6
FunctionEnd

Function .onVerifyInstDir
  StrCmp $INSTDIR "$PROGRAMFILES64\ZAPRET GUI" valid
  Abort
valid:
FunctionEnd

!macro ZAPRET_REQUIRE_FIXED_PATH
  ${If} $INSTDIR != "$PROGRAMFILES64\ZAPRET GUI"
    MessageBox MB_OK|MB_ICONSTOP "Установка разрешена только в $PROGRAMFILES64\ZAPRET GUI. Повторите установку с папкой по умолчанию."
    Abort
  ${EndIf}
!macroend

!macro ZAPRET_REQUIRE_CLOSED
  !insertmacro RestartManager_StartSession $R0
  ${If} $R0 == ""
    MessageBox MB_OK|MB_ICONSTOP "Не удалось проверить работающие приложения. Закройте ZAPRET GUI и повторите действие."
    Abort
  ${EndIf}
  !insertmacro RestartManager_RegisterFile $R0 "$INSTDIR\${MAINBINARYNAME}.exe"
  ${If} $0 != 0
    !insertmacro RestartManager_EndSession $R0
    MessageBox MB_OK|MB_ICONSTOP "Не удалось проверить файл приложения. Повторите действие после перезапуска Windows."
    Abort
  ${EndIf}
  System::Call 'RSTRTMGR::RmGetList(i R0, *i .r1, *i 0, p 0, *i .r3)i.r0'
  !insertmacro RestartManager_EndSession $R0
  ${If} $0 != 0
    MessageBox MB_OK|MB_ICONSTOP "Файл ZAPRET GUI используется или недоступен для проверки. Завершите обновление, затем закройте приложение и повторите действие."
    Abort
  ${EndIf}
!macroend

!macro NSIS_HOOK_PREINSTALL
  !insertmacro ZAPRET_REQUIRE_FIXED_PATH
  !insertmacro ZAPRET_REQUIRE_CLOSED
!macroend

!macro NSIS_HOOK_POSTINSTALL
  ClearErrors
  ExecWait '"$INSTDIR\${MAINBINARYNAME}.exe" --prepare-engine-storage' $0
  ${If} ${Errors}
  ${OrIf} $0 != 0
    MessageBox MB_OK|MB_ICONSTOP "Не удалось подготовить защищённую папку движка. Установка не завершена. Проверьте сообщение приложения и повторите установку."
    Abort
  ${EndIf}
  ; A silent or passive reinstall keeps the previous choices.
  ${If} $ZapretOptionsConfirmed = 1
    ClearErrors
    WriteRegDWORD HKLM64 "${ZAPRET_OPTIONS_KEY}" "Options" $ZapretOptions
    ${If} ${Errors}
      MessageBox MB_OK|MB_ICONSTOP "Не удалось записать дополнительные параметры установки."
      Abort
    ${EndIf}
  ${EndIf}
!macroend

!macro NSIS_HOOK_POSTUNINSTALL
  DeleteRegValue HKLM64 "${ZAPRET_OPTIONS_KEY}" "Options"
  DeleteRegKey /ifempty HKLM64 "${ZAPRET_OPTIONS_KEY}"
!macroend

!macro NSIS_HOOK_PREUNINSTALL
  !insertmacro ZAPRET_REQUIRE_FIXED_PATH
  !insertmacro ZAPRET_REQUIRE_CLOSED
  StrCpy $0 0
  System::Call 'advapi32::OpenSCManagerW(p 0, p 0, i 1)p.r0'
  ${If} $0 == 0
    MessageBox MB_OK|MB_ICONSTOP "Не удалось проверить службу zapret. Удаление отменено; проверьте права администратора."
    Abort
  ${EndIf}
  StrCpy $R0 $0
  StrCpy $1 0
  ; Capture the API error inside this System::Call. A second System::Call may
  ; change the thread's last error before GetLastError can read OpenServiceW's.
  System::Call 'advapi32::OpenServiceW(p R0, w "zapret", i 4)p.r1 ?e'
  Pop $2
  System::Call 'advapi32::CloseServiceHandle(p R0)'
  ${If} $1 != 0
    System::Call 'advapi32::CloseServiceHandle(p r1)'
    MessageBox MB_OK|MB_ICONSTOP "Служба zapret установлена. Откройте в ZAPRET GUI официальный service.bat и выберите Remove Services. Затем закройте приложение и повторите удаление. Движок и личные данные будут сохранены."
    Abort
  ${ElseIf} $2 != 1060
    MessageBox MB_OK|MB_ICONSTOP "Состояние службы zapret неизвестно (код Windows $2). Удаление отменено; проверьте службу средствами Windows."
    Abort
  ${EndIf}
!macroend
