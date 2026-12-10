; netscan-Setup: Kommandozeile `netscan` in den PATH des Benutzers eintragen bzw. wieder austragen.
; Das Setup legt netscan.exe neben netscan-gui.exe in $INSTDIR; path.ps1 ändert nur
; HKCU\Environment\Path (keine Adminrechte nötig) und lässt andere Einträge unverändert.

!macro NSIS_HOOK_POSTINSTALL
  nsExec::ExecToLog 'powershell.exe -NoProfile -NonInteractive -ExecutionPolicy Bypass -File "$INSTDIR\path.ps1" add "$INSTDIR"'
  ; Offene Programme (Explorer, neue Terminals) über den geänderten PATH informieren.
  SendMessage 0xFFFF 0x1A 0 "STR:Environment" /TIMEOUT=5000
!macroend

!macro NSIS_HOOK_PREUNINSTALL
  nsExec::ExecToLog 'powershell.exe -NoProfile -NonInteractive -ExecutionPolicy Bypass -File "$INSTDIR\path.ps1" remove "$INSTDIR"'
  SendMessage 0xFFFF 0x1A 0 "STR:Environment" /TIMEOUT=5000
!macroend
