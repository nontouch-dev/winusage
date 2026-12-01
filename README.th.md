<div align="center">

<img src="./.github/images/logo.webp" alt="โลโก้ WinUsage" width="140" height="140">

# WinUsage

**รู้โควตา AI ที่ใช้เขียนโค้ดได้ตลอดเวลา ตรงนั้นเลย บน Taskbar ของ Windows**

ไม่ต้องเปิดเว็บไปเช็กอีกแล้วว่า Claude, Codex หรือ Copilot เหลือโควตาอีกเท่าไร
WinUsage วางโควตาทุกตัวไว้ข้างปุ่ม Start ให้คุณเขียนโค้ดต่อได้ยาวๆ โดยไม่โดนตัดกลางทางแบบไม่ทันตั้งตัว

[![Release][release_image]][release_url]
[![WinGet][winget_image]][winget_url]
[![OS][os_image]][release_url]
[![CPU][cpu_image]][release_url]
[![Language][language_image]][repo_url]
[![License][license_image]][license_url]

[English](README.md) | **ภาษาไทย**

<br>

<img src="./.github/images/widget.gif" width="100%" alt="WinUsage บน taskbar: แถบโควตาของ Claude Code, Codex, Antigravity และ Copilot ค่อยๆ เพิ่มขึ้นตามการใช้งาน">

<sub>ข้อมูลตัวอย่าง วางได้สูงสุด 7 AI เรียงกัน แต่ละตัวมีสีของตัวเอง</sub>

</div>

---

## ✨ ทำไมถึงจะติดใจ

- **👀 เห็นตลอด** ใช้ไปกี่เปอร์เซ็นต์ และอีกนานแค่ไหนจะรีเซ็ต แค่เหลือบมองก็รู้ ทั้งวัน
- **🧩 เหมือนเป็นส่วนหนึ่งของ Windows** อยู่ *ใน* taskbar จริงๆ ไม่ลอยทับหน้าต่างไหน และซ่อนไปพร้อม taskbar เมื่อตั้งให้ซ่อนอัตโนมัติ
- **🤖 รวมทุก AI ไว้ที่เดียว** Claude Code, Codex, GitHub Copilot, Cursor, Grok, Antigravity และ OpenCode Go เรียงกันให้ดูพร้อมกัน
- **🖱️ ชี้เมาส์ ดูรายละเอียดได้ทันที** ชี้ที่ AI ตัวไหนก็เห็นเปอร์เซ็นต์ละเอียด เวลารีเซ็ต และอัปเดตล่าสุดเมื่อไร
- **📏 ไม่เกะกะ** ที่บน taskbar ไม่พอ? ย่อตัวเองทีละขั้น และยอมหลบดีกว่าไปบังปุ่มบน taskbar
- **🔒 เป็นส่วนตัวตั้งแต่ออกแบบ** ใช้ login ที่มีอยู่แล้วในเครื่อง ไม่ต้องสมัครบัญชี ไม่ถามรหัสผ่าน ไม่มีเซิร์ฟเวอร์ของตัวเอง และไม่แอบเก็บข้อมูล
- **🪶 เล็กนิดเดียว** ไฟล์เดียวประมาณ 5 MB หน้าตั้งค่ามีทั้งภาษาไทยและอังกฤษ

---

## 🤖 รองรับ AI ตัวไหนบ้าง

| AI | ต้องมีอะไรในเครื่อง | แสดงอะไร |
| --- | --- | --- |
| **Claude Code** *(เปิดไว้เป็นค่าเริ่มต้น)* | Claude Code (CLI) ที่ติดตั้งและ login แล้ว | โควตา 5 ชั่วโมง และ 7 วัน |
| **Codex** | Codex CLI ที่ login แล้ว | โควตา 5 ชั่วโมง และ 7 วัน |
| **GitHub Copilot** | `gh auth login` หรือ Copilot CLI | การใช้งานรายเดือน (30 วัน) |
| **Cursor** | แอป Cursor ที่ login แล้ว | รอบบิล และการใช้ API |
| **Grok Build** | Grok CLI ที่ login แล้ว | โควตา 7 วัน หรือ 30 วัน |
| **Antigravity** | แอป Antigravity ที่ login แล้ว | โควตา 5 ชั่วโมง และ 7 วัน |
| **OpenCode Go** | แพ็กเสียเงิน พร้อม workspace ID และ cookie | โควตา 5 ชั่วโมง และ 7 วันหรือ 30 วัน |

เปิดหรือปิด AI แต่ละตัวได้ในหน้าตั้งค่า ชี้เมาส์ที่ชื่อ AI ในหน้านั้นเพื่อดูว่าต้อง login อย่างไร

<details>
<summary>WinUsage อ่าน login ของแต่ละ AI จากที่ไหน</summary>

WinUsage แค่ **อ่าน** ไฟล์เหล่านี้ ไม่เคยแก้ไข

| AI | อ่าน login จาก |
| --- | --- |
| Claude Code | `%USERPROFILE%\.claude\.credentials.json` (หรือ `%CLAUDE_CONFIG_DIR%`) |
| Codex | `%USERPROFILE%\.codex\auth.json` (หรือ `%CODEX_HOME%`) |
| GitHub Copilot | `COPILOT_GITHUB_TOKEN` / `GH_TOKEN` / `GITHUB_TOKEN`, Copilot CLI หรือ `gh auth login` |
| Cursor | `CURSOR_SESSION_TOKEN` หรือ login ของแอป Cursor เอง |
| Grok Build | `%USERPROFILE%\.grok\auth.json` (หรือ `%GROK_HOME%`) |
| Antigravity | Windows Credential Manager (`gemini:antigravity`) |
| OpenCode Go | `OPENCODE_GO_WORKSPACE_ID` + `OPENCODE_GO_AUTH_COOKIE` หรือ `%APPDATA%\opencode-go\config.json` |

</details>

---

## 🚀 เริ่มใช้งาน

### วิธีที่ 1: WinGet (แนะนำ)

```powershell
winget install nontouch-dev.WinUsage
```

เปิดหน้าต่าง Terminal **ใหม่** แล้วพิมพ์

```powershell
winusage
```

### วิธีที่ 2: ดาวน์โหลดไฟล์ zip

1. ดาวน์โหลด `WinUsage-<เวอร์ชัน>.zip` จากหน้า [Releases][release_url]
2. แตก zip ไว้ในโฟลเดอร์ที่จะเก็บถาวร เช่น `Documents\WinUsage`
3. คลิกขวา `winusage.exe` > **Properties** > ติ๊ก **Unblock** > **OK**
4. ดับเบิลคลิก `winusage.exe` แถบโควตาจะขึ้นที่ฝั่งซ้ายของ taskbar ทันที 🎉

> **ขึ้นหน้าจอ "Windows protected your PC"?** กด **More info** > **Run anyway** เพราะ WinUsage ยังไม่ได้เซ็นรับรอง Windows จึงยังไม่รู้จัก

**เคล็ดลับ:** เปิด **Start with Windows** ในเมนูไว้ จะได้เห็นโควตาทุกครั้งที่เข้าเครื่อง

---

## 🖱️ วิธีใช้

<img src="./.github/images/hover.gif" width="100%" alt="เมาส์ชี้ที่ Claude Code, Codex และ Antigravity ทีละตัว แล้วการ์ดรายละเอียดของแต่ละตัวขึ้นเหนือ taskbar">

| ทำอะไร | ได้อะไร |
| --- | --- |
| **ชี้เมาส์** ที่ AI บน taskbar | การ์ดบอกตัวเลขละเอียด เวลารีเซ็ต และอัปเดตล่าสุด |
| **คลิกซ้าย** ที่ไอคอนในถาด | เปิดหน้าตั้งค่า |
| **คลิกขวา** ที่แถบหรือไอคอนในถาด | Refresh now, ความถี่ในการอัปเดต, เลือกจอ, Start with Windows, Exit |
| **ชี้เมาส์** ที่ไอคอนในถาด | สรุปตัวเลขของทุก AI ในกล่องเดียว |

ไอคอนของโปรแกรมจะอยู่ในถาด **^** ข้างนาฬิกา ลากออกมาวางบน taskbar ได้ จะได้เห็นตลอด

### ⚙️ ปรับให้เป็นแบบของคุณ

หน้าตั้งค่ามีแค่ 3 หน้า เข้าใจง่าย

- **General:** ความถี่ในการอัปเดต, Start with Windows, ภาษาไทยหรืออังกฤษ และการแจ้งเวอร์ชันใหม่
- **Provider:** เลือก AI ที่จะแสดง และสีของแต่ละตัว
- **Appearance:** เลือกจอ ขนาดตัวอักษร ขนาดและแบบของไอคอน และระยะห่าง

---

## 🔄 อัปเดตเป็นเวอร์ชันใหม่

พอมีเวอร์ชันใหม่ WinUsage จะแจ้งเตือนหนึ่งครั้ง ในเมนูจะมี "Update to x.y.z…" และหน้าตั้งค่าจะมีแถบสีฟ้า

- **ติดตั้งผ่าน WinGet:** กด **Update** โปรแกรมจะปิดตัวเอง อัปเดตผ่าน WinGet แล้วเปิดขึ้นมาใหม่ คลิกเดียวจบ
- **แตก zip เอง:** กด **Update** แล้วจะเปิดหน้าดาวน์โหลดให้

ถ้าอัปเดตด้วยคำสั่งเอง (`winget upgrade` หรือแอปอย่าง UniGetUI) ให้คลิกขวาที่ไอคอนในถาด > **Exit** ก่อน WinGet จะได้แทนที่ไฟล์ได้

ไม่อยากให้แจ้งเตือน? ปิด **Check for Updates** ในหน้าตั้งค่าได้เลย

---

## 🔒 ความเป็นส่วนตัวและความปลอดภัย

- WinUsage **อ่าน** login ที่แอป AI แต่ละตัวเก็บไว้ในเครื่องคุณ ไม่ถามรหัสผ่าน และไม่แก้ไขไฟล์ของแอปอื่น
- คุยกับเซิร์ฟเวอร์ทางการของ AI แต่ละเจ้าเท่านั้น เพื่อถามว่าคุณใช้ไปเท่าไร
- **ไม่มีเซิร์ฟเวอร์ของตัวเอง** และ **ไม่เก็บสถิติใดๆ**
- ถาม GitHub วันละครั้งว่ามีเวอร์ชันใหม่ไหม และถ้าติดตั้งผ่าน WinGet จะเช็กด้วยว่า WinGet มีเวอร์ชันนั้นแล้วหรือยัง ปิดการเช็กได้

> **ควรรู้:** ถ้า login ของ Claude หมดอายุ WinUsage จะรัน `claude -p .` หนึ่งครั้งเพื่อให้ Claude Code ต่ออายุ login ซึ่งใช้โควตาเล็กน้อย

---

## ❓ คำถามที่พบบ่อย

<details>
<summary><b>ไม่เห็นอะไรขึ้นบน taskbar</b></summary>

ที่บน taskbar อาจเต็ม ลองชี้เมาส์ที่ไอคอนในถาด ถ้าขึ้นว่าที่ไม่พอ ให้ปิด AI บางตัว หรือลดขนาดในหน้า **Appearance** และ taskbar ต้องอยู่ด้านล่างหรือด้านบนของจอ
</details>

<details>
<summary><b>AI บางตัวขึ้นว่า "Not signed in"</b></summary>

ต้อง login แอปของ AI ตัวนั้นในเครื่องนี้ก่อน (ดู [รองรับ AI ตัวไหนบ้าง](#-รองรับ-ai-ตัวไหนบ้าง)) ถ้าเป็น Antigravity ให้เปิดแอปสักครั้ง แล้วกด **Refresh now**
</details>

<details>
<summary><b>อยากเช็กก่อนว่าทุกตัวดึงข้อมูลได้ไหม</b></summary>

ดับเบิลคลิก `check.cmd` ในโฟลเดอร์ zip จะขึ้นหนึ่งบรรทัดต่อ AI หนึ่งตัว แคปหน้าจอไปถามคนอื่นได้อย่างปลอดภัย
</details>

<details>
<summary><b>ใช้กับ Windows 10 ได้ไหม</b></summary>

ออกแบบให้ใช้ได้ แต่ตอนนี้ทดสอบบน Windows 11 เท่านั้น ถ้าลองบน Windows 10 แล้ว [บอกเราได้เลย](https://github.com/nontouch-dev/winusage/issues)
</details>

<details>
<summary><b>Antivirus หรือ Smart App Control บล็อกโปรแกรม</b></summary>

WinUsage ยังไม่ได้เซ็นรับรอง โปรแกรมด้านความปลอดภัยบางตัวจึงระวังไว้ก่อน ถ้าเครื่องเปิด Smart App Control ไว้ Windows จะบล็อกโดยไม่มีปุ่มให้กดผ่าน อย่าปิด Smart App Control เพื่อโปรแกรมนี้ เพราะปิดแล้วเปิดกลับไม่ได้ถ้าไม่ล้างเครื่อง ตอนนี้มีแผนจะเซ็นรับรองโปรแกรมแล้ว
</details>

---

## 🧹 ถอนการติดตั้ง

**ติดตั้งผ่าน WinGet:** พิมพ์ **ทีละคำสั่ง** รอให้คำสั่งแรกขึ้นว่า "Removed …" หรือ "Nothing to remove." ก่อน แล้วค่อยพิมพ์คำสั่งที่สอง

```powershell
winusage --cleanup
```

```powershell
winget uninstall nontouch-dev.WinUsage
```

**แตก zip เอง:** เปิด PowerShell ในโฟลเดอร์นั้นแล้วรัน `.\winusage.exe --cleanup` จากนั้นลบโฟลเดอร์ทิ้ง

`--cleanup` จะปิด WinUsage แล้วลบการตั้งค่าและ Start with Windows ของโปรแกรม โดยไม่แตะ login ของแอป AI ใดๆ

---

## 🛠️ สำหรับนักพัฒนา

ต้องมี [Rust](https://www.rust-lang.org/) บน Windows

```powershell
cargo build --release      # target\release\winusage.exe
cargo test
```

ดับเบิลคลิก `package.cmd` เพื่อทำไฟล์ zip สำหรับแจก ไฟล์จะอยู่ใน `dist\`

<details>
<summary>คำสั่งเพิ่มเติม</summary>

| คำสั่ง | ทำอะไร |
| --- | --- |
| `--version` | แสดงเวอร์ชัน |
| `--settings` | เปิดหน้าตั้งค่า |
| `--cleanup` | ปิด WinUsage แล้วลบการตั้งค่าและ Start with Windows |
| `--once [tool…\|all]` | ดึงข้อมูลครั้งเดียวแล้วพิมพ์ออกมา |
| `--render-png <file> [--all] [--light] [--card <tool>]` | วาดตัวอย่างแถบหรือการ์ดลงไฟล์ PNG |
| `--check-update` | ถาม GitHub ว่ามีเวอร์ชันใหม่ไหม |

</details>

เบื้องหลังการทำงาน: [docs/design.md](docs/design.md)
ภาพเคลื่อนไหวใน README นี้อัดจาก HTML ด้วย `node .github/demo/record.mjs` (ใช้ Edge หรือ Chrome ไม่ต้องติดตั้งอะไรเพิ่ม)

---

## 🙏 เครดิต

การดึงข้อมูลการใช้งานและวิธีฝังตัวใน taskbar ดัดแปลงมาจาก [Claude Code Usage Monitor](https://github.com/CodeZeno/Claude-Code-Usage-Monitor) (MIT) ส่วนโค้ด open source อื่นๆ ดูได้ที่ [THIRD_PARTY.md](THIRD_PARTY.md)

ชื่อและโลโก้ของ AI แต่ละตัวเป็นของเจ้าของ ใช้เพื่อบอกว่าแถบไหนเป็นของบริการไหนเท่านั้น WinUsage ไม่ได้เกี่ยวข้องหรือได้รับการรับรองจากบริษัทเหล่านั้น

## 📄 สัญญาอนุญาต

[MIT](LICENSE)

<div align="center">

**ถ้า WinUsage ช่วยให้คุณไม่โดนโควตาหมดแบบไม่ทันตั้งตัว ฝากกด ⭐ บน GitHub ให้ด้วยนะ!**

</div>

[repo_url]:       https://github.com/nontouch-dev/winusage
[release_url]:    https://github.com/nontouch-dev/winusage/releases/latest
[release_image]:  https://img.shields.io/github/v/release/nontouch-dev/winusage?style=for-the-badge&label=Version&color=007fff
[winget_url]:     https://github.com/microsoft/winget-pkgs/tree/master/manifests/n/nontouch-dev/WinUsage
[winget_image]:   https://img.shields.io/winget/v/nontouch-dev.WinUsage?style=for-the-badge&label=WinGet&color=0078d4
[os_image]:       https://img.shields.io/badge/OS-Windows_11-brightgreen?style=for-the-badge
[cpu_image]:      https://img.shields.io/badge/CPU-x64-yellow?style=for-the-badge
[language_image]: https://img.shields.io/badge/language-Rust-important?style=for-the-badge
[license_url]:    https://github.com/nontouch-dev/winusage/blob/main/LICENSE
[license_image]:  https://img.shields.io/badge/license-MIT-red?style=for-the-badge
