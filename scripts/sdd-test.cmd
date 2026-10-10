@echo off
rem Envoltorio para que los scripts bash de la skill puedan correr cargo sin caer en el
rem `link.exe` de Git: cargo necesita el PATH de Windows, y Git bash se lo estropea. Aquí se
rem reemplaza el PATH por el del sistema, para que cargo encuentre el enlazador de MSVC.
rem El target va fuera del repositorio porque el sandbox no deja escribir en `target/`.
set "CARGO_TARGET_DIR=%TEMP%\jevalon-edit-target"
set "PATH=%SystemRoot%\system32;%SystemRoot%;%SystemRoot%\System32\Wbem;%USERPROFILE%\.cargo\bin"
cd /d "%~dp0.."
cargo %*
