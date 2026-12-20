; MoonBrowser NSIS per-user install & clean uninstall hooks (no admin rights required)

!macro NSIS_HOOK_POSTINSTALL
  ; Register MoonBrowser per-user (HKCU) as a standard web browser for Windows 11 Default Apps
  WriteRegStr HKCU "Software\Classes\MoonBrowserHTML" "" "MoonBrowser HTML Document"
  WriteRegStr HKCU "Software\Classes\MoonBrowserHTML\DefaultIcon" "" "$INSTDIR\moonbrowser.exe,0"
  WriteRegStr HKCU "Software\Classes\MoonBrowserHTML\shell\open\command" "" '"$INSTDIR\moonbrowser.exe" "%1"'

  WriteRegStr HKCU "Software\Clients\StartMenuInternet\MoonBrowser" "" "MoonBrowser"
  WriteRegStr HKCU "Software\Clients\StartMenuInternet\MoonBrowser\DefaultIcon" "" "$INSTDIR\moonbrowser.exe,0"
  WriteRegStr HKCU "Software\Clients\StartMenuInternet\MoonBrowser\shell\open\command" "" '"$INSTDIR\moonbrowser.exe" "%1"'
  WriteRegStr HKCU "Software\Clients\StartMenuInternet\MoonBrowser\Capabilities" "ApplicationName" "MoonBrowser"
  WriteRegStr HKCU "Software\Clients\StartMenuInternet\MoonBrowser\Capabilities" "ApplicationDescription" "Lightweight, private, dark web browser"
  WriteRegStr HKCU "Software\Clients\StartMenuInternet\MoonBrowser\Capabilities" "ApplicationIcon" "$INSTDIR\moonbrowser.exe,0"
  WriteRegStr HKCU "Software\Clients\StartMenuInternet\MoonBrowser\Capabilities\URLAssociations" "http" "MoonBrowserHTML"
  WriteRegStr HKCU "Software\Clients\StartMenuInternet\MoonBrowser\Capabilities\URLAssociations" "https" "MoonBrowserHTML"
  WriteRegStr HKCU "Software\Clients\StartMenuInternet\MoonBrowser\Capabilities\FileAssociations" ".htm" "MoonBrowserHTML"
  WriteRegStr HKCU "Software\Clients\StartMenuInternet\MoonBrowser\Capabilities\FileAssociations" ".html" "MoonBrowserHTML"
  WriteRegStr HKCU "Software\RegisteredApplications" "MoonBrowser" "Software\Clients\StartMenuInternet\MoonBrowser\Capabilities"
  ; Fresh interactive install only: ask about optional Mods (both OFF / No by default)
  IfSilent skip_optional_mods_prompt
  IfFileExists "$LOCALAPPDATA\MoonBrowser\state.json" skip_optional_mods_prompt
    StrCpy $R0 "false"
    StrCpy $R1 "false"
    MessageBox MB_YESNO|MB_ICONQUESTION|MB_DEFBUTTON2 "Optional Mod: Enable Gaming Hub (free games & deals)?$\r$\n$\r$\nOff by default. You can change this anytime in Settings -> Mods." IDNO skip_mod_gaming
      StrCpy $R0 "true"
    skip_mod_gaming:
    MessageBox MB_YESNO|MB_ICONQUESTION|MB_DEFBUTTON2 "Optional Mod: Enable AI Hub (local AI tools & models)?$\r$\n$\r$\nOff by default. You can change this anytime in Settings -> Mods." IDNO skip_mod_ai
      StrCpy $R1 "true"
    skip_mod_ai:
    CreateDirectory "$LOCALAPPDATA\MoonBrowser"
    FileOpen $R2 "$LOCALAPPDATA\MoonBrowser\install-mods.json" w
    FileWrite $R2 '{"gaming":$R0,"ai":$R1,"answered":true}'
    FileClose $R2
  skip_optional_mods_prompt:
!macroend

!macro NSIS_HOOK_PREUNINSTALL
  ; Cleanly stop any running MoonBrowser or bundled Ghost Tor process before uninstalling files
  nsExec::ExecToLog 'taskkill /F /IM moonbrowser.exe /T'
  nsExec::ExecToLog 'taskkill /F /IM tor.exe /T'
!macroend

!macro NSIS_HOOK_POSTUNINSTALL
  ; Remove all per-user default-browser and ProgID registry entries cleanly
  DeleteRegValue HKCU "Software\RegisteredApplications" "MoonBrowser"
  DeleteRegKey HKCU "Software\Clients\StartMenuInternet\MoonBrowser"
  DeleteRegKey HKCU "Software\Classes\MoonBrowserHTML"

  ; On interactive uninstall (not silent upgrade), ask whether to remove user profile & vault data
  IfSilent skip_user_data_prompt
  MessageBox MB_YESNO|MB_ICONQUESTION|MB_DEFBUTTON2 "Also remove your MoonBrowser bookmarks, settings, browsing cache, and local encrypted vault?$\r$\n$\r$\nChoose No if you plan to reinstall MoonBrowser later." IDNO skip_user_data_prompt
    RMDir /r "$LOCALAPPDATA\MoonBrowser"
    RMDir /r "$LOCALAPPDATA\com.moonbrowser.app"
  skip_user_data_prompt:
!macroend
