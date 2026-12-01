@echo off
rem VIctory-Neo tuned for this PC: Ryzen 9 5900X, RTX 3080 10 GB, 80 GB RAM.
rem   Play-MyPC.cmd "D:\MyDump"        start the game from that dump folder
rem   Play-MyPC.cmd                    uses VICTORY_GAME_DIR instead
rem   Play-MyPC.cmd "D:\MyDump" nofg   the same without frame generation
rem Settings chosen in the F1 menu win over these options: if one seems to do
rem nothing, look in F1 or delete %LOCALAPPDATA%\victory\victory-settings.txt.
setlocal EnableExtensions DisableDelayedExpansion
if not "%~1"=="" set "VICTORY_GAME_DIR=%~1"
if not defined VICTORY_GAME_DIR (
  echo Usage: Play-MyPC.cmd "folder of your dump with game_scarlett_master.exe" 1>&2
  exit /b 2
)
if not exist "%VICTORY_GAME_DIR%\game_scarlett_master.exe" (
  echo No game_scarlett_master.exe in "%VICTORY_GAME_DIR%". 1>&2
  exit /b 2
)
rem Saves and caches: VILauncher's (your saves are there), unless set already. The layer's own
rem default (%LOCALAPPDATA%\victory\data) holds another save, one that restarts the intro, which
rem the title stops in while it streams (its crash report about 40 s in).
set "vil=%LOCALAPPDATA%\VILauncher"
if not defined VICTORY_DATA_DIR for /d %%P in ("%vil%\data\brendanbell87_VIctory-Neo\profiles\*") do set "VICTORY_DATA_DIR=%%~fP"
if not defined VICTORY_CACHE_DIR if exist "%vil%\cache\brendanbell87_VIctory-Neo" set "VICTORY_CACHE_DIR=%vil%\cache\brendanbell87_VIctory-Neo"
if defined VICTORY_DATA_DIR echo Saves: %VICTORY_DATA_DIR%
set "runner=%~dp0target\release\victory.exe"
if not exist "%runner%" (
  echo Build it first: cargo build --release --locked -p victory 1>&2
  exit /b 2
)

rem Series S profile (the faster one), DLSS Quality on the RTX 3080.
set "opts=--series-s --dlss quality"
rem Frame generation: RTX 30 cards use AMD FSR 3's (about twice the frames shown).
rem The first start asks to fetch AMD's files (victory get-fsr).
if /i not "%~2"=="nofg" set "opts=%opts% --framegen 2 --fg-type fsr"
rem Even frame pacing: a 5900X has six cores a die.
set "opts=%opts% --smooth"
rem Fewer compares of big copies on the card: +0.6 fps in the author's measurements, picture the same.
set "opts=%opts% --set VICTORY_LAZY_COMPARE_MB=64 --set VICTORY_LAZY_NARROW=1"

"%runner%" play "%VICTORY_GAME_DIR%\game_scarlett_master.exe" %opts%
exit /b %errorlevel%
