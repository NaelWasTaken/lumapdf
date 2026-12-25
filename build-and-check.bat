@echo off
setlocal EnableExtensions
title LumaPDF - Check & Build
cd /d "%~dp0"

echo ==========================================
echo   LumaPDF - Quality Gate ^& Release Build
echo ==========================================
echo.

:: Add default Cargo bin path if installed but not yet in PATH
where cargo >nul 2>&1
if errorlevel 1 (
    if exist "%USERPROFILE%\.cargo\bin\cargo.exe" (
        set "PATH=%USERPROFILE%\.cargo\bin;%PATH%"
    )
)

where cargo >nul 2>&1
if errorlevel 1 (
    echo [INFO] Rust / Cargo belum ditemukan di perangkat ini.
    choice /C YN /M "Pasang Rust sekarang lewat winget"
    if errorlevel 2 (
        echo Dibatalkan. Pasang manual dari https://rustup.rs jika nanti siap.
        goto :end
    )
    where winget >nul 2>&1
    if errorlevel 1 (
        echo [ERROR] winget tidak tersedia. Pasang Rust manual dari https://rustup.rs
        goto :end
    )
    winget install --id Rustlang.Rustup -e
    if errorlevel 1 (
        echo [ERROR] Gagal memasang Rust.
        goto :end
    )
    set "PATH=%USERPROFILE%\.cargo\bin;%PATH%"
    where cargo >nul 2>&1
    if errorlevel 1 (
        echo [INFO] Instalasi selesai. Tutup jendela ini lalu jalankan ulang file ini.
        goto :end
    )
)

echo [1/4] Typecheck (cargo check)...
cargo check --all-targets
if errorlevel 1 (
    echo [FAIL] Typecheck gagal.
    goto :end
)

echo.
echo [2/4] Lint (cargo clippy)...
cargo clippy --all-targets -- -D warnings
if errorlevel 1 (
    echo [FAIL] Clippy menemukan peringatan atau error.
    goto :end
)

echo.
echo [3/4] Test (cargo test)...
cargo test --all-targets
if errorlevel 1 (
    echo [FAIL] Unit test gagal.
    goto :end
)

echo.
echo [4/4] Build release (cargo build --release)...
cargo build --release
if errorlevel 1 (
    echo [FAIL] Release build gagal.
    goto :end
)

echo.
echo ==========================================
echo   SUKSES: target\release\lumapdf.exe siap
echo ==========================================
echo.

if exist "target\release\lumapdf.exe" (
    choice /C YN /M "Jalankan LumaPDF sekarang"
    if not errorlevel 2 (
        start "" "target\release\lumapdf.exe"
    )
)

:end
echo.
pause
endlocal
