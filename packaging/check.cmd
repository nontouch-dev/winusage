@echo off
rem Shipped next to winusage.exe: shows what each provider returns.
rem winusage.exe is a GUI program, so cmd cannot pipe its output: it writes a
rem report file instead, and start /wait waits for it to finish.
chcp 65001 >nul
title WinUsage - ตรวจการดึงข้อมูล
cd /d "%~dp0"
set "REPORT=%TEMP%\winusage-check.txt"
if exist "%REPORT%" del "%REPORT%"
echo WinUsage: กำลังตรวจว่าดึงข้อมูลของ AI แต่ละตัวได้ไหม (อาจใช้เวลาสักครู่)...
echo.
start "" /wait "%~dp0winusage.exe" --once all --report "%REPORT%"
if exist "%REPORT%" (
    type "%REPORT%"
    del "%REPORT%"
) else (
    echo ไม่ได้ผลลัพธ์: winusage.exe อาจถูก Windows หรือ Antivirus บล็อก
)
echo.
echo  - บรรทัดที่มีตัวเลข %% = ดึงข้อมูลได้
echo  - "Not signed in" = เครื่องนี้ไม่ได้ login แอปของ AI ตัวนั้น (ปกติ ถ้าไม่ได้ใช้ตัวนั้น)
echo  - ข้อความอื่น = แคปหน้าจอนี้แนบมาตอนแจ้งปัญหาได้ (ในนี้ไม่มี token หรือรหัสผ่าน)
echo    แจ้งปัญหา: https://github.com/nontouch-dev/winusage/issues
echo.
pause
