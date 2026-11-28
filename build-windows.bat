@echo off
chcp 65001 >nul
cd /d "%~dp0"
rem ===== Збірка SecondSon Localization Studio для Windows (потрібно один раз встановити: Node.js LTS, Rust (rustup), Visual Studio Build Tools «Desktop development with C++») =====
where node >nul 2>nul || ( echo Не знайдено Node.js - https://nodejs.org & pause & exit /b 1 )
where cargo >nul 2>nul || ( echo Не знайдено Rust - https://rustup.rs & pause & exit /b 1 )
where pnpm >nul 2>nul || call npm install -g pnpm
call pnpm install --frozen-lockfile || ( echo pnpm install не вдався & pause & exit /b 1 )
call pnpm test || ( echo Тести інтерфейсу не пройшли & pause & exit /b 1 )
cargo test --release -p studio-logic -p secondson-core || ( echo Rust-тести не пройшли & pause & exit /b 1 )
call pnpm tauri build || ( echo Збірка не вдалася & pause & exit /b 1 )
echo.
echo Готово:
echo   Інсталятор: src-tauri\target\release\bundle\nsis\  і  ...\msi\
echo   Портативний exe: target\release\secondson-studio.exe
pause
