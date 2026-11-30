//! Minimal read-only SQLite access through `winsqlite3.dll`, which ships with
//! Windows 10 and 11 (used to read Cursor's sign-in from its state database).

use std::ffi::{CString, c_char, c_int, c_uchar};
use std::path::Path;

const SQLITE_OK: c_int = 0;
const SQLITE_ROW: c_int = 100;
const SQLITE_OPEN_READ_ONLY: c_int = 0x0000_0001;

#[repr(C)]
struct Db {
    _private: [u8; 0],
}

#[repr(C)]
struct Stmt {
    _private: [u8; 0],
}

#[link(name = "winsqlite3", kind = "raw-dylib")]
unsafe extern "C" {
    fn sqlite3_open_v2(filename: *const c_char, db: *mut *mut Db, flags: c_int, vfs: *const c_char) -> c_int;
    fn sqlite3_close(db: *mut Db) -> c_int;
    fn sqlite3_busy_timeout(db: *mut Db, ms: c_int) -> c_int;
    fn sqlite3_prepare_v2(db: *mut Db, sql: *const c_char, bytes: c_int, stmt: *mut *mut Stmt, tail: *mut *const c_char) -> c_int;
    fn sqlite3_bind_text(
        stmt: *mut Stmt,
        index: c_int,
        value: *const c_char,
        bytes: c_int,
        destructor: Option<unsafe extern "C" fn(*mut std::ffi::c_void)>,
    ) -> c_int;
    fn sqlite3_step(stmt: *mut Stmt) -> c_int;
    fn sqlite3_column_text(stmt: *mut Stmt, column: c_int) -> *const c_uchar;
    fn sqlite3_column_bytes(stmt: *mut Stmt, column: c_int) -> c_int;
    fn sqlite3_finalize(stmt: *mut Stmt) -> c_int;
}

/// `SELECT value FROM ItemTable WHERE key = ?` on a VS Code style state DB.
pub fn read_item(path: &Path, key: &str) -> Option<String> {
    let filename = CString::new(path.as_os_str().as_encoded_bytes()).ok()?;
    let sql = CString::new("SELECT value FROM ItemTable WHERE key = ?1").ok()?;
    let key = CString::new(key).ok()?;
    let mut db: *mut Db = std::ptr::null_mut();
    // SAFETY: valid C strings; the DB and statement are closed/finalized on
    // every path; column text is copied before finalize.
    unsafe {
        if sqlite3_open_v2(filename.as_ptr(), &mut db, SQLITE_OPEN_READ_ONLY, std::ptr::null()) != SQLITE_OK || db.is_null() {
            if !db.is_null() {
                sqlite3_close(db);
            }
            return None;
        }
        sqlite3_busy_timeout(db, 1_000);
        let mut stmt: *mut Stmt = std::ptr::null_mut();
        let mut value = None;
        if sqlite3_prepare_v2(db, sql.as_ptr(), -1, &mut stmt, std::ptr::null_mut()) == SQLITE_OK && !stmt.is_null() {
            let key_len = key.as_bytes().len() as c_int;
            if sqlite3_bind_text(stmt, 1, key.as_ptr(), key_len, None) == SQLITE_OK && sqlite3_step(stmt) == SQLITE_ROW {
                let text = sqlite3_column_text(stmt, 0);
                let len = sqlite3_column_bytes(stmt, 0);
                if !text.is_null() && len > 0 {
                    let bytes = std::slice::from_raw_parts(text, len as usize);
                    value = String::from_utf8(bytes.to_vec()).ok();
                }
            }
            sqlite3_finalize(stmt);
        }
        sqlite3_close(db);
        value
    }
}

/// Read through a temporary copy when the live DB is locked by the editor.
pub fn read_item_via_copy(path: &Path, key: &str) -> Option<String> {
    read_item(path, key).or_else(|| {
        let copy = std::env::temp_dir().join(format!("winusage-state-{}.vscdb", std::process::id()));
        std::fs::copy(path, &copy).ok()?;
        let value = read_item(&copy, key);
        let _ = std::fs::remove_file(&copy);
        value
    })
}
