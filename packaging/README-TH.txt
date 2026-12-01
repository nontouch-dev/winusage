WinUsage {version} - แสดงโควตาการใช้งาน AI บน Taskbar ของ Windows
เว็บไซต์และเวอร์ชันล่าสุด: https://github.com/nontouch-dev/winusage

ในโฟลเดอร์นี้
  winusage.exe     ตัวโปรแกรม (ไฟล์เดียว ไม่ต้องติดตั้ง)
  check.cmd        ตรวจว่าดึงข้อมูลของ AI แต่ละตัวได้ไหม
  README-TH.txt    ไฟล์นี้
  LICENSE.txt      สัญญาอนุญาต (MIT)
  THIRD_PARTY.md   รายชื่อโค้ดและไลบรารีของคนอื่นที่ใช้ พร้อมสัญญาอนุญาต


1) ก่อนเปิดครั้งแรก
   - แตก zip ไว้ในโฟลเดอร์ที่จะเก็บถาวร เช่น Documents\WinUsage
     (อย่ารันจากใน zip โดยตรง)
   - คลิกขวา winusage.exe > Properties > ถ้ามีช่อง Unblock ให้ติ๊ก > OK
   - ถ้าขึ้นหน้าจอสีน้ำเงิน "Windows protected your PC" ให้กด More info > Run anyway
     เพราะโปรแกรมยังไม่ได้เซ็นรับรอง
   - ถ้าเครื่องเปิด Smart App Control ไว้ Windows จะบล็อกโปรแกรมนี้โดยไม่มีปุ่มให้กดผ่าน
     อย่าปิด Smart App Control เพื่อโปรแกรมนี้ (ปิดแล้วเปิดกลับไม่ได้ถ้าไม่ล้างเครื่อง)
     ให้รอรุ่นที่เซ็นรับรองแล้วแทน
   - ถ้าเคยใช้รุ่นที่ชื่อ OpenUsage: คลิกขวาที่ไอคอนตัวเก่า > Exit ก่อน แล้วค่อยเปิด winusage.exe
     การตั้งค่าและ Start with Windows จะย้ายมาเอง จากนั้นลบ openusage.exe
     และโฟลเดอร์ %APPDATA%\OpenUsage ทิ้งได้


2) ตรวจว่าดึงข้อมูลได้ไหม (ยังไม่ต้องเปิดตัวโปรแกรม)
   ดับเบิลคลิก check.cmd จะขึ้นหนึ่งบรรทัดต่อ AI หนึ่งตัว เช่น

     Claude Code: 5h 53% (resets in 3h 35m), 7d 25% (resets in 2d 8h)
     Codex: Not signed in to Codex (NoCredentials)

   ถ้าดึงไม่ได้และอยากให้ช่วยดู แคปหน้าจอนี้แนบมาตอนแจ้งปัญหาได้ (ดูข้อ 9)
   ในนั้นมีแค่เปอร์เซ็นต์ ไม่มี token หรือรหัสผ่าน


3) ใช้งาน
   - ดับเบิลคลิก winusage.exe จะขึ้นที่ฝั่งซ้ายของ Taskbar
     ค่าเริ่มต้นแสดงแค่ Claude
   - ไอคอนโปรแกรมอยู่ในถาด ^ ข้างนาฬิกา ลากออกมาวางบน Taskbar ได้
   - คลิกซ้ายที่ไอคอน = หน้า Settings (เปิด/ปิด AI แต่ละตัว, สี, ภาษา, ขนาด)
   - คลิกขวาที่ไอคอนหรือที่ widget = เมนู (Refresh now, เลือกจอ, Start with Windows, Exit)
   - เอาเมาส์ชี้ที่ AI แต่ละตัวบน widget = การ์ดแสดงตัวเลขละเอียดและเวลารีเซ็ต
   - ถ้าอยากให้เปิดเองตอนเปิดเครื่อง ติ๊ก Start with Windows ในเมนูหรือหน้า Settings


4) AI แต่ละตัวต้องมีอะไรในเครื่อง
   โปรแกรมอ่าน login ที่แอปของ AI ตัวนั้นเก็บไว้ในเครื่องอยู่แล้ว ไม่ต้องกรอกอะไรเพิ่ม

   Claude       ติดตั้ง Claude Code (CLI) และ login แล้ว
                ใช้แค่ Claude บนเว็บหรือแอป desktop จะดึงไม่ได้
   Codex        ติดตั้ง Codex CLI และ login แล้ว
   Copilot      login GitHub CLI (gh auth login) หรือ Copilot CLI แล้ว
                login แค่ใน VS Code จะดึงไม่ได้
   Cursor       แอป Cursor login แล้ว
   Grok         ติดตั้ง Grok CLI และ login แล้ว
   Antigravity  แอป Antigravity login แล้ว
                ถ้าขึ้นว่า login หมดอายุ ให้เปิด Antigravity สักครั้ง
   OpenCode Go  ต้องเป็นแพ็กเสียเงิน และต้องตั้ง cookie เอง (ข้ามได้)


5) ความเป็นส่วนตัว
   - โปรแกรมอ่าน token ในเครื่องคุณ แล้วส่งไปที่เซิร์ฟเวอร์ทางการของ AI แต่ละเจ้าเท่านั้น
     (เช่น api.anthropic.com, api.github.com) ไม่ส่งไปที่อื่น
     และไม่แก้ไขไฟล์ login ของแอปอื่น
   - Claude: ถ้า login หมดอายุ โปรแกรมจะสั่ง  claude -p .  หนึ่งครั้งเพื่อต่ออายุ
     (ใช้โควตาน้อยมาก)
   - โปรแกรมจะถาม GitHub วันละครั้งว่ามีเวอร์ชันใหม่ไหม
     (ไม่ส่งข้อมูลการใช้งานหรือ login ไปด้วย) ปิดได้ที่ Settings > Check for Updates
     ถ้ามีเวอร์ชันใหม่จะแจ้งเตือนหนึ่งครั้ง และกด Update แล้วจะเปิดหน้าดาวน์โหลดในเบราว์เซอร์
     (ถ้าติดตั้งผ่าน WinGet จะถาม microsoft/winget-pkgs บน GitHub ไม่เกินชั่วโมงละครั้งด้วย
     จนกว่าเวอร์ชันใหม่จะเข้า WinGet และกด Update จะรัน winget upgrade ให้)
   - Antivirus อาจเตือน เพราะโปรแกรมไม่ได้เซ็นและอ่านข้อมูล login ของแอปอื่น
   - การตั้งค่าเก็บที่ %APPDATA%\WinUsage


6) ข้อจำกัดที่รู้แล้ว
   - โปรแกรมยังไม่ได้เซ็นรับรอง (ดูข้อ 1)
   - ทดสอบบน Windows 11 เท่านั้น ยังไม่เคยลองบน Windows 10
   - Taskbar ต้องเป็นแนวนอน (ด้านล่างหรือด้านบน)
   - ถ้าที่บน Taskbar ไม่พอ widget จะย่อตัวเอง ถ้ายังไม่พอจะซ่อน
     แต่ยังดูตัวเลขได้โดยชี้เมาส์ที่ไอคอนในถาด


7) อัปเดตเป็นเวอร์ชันใหม่
   เมื่อมีเวอร์ชันใหม่ โปรแกรมจะแจ้งเตือน กด Update แล้วดาวน์โหลด zip ใหม่
   คลิกขวาที่ไอคอน > Exit แล้วเอา winusage.exe ตัวใหม่วางทับตัวเดิมในโฟลเดอร์นี้
   การตั้งค่าและ Start with Windows ยังอยู่ครบ
   (ถ้าติดตั้งผ่าน WinGet กด Update แล้วโปรแกรมจะรัน winget upgrade ให้เอง)


8) เลิกใช้
   เปิด PowerShell ในโฟลเดอร์นี้แล้วพิมพ์ .\winusage.exe --cleanup
   (ปิดโปรแกรม ลบ Start with Windows และโฟลเดอร์ %APPDATA%\WinUsage ให้)
   รอจนขึ้น "Removed ..." หรือ "Nothing to remove." แล้วค่อยลบโฟลเดอร์นี้
   ถ้าติดตั้งผ่าน WinGet ให้พิมพ์ winusage --cleanup รอข้อความเดียวกัน
   แล้วค่อยพิมพ์ winget uninstall nontouch-dev.WinUsage


9) แจ้งปัญหาหรือเสนอไอเดีย
   https://github.com/nontouch-dev/winusage/issues
