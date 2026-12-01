# ความพร้อมก่อนขึ้น Microsoft Store และ WinGet

ตรวจเมื่อ 2026-11-30 จากโค้ดในโปรเจกต์นี้ (เวอร์ชัน `0.1.0`, `winusage.exe` ประมาณ 5 MB)

> **ตัดสินใจแล้ว (2026-11-30): ลงเฉพาะ WinGet** ส่วน Microsoft Store ด้านล่างเก็บไว้เป็นข้อมูลเผื่อเปลี่ยนใจ

สรุปสั้น: **WinGet ทำได้เร็วกว่า** (portable exe บน GitHub Releases) แต่ควรแก้ข้อ 1–3 ก่อน
**Microsoft Store ยังไม่พร้อม** เพราะต้องเปลี่ยนชื่อและไอคอน, ต้องมี privacy policy และต้องแก้ Start with Windows สำหรับ MSIX

---

## ต้องแก้ก่อนเผยแพร่ (ทั้งสองช่องทาง)

### 1. ~~ชื่อ "OpenUsage" ชนกับแอปที่มีอยู่แล้ว~~ (แก้แล้ว 2026-11-30: เปลี่ยนเป็น **WinUsage**)
OpenUsage ชนกับแอปติดตาม usage ของ AI ที่มีอยู่แล้ว (openusage.ai, `robinebers/openusage`)
ซึ่งกำลังจะมีเวอร์ชัน Windows จึงเปลี่ยนชื่อทั้งโปรเจกต์เป็น WinUsage (`winusage.exe`, `%APPDATA%\WinUsage`)
ตอนเลือกชื่อ WinUsage ยังไม่มีใน WinGet และบน GitHub มีแค่ repo เปล่า 1 อัน
build ใหม่ย้าย settings และ Start with Windows จากชื่อ OpenUsage และ ClaudeTaskbarUsage ให้เอง
ข้อควรรู้: แนวทางเครื่องหมายการค้าของ Microsoft ไม่ให้ใช้เครื่องหมายของ Microsoft ในชื่อแอป
และไม่ได้พูดถึงคำว่า "Win" ไว้ชัด แอปใน WinGet ใช้ Win นำหน้ากันทั่วไป จึงถือว่าเสี่ยงต่ำ

### 2. ~~ไอคอนแอปคือโลโก้ของ Anthropic~~ (แก้แล้ว 2026-11-30)
เปลี่ยนเป็นไอคอนขาวดำของแอปเองตามธีม taskbar: `assets/icon/app-dark.svg` (พื้นขาว แถบดำ บน taskbar มืด)
และ `assets/icon/app-light.svg` (พื้นดำ แถบขาว บน taskbar สว่าง) ใช้กับ exe (แบบสว่าง), tray (สลับตามธีม) และหน้าต่างตั้งค่า
ลบ `claude-icon.webp` ออกจากโปรเจกต์แล้ว แบบอื่นที่เลือกได้อยู่ใน `assets/icon/variants/`
(โลโก้ของแต่ละ AI ที่ใช้ระบุว่าเป็นบริการไหนใน widget ยังใช้ได้ แต่ดูข้อ 6)
สำหรับ Store ต้องเตรียมไอคอนขนาดที่ Partner Center/MSIX ต้องการเพิ่ม เช่น 44, 50, 150, 300 px
ทำได้จาก SVG เดียวกัน

### 3. ~~ไฟล์สัญญาอนุญาต~~ (แก้แล้ว 2026-11-30)
- มี `LICENSE` (MIT, nontouch-dev) แล้ว WinGet manifest ใส่ `License: MIT`
- `THIRD_PARTY.md` มีรายชื่อ crate ทั้ง 165 ตัวที่อยู่ใน exe พร้อมสัญญาอนุญาต (ทั้งหมดเป็นแบบ permissive)
  และ `package.ps1` ใส่ `LICENSE.txt` กับ `THIRD_PARTY.md` ลงใน zip ด้วย
- ก่อนปล่อยจริง ควรใส่ข้อความสัญญาอนุญาตฉบับเต็มของแต่ละ crate ด้วย (`cargo about generate`)

---

## Microsoft Store

### เลือกรูปแบบการส่ง
| | MSIX (แนะนำ) | EXE/MSI |
|---|---|---|
| Code signing | Store เซ็นให้ | ต้องเซ็นเองด้วย certificate จาก CA ที่ Microsoft เชื่อถือ (self-signed ใช้ไม่ได้) |
| โฮสต์ไฟล์ | อัปโหลดเข้า Partner Center | ต้องโฮสต์เองที่ HTTPS URL และห้ามเปลี่ยนไฟล์หลังส่ง |
| ติดตั้ง | Store จัดการ | ต้องรองรับ silent install |

MSIX ถูกกว่าและง่ายกว่าเพราะไม่ต้องซื้อ certificate แต่ต้องแก้โค้ดตามด้านล่าง

### ต้องแก้ถ้าส่งเป็น MSIX
- **Start with Windows ใช้ไม่ได้ใน MSIX** แอป packaged ที่เขียน `HKCU\...\Run` จะถูก virtualize
  และ Windows ไม่อ่าน entry นั้นตอนล็อกอิน ต้องประกาศ `windows.startupTask` ใน manifest
  และใช้ StartupTask API ส่วน build ที่ไม่ใช่ MSIX (WinGet) ยังใช้ Run key ได้เหมือนเดิม
  ให้ตรวจตอนรันว่าเป็น packaged app หรือไม่ (`GetCurrentPackageFullName`) แล้วเลือกวิธีให้ตรง
  (`src/system.rs`)
- ต้องใช้ capability `runFullTrust` เพราะแอปฝังหน้าต่างเข้า taskbar, อ่านไฟล์ของแอปอื่น
  และเรียก CLI
- `%APPDATA%\WinUsage` จะถูก virtualize ไปไว้ใน package (ใช้งานได้ปกติ และถูกลบเมื่อถอนแอป)
  แต่หน้าตั้งค่ากับ widget ต้องอยู่ package เดียวกัน ซึ่งตอนนี้ก็เป็นอยู่แล้วเพราะใช้ exe ตัวเดียว

### ความเสี่ยงตอนตรวจ (certification)
- **แอปอ่าน credential ของแอปอื่น** (ไฟล์ token ของ Claude/Codex/Grok, Windows Credential Manager ของ
  GitHub CLI/Copilot/Antigravity และถอดรหัส token ของ Cursor ด้วย DPAPI) แล้วส่งไปที่ API ของบริการนั้นๆ
  ตาม Store policy เรื่องข้อมูลส่วนบุคคล ต้องมี **privacy policy URL** และต้องอธิบายชัดใน listing
  ข้อดีคือ provider อื่นปิดไว้เป็นค่าเริ่มต้นอยู่แล้ว ผู้ใช้ต้องเปิดเอง
  (ควรพิจารณาให้ Claude ปิดไว้ก่อนด้วย แล้วถามตอนเปิดแอปครั้งแรก)
- **ฝังหน้าต่างเข้า taskbar ของ Explorer (`SetParent`)** เป็นเทคนิคที่ไม่มีเอกสารรองรับ ผู้ตรวจอาจมองว่า
  เป็นการแก้ไข UI ของระบบ และอาจพังได้เมื่อ Windows อัปเดต
- **โลโก้ของบริษัทอื่น** (Anthropic, OpenAI, Google, GitHub, xAI, Cursor) ใน widget และ screenshot
  เป็นการใช้เพื่อระบุบริการ ควรใส่ข้อความว่าแอปไม่ได้เกี่ยวข้องกับบริษัทเหล่านั้นใน listing
  และหน้าตั้งค่า และเตรียมเปลี่ยนเป็นไอคอนกลางๆ ถ้าโดนปฏิเสธ
- **`claude -p .`** ที่ใช้ refresh token เป็นการส่ง prompt จริงไป 1 ครั้งและกินโควตาของผู้ใช้
  ควรบอกผู้ใช้ไว้ หรือทำเป็นตัวเลือก

### ควรทำ
- **Accessibility:** เปิด feature `accesskit` ของ eframe แล้วใน 0.1.1 ปุ่มที่วาดเอง (`flat_button`, `toggle_pair`,
  ปุ่ม Update ในแถบ, ย่อ/ปิด, ลิงก์ GitHub) มีชื่อและสถานะ (On/Off) ให้ screen reader แล้ว มี test เช็กผ่าน accesskit
  แต่ยังไม่ได้ลองกับ screen reader จริง (Narrator/NVDA)
- รันชุดตรวจ Windows App Certification Kit (WACK) กับ package
- เตรียม listing: คำอธิบาย (EN/TH), screenshot, privacy policy URL, support URL/อีเมล,
  แบบสอบถามจัดเรตอายุ (IARC), หมวด Developer tools หรือ Productivity

---

## WinGet

### รูปแบบที่แนะนำ: portable
- ตั้งเวอร์ชันใน `Cargo.toml` แล้ว build release
- อัปโหลด `winusage.exe` (หรือ zip ที่มี exe อยู่ชั้นบนสุด) ขึ้น GitHub Releases แบบ URL ตามเวอร์ชัน
- สร้าง manifest ด้วย `wingetcreate new <URL>` แล้วส่ง PR ไปที่ `microsoft/winget-pkgs`
  - `InstallerType: portable` (หรือ `zip` + `NestedInstallerType: portable`)
  - `PackageIdentifier` เช่น `<Publisher>.<AppName>`, `License`, `ShortDescription`, `Tags`

### ข้อควรรู้
- **Code signing ไม่บังคับ** แต่ exe ที่ไม่ได้เซ็นมักโดน SmartScreen เตือนและบางครั้งโดน Defender
  จับผิดพลาดตอน winget-pkgs ตรวจ แนะนำให้เซ็นถ้าทำได้ (Azure Artifact Signing รับบุคคลเฉพาะในสหรัฐฯ
  และแคนาดา ณ 2026-11 คนไทยต้องซื้อ certificate จาก CA เอง)
- **ตอนถอนแอป** winget จะลบ exe แต่ไม่ลบ `%APPDATA%\WinUsage` และ Run key
  (แก้แล้วใน 0.1.1: `winusage --cleanup` ลบทั้งสองอย่าง และมีวิธีเขียนไว้ใน README)
- **zip ตั้งแต่ 0.1.1 ไม่มีโฟลเดอร์เวอร์ชัน** manifest ของ 0.1.1 ขึ้นไปต้องใช้
  `RelativeFilePath: winusage.exe` (0.1.0 ใช้ `WinUsage-0.1.0\winusage.exe`)
- หน้าตั้งค่าเปิดด้วย `current_exe() --settings` ใช้ได้กับ alias ของ portable ตามปกติ

---

## สิ่งที่พร้อมแล้ว
- exe ไฟล์เดียว ไม่ต้องติดตั้ง runtime เพิ่ม (CRT ฝังมาในไฟล์)
- มีข้อมูลเวอร์ชันใน exe (`FileDescription`/`ProductName` = WinUsage, เวอร์ชันมาจาก Cargo)
- เปิดได้ทีละตัว (mutex), ปิดแล้วลบไอคอนใน tray เรียบร้อย
- ไม่มี telemetry และไม่มี server ของตัวเอง ติดต่อเฉพาะ endpoint ของแต่ละบริการ
  (เอาไปเขียน privacy policy ได้เลย):
  `api.anthropic.com`, `chatgpt.com`, `api.github.com`, `cli-chat-proxy.grok.com`, `opencode.ai`,
  `api2.cursor.sh`, `cursor.com`, `cloudcode-pa.googleapis.com`, `daily-cloudcode-pa.googleapis.com`
  และ `api.github.com/repos/<owner>/<repo>/releases/latest` วันละครั้งสำหรับเช็กเวอร์ชันใหม่
  (เฉพาะเมื่อตั้ง `repository` ใน `Cargo.toml` และผู้ใช้ไม่ได้ปิด Check for Updates)
  และสำหรับเครื่องที่ติดตั้งผ่าน WinGet:
  `api.github.com/repos/microsoft/winget-pkgs/contents/manifests/n/nontouch-dev/WinUsage/<version>`
  ไม่เกินชั่วโมงละครั้ง เฉพาะช่วงที่มี release ใหม่แต่ยังไม่เข้า winget-pkgs
- **ปุ่ม Update ของเครื่องที่ติดตั้งผ่าน WinGet (0.1.1)** รัน `winget upgrade` ในหน้าต่าง console
  หลังผู้ใช้กดเอง ต้องแจ้งเรื่องนี้ใน PR ของ winget-pkgs ด้วย เพราะ PR ของ 0.1.0 เขียนไว้ว่า
  "never downloads or runs anything itself"
- **ตัวเช็กอัปเดตกับ Store:** ถ้าส่งเป็น MSIX, Store จะอัปเดตแอปให้เอง ควรซ่อน banner และเมนู
  "Update to…" เมื่อรันเป็น packaged app (`GetCurrentPackageFullName`) ส่วน EXE/MSI ใน Store
  และ WinGet ใช้ตัวเช็กนี้ได้ตามเดิม
- ไม่เคยเขียนทับ credential ของแอปอื่น (อ่านอย่างเดียว)
- ย้าย settings และ Start with Windows จากชื่อเดิมให้อัตโนมัติ

## ลำดับที่แนะนำ
1. ~~เลือกชื่อใหม่ (ข้อ 1)~~ เปลี่ยนเป็น WinUsage แล้ว
2. ~~`LICENSE`, third-party notices~~ (แก้แล้ว), ~~เปิด `accesskit`~~ (0.1.1)
3. เขียน privacy policy และหน้า support
4. ปล่อยบน GitHub Releases + WinGet ก่อน
5. ทำ MSIX (StartupTask, `runFullTrust`) แล้วส่ง Store

## แหล่งอ้างอิง
- [Microsoft Learn: Create an app submission (MSI/EXE)](https://learn.microsoft.com/en-us/windows/apps/publish/publish-your-app/msi/create-app-submission)
- [Microsoft Learn: Submit your app FAQ](https://learn.microsoft.com/windows/apps/publish/faq/submit-your-app)
- [Microsoft Learn: Code signing options](https://learn.microsoft.com/windows/apps/package-and-deploy/code-signing-options)
- [Advanced Installer: Startup programs in MSIX](https://www.advancedinstaller.com/startup-programs-msix.html)
- [dev.to: Shipping a WPF side project to WinGet and the Microsoft Store (autostart bug)](https://dev.to/phantasmat2018/shipping-a-wpf-side-project-to-winget-and-the-microsoft-store-and-the-autostart-bug-that-only-2oap)
- [WinGet 1.4 release notes (zip support)](https://devblogs.microsoft.com/commandline/windows-package-manager-1-4/)
- [OpenUsage (macOS) README](https://raw.githubusercontent.com/robinebers/openusage/main/README.md)
