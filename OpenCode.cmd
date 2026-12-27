@echo off
setlocal
cd /d "%~dp0packages\desktop" || exit /b 1
set "out=target\dev-fast"
set "app=%out%\opencode-desktop.exe"
set "service=target\desktop-service\node_modules\@opencode\cli-windows-x64\bin\opencode.exe"
if /i "%~1"=="build" goto build
if exist "%app%" if exist "%out%\opencode-cli.exe" if exist "%out%\opencode-cli-dev.exe" goto launch
:build
set "CARGO_TARGET_DIR=%CD%\target"
cargo build --locked -j 1 -p opencode-desktop --profile dev-fast --no-default-features || goto failed
for /f "tokens=*" %%v in ('node -p "require('../cli/package.json').version"') do set "backend=%%v"
if not defined backend goto failed
call npm install --prefix target/desktop-service --ignore-scripts --no-audit --no-fund --no-save @opencode/cli-windows-x64@%backend% || goto failed
copy /y "%service%" "%out%\opencode-cli.exe" >nul || goto failed
copy /y "%service%" "%out%\opencode-cli-dev.exe" >nul || goto failed
if /i "%~1"=="build" exit /b 0
:launch
start "" "%app%" --live
exit /b %errorlevel%
:failed
echo OpenCode Desktop build failed. Check the error above.
pause
exit /b 1
