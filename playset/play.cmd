@echo off
rem Jord's Playset: start the game as an Xbox Series X. Extra arguments go on to launch.ps1 (-Intro keeps the intro video).
powershell -NoProfile -ExecutionPolicy Bypass -File "%~dp0playset\launch.ps1" %*
if errorlevel 1 pause
