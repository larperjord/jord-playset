@echo off
rem Jord's Playset: start the game as an Xbox Series S (smaller memory budgets, for 8-12 GB cards).
powershell -NoProfile -ExecutionPolicy Bypass -File "%~dp0playset\launch.ps1" -SeriesS %*
if errorlevel 1 pause
