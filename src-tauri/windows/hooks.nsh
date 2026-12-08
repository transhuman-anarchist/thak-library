; Thak Library: hook del disinstallatore NSIS (iterazione 12).
; Prima di togliere i file, l'app pulisce il lato REAPER: blocco THAK-LIBRARY in __startup.lua,
; Scripts\thak-library\, cartella thak-library-ipc e avvio con Windows. Durante un aggiornamento
; (disinstallazione della versione vecchia con /UPDATE) non si tocca nulla.
!macro NSIS_HOOK_PREUNINSTALL
  ${If} $UpdateMode <> 1
    DetailPrint "Thak Library: pulizia del collegamento con REAPER"
    ExecWait '"$INSTDIR\${MAINBINARYNAME}.exe" --cleanup'
  ${EndIf}
!macroend
