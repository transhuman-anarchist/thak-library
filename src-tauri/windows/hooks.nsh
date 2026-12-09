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

; Durante un aggiornamento l'exe sparisce per qualche istante: Explorer mette in cache il foglio
; bianco per il collegamento fissato sulla barra delle applicazioni e non lo rilegge più (09/12/2026).
; A installazione finita si scrive l'icona nel collegamento fissato, se c'è, e si avvisa Explorer.
!macro NSIS_HOOK_POSTINSTALL
  StrCpy $0 "$APPDATA\Microsoft\Internet Explorer\Quick Launch\User Pinned\TaskBar\${PRODUCTNAME}.lnk"
  ${If} ${FileExists} "$0"
    SetOutPath "$INSTDIR"
    CreateShortCut "$0" "$INSTDIR\${MAINBINARYNAME}.exe" "" "$INSTDIR\${MAINBINARYNAME}.exe" 0
    System::Call 'shell32::SHChangeNotify(i 0x2000, i 0x5, w r0, p 0)'
  ${EndIf}
  System::Call 'shell32::SHChangeNotify(i 0x08000000, i 0, p 0, p 0)'
!macroend
