@echo off
chcp 65001 >nul
title Сборка UmaWallpaper на Rust
cd /d "%~dp0"

where cargo >nul 2>nul
if errorlevel 1 (
  echo Rust не найден. Установи Rust с https://rustup.rs/ и перезапусти это окно.
  pause
  exit /b 1
)

echo Собираем один EXE для Windows 11...
cargo build --release
if errorlevel 1 goto error

echo.
echo ГОТОВО: target\release\uma_wallpaper.exe
echo Это самостоятельный EXE. Для работы нужен интернет.
pause
exit /b 0

:error
echo.
echo Сборка завершилась с ошибкой.
pause
exit /b 1
