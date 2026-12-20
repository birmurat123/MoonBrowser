//! Lazy, zero-dependency dynamic SQLite3 read-only loader.
//! Loads the OS-provided `winsqlite3.dll` (Windows 10/11) or `libsqlite3.so.0` (Linux) ONLY while
//! an import is running and unloads it immediately on drop — 0 KB installer bloat and 0 resident RAM.

use std::ffi::{c_char, c_int, c_void, CStr, CString};
use std::path::Path;

const SQLITE_OK: c_int = 0;
const SQLITE_ROW: c_int = 100;
const SQLITE_OPEN_READONLY: c_int = 0x0000_0001;

const SQLITE_INTEGER: c_int = 1;
const SQLITE_FLOAT: c_int = 2;
const SQLITE_TEXT: c_int = 3;
const SQLITE_BLOB: c_int = 4;

#[derive(Debug, Clone)]
pub enum SqlVal {
    Null,
    Int(i64),
    Text(String),
    Blob(Vec<u8>),
}

impl SqlVal {
    pub fn as_str(&self) -> Option<&str> {
        match self {
            SqlVal::Text(s) => Some(s.as_str()),
            _ => None,
        }
    }
    pub fn as_i64(&self) -> Option<i64> {
        match self {
            SqlVal::Int(v) => Some(*v),
            _ => None,
        }
    }
    pub fn as_blob(&self) -> Option<&[u8]> {
        match self {
            SqlVal::Blob(b) => Some(b.as_slice()),
            SqlVal::Text(s) => Some(s.as_bytes()),
            _ => None,
        }
    }
}

type FnOpenV2 = unsafe extern "C" fn(*const c_char, *mut *mut c_void, c_int, *const c_char) -> c_int;
type FnCloseV2 = unsafe extern "C" fn(*mut c_void) -> c_int;
type FnPrepareV2 =
    unsafe extern "C" fn(*mut c_void, *const c_char, c_int, *mut *mut c_void, *mut *const c_char) -> c_int;
type FnStep = unsafe extern "C" fn(*mut c_void) -> c_int;
type FnFinalize = unsafe extern "C" fn(*mut c_void) -> c_int;
type FnColumnCount = unsafe extern "C" fn(*mut c_void) -> c_int;
type FnColumnType = unsafe extern "C" fn(*mut c_void, c_int) -> c_int;
type FnColumnInt64 = unsafe extern "C" fn(*mut c_void, c_int) -> i64;
type FnColumnDouble = unsafe extern "C" fn(*mut c_void, c_int) -> f64;
type FnColumnText = unsafe extern "C" fn(*mut c_void, c_int) -> *const u8;
type FnColumnBlob = unsafe extern "C" fn(*mut c_void, c_int) -> *const u8;
type FnColumnBytes = unsafe extern "C" fn(*mut c_void, c_int) -> c_int;

struct SqliteVtable {
    open_v2: FnOpenV2,
    close_v2: FnCloseV2,
    prepare_v2: FnPrepareV2,
    step: FnStep,
    finalize: FnFinalize,
    column_count: FnColumnCount,
    column_type: FnColumnType,
    column_int64: FnColumnInt64,
    column_double: FnColumnDouble,
    column_text: FnColumnText,
    column_blob: FnColumnBlob,
    column_bytes: FnColumnBytes,
}

#[cfg(target_os = "windows")]
struct DynLib {
    handle: windows::Win32::Foundation::HMODULE,
}

#[cfg(target_os = "windows")]
impl DynLib {
    fn load_sqlite() -> Result<Self, String> {
        use windows::Win32::System::LibraryLoader::LoadLibraryW;
        use windows_core::w;
        unsafe {
            let handle = LoadLibraryW(w!("winsqlite3.dll"))
                .map_err(|_| "System SQLite library (winsqlite3.dll) is unavailable.".to_string())?;
            Ok(Self { handle })
        }
    }

    unsafe fn sym(&self, name: &CStr) -> Option<*const c_void> {
        use windows::Win32::System::LibraryLoader::GetProcAddress;
        use windows_core::PCSTR;
        GetProcAddress(self.handle, PCSTR(name.as_ptr() as *const u8)).map(|f| f as *const c_void)
    }
}

#[cfg(target_os = "windows")]
impl Drop for DynLib {
    fn drop(&mut self) {
        use windows::Win32::Foundation::FreeLibrary;
        unsafe {
            let _ = FreeLibrary(self.handle);
        }
    }
}

#[cfg(unix)]
struct DynLib {
    handle: *mut c_void,
}

#[cfg(unix)]
impl DynLib {
    fn load_sqlite() -> Result<Self, String> {
        extern "C" {
            fn dlopen(filename: *const c_char, flag: c_int) -> *mut c_void;
        }
        const RTLD_LAZY: c_int = 1;
        for lib in [b"libsqlite3.so.0\0".as_slice(), b"libsqlite3.so\0".as_slice()] {
            let h = unsafe { dlopen(lib.as_ptr() as *const c_char, RTLD_LAZY) };
            if !h.is_null() {
                return Ok(Self { handle: h });
            }
        }
        Err("System SQLite library (libsqlite3.so.0) is unavailable.".to_string())
    }

    unsafe fn sym(&self, name: &CStr) -> Option<*const c_void> {
        extern "C" {
            fn dlsym(handle: *mut c_void, symbol: *const c_char) -> *mut c_void;
        }
        let p = dlsym(self.handle, name.as_ptr());
        if p.is_null() {
            None
        } else {
            Some(p as *const c_void)
        }
    }
}

#[cfg(unix)]
impl Drop for DynLib {
    fn drop(&mut self) {
        extern "C" {
            fn dlclose(handle: *mut c_void) -> c_int;
        }
        if !self.handle.is_null() {
            unsafe {
                dlclose(self.handle);
            }
        }
    }
}

pub struct SqliteReadOnly {
    _lib: DynLib,
    vt: SqliteVtable,
    db: *mut c_void,
}

impl SqliteReadOnly {
    pub fn open(path: &Path) -> Result<Self, String> {
        let lib = DynLib::load_sqlite()?;
        let vt = unsafe {
            let load = |s: &[u8]| -> Result<*const c_void, String> {
                let cs = CStr::from_bytes_with_nul(s).map_err(|_| "Bad symbol".to_string())?;
                lib.sym(cs).ok_or_else(|| format!("Missing SQLite symbol: {:?}", cs))
            };
            SqliteVtable {
                open_v2: std::mem::transmute(load(b"sqlite3_open_v2\0")?),
                close_v2: std::mem::transmute(
                    load(b"sqlite3_close_v2\0").or_else(|_| load(b"sqlite3_close\0"))?,
                ),
                prepare_v2: std::mem::transmute(load(b"sqlite3_prepare_v2\0")?),
                step: std::mem::transmute(load(b"sqlite3_step\0")?),
                finalize: std::mem::transmute(load(b"sqlite3_finalize\0")?),
                column_count: std::mem::transmute(load(b"sqlite3_column_count\0")?),
                column_type: std::mem::transmute(load(b"sqlite3_column_type\0")?),
                column_int64: std::mem::transmute(load(b"sqlite3_column_int64\0")?),
                column_double: std::mem::transmute(load(b"sqlite3_column_double\0")?),
                column_text: std::mem::transmute(load(b"sqlite3_column_text\0")?),
                column_blob: std::mem::transmute(load(b"sqlite3_column_blob\0")?),
                column_bytes: std::mem::transmute(load(b"sqlite3_column_bytes\0")?),
            }
        };

        let path_str = path.to_string_lossy();
        let c_path = CString::new(path_str.as_bytes())
            .map_err(|_| "Database path contains invalid null byte.".to_string())?;
        let mut db: *mut c_void = std::ptr::null_mut();
        let rc = unsafe { (vt.open_v2)(c_path.as_ptr(), &mut db, SQLITE_OPEN_READONLY, std::ptr::null()) };
        if rc != SQLITE_OK || db.is_null() {
            if !db.is_null() {
                unsafe {
                    (vt.close_v2)(db);
                }
            }
            return Err(format!("Failed to open SQLite database (code {}).", rc));
        }

        Ok(Self { _lib: lib, vt, db })
    }

    pub fn query_rows(&self, sql: &str) -> Result<Vec<Vec<SqlVal>>, String> {
        let c_sql = CString::new(sql).map_err(|_| "Invalid SQL".to_string())?;
        let mut stmt: *mut c_void = std::ptr::null_mut();
        let rc = unsafe {
            (self.vt.prepare_v2)(self.db, c_sql.as_ptr(), -1, &mut stmt, std::ptr::null_mut())
        };
        if rc != SQLITE_OK || stmt.is_null() {
            return Err(format!("SQLite prepare failed (code {}).", rc));
        }

        let mut rows = Vec::new();
        let cols = unsafe { (self.vt.column_count)(stmt) };
        loop {
            let step_rc = unsafe { (self.vt.step)(stmt) };
            if step_rc != SQLITE_ROW {
                break;
            }
            let mut row = Vec::with_capacity(cols.max(0) as usize);
            for i in 0..cols {
                let ctype = unsafe { (self.vt.column_type)(stmt, i) };
                let val = match ctype {
                    SQLITE_INTEGER => SqlVal::Int(unsafe { (self.vt.column_int64)(stmt, i) }),
                    SQLITE_FLOAT => SqlVal::Int(unsafe { (self.vt.column_double)(stmt, i) as i64 }),
                    SQLITE_TEXT => {
                        let ptr = unsafe { (self.vt.column_text)(stmt, i) };
                        let len = unsafe { (self.vt.column_bytes)(stmt, i) }.max(0) as usize;
                        if ptr.is_null() || len == 0 {
                            SqlVal::Text(String::new())
                        } else {
                            let slice = unsafe { std::slice::from_raw_parts(ptr, len) };
                            SqlVal::Text(String::from_utf8_lossy(slice).into_owned())
                        }
                    }
                    SQLITE_BLOB => {
                        let ptr = unsafe { (self.vt.column_blob)(stmt, i) };
                        let len = unsafe { (self.vt.column_bytes)(stmt, i) }.max(0) as usize;
                        if ptr.is_null() || len == 0 {
                            SqlVal::Blob(Vec::new())
                        } else {
                            let slice = unsafe { std::slice::from_raw_parts(ptr, len) };
                            SqlVal::Blob(slice.to_vec())
                        }
                    }
                    _ => SqlVal::Null,
                };
                row.push(val);
            }
            rows.push(row);
        }
        unsafe {
            (self.vt.finalize)(stmt);
        }
        Ok(rows)
    }
}

impl Drop for SqliteReadOnly {
    fn drop(&mut self) {
        if !self.db.is_null() {
            unsafe {
                (self.vt.close_v2)(self.db);
            }
            self.db = std::ptr::null_mut();
        }
    }
}
