@echo off
rem Jord's Playset: pick the game's unpacked folder (the one with game_scarlett_master.exe); written to game-dir.txt.
powershell -NoProfile -ExecutionPolicy Bypass -File "%~dp0playset\launch.ps1" -Configure
pause
