//! Minimal FFI bridge to the stock Lua 5.3.6 compiler compiled into this binary.

use std::ffi::{CStr, CString};
use std::os::raw::{c_char, c_int, c_void};
use std::ptr;

extern "C" {
    fn xenora_lua_compile(
        source: *const c_char,
        source_len: usize,
        chunk_name: *const c_char,
        strip: c_int,
        out_data: *mut *mut u8,
        out_len: *mut usize,
        err_msg: *mut *mut c_char,
    ) -> c_int;
    fn xenora_lua_free(pointer: *mut c_void);
    fn xenora_lua_version() -> *const c_char;
}

pub fn lua_version() -> String {
    unsafe {
        let raw = xenora_lua_version();
        if raw.is_null() {
            "Lua 5.3".to_string()
        } else {
            CStr::from_ptr(raw).to_string_lossy().into_owned()
        }
    }
}

/// Compile UTF-8 Lua source text into standard Lua 5.3 bytecode.
pub fn compile_lua(source: &[u8], chunk_name: &str, strip: bool) -> Result<Vec<u8>, String> {
    let clean_name = chunk_name.replace('\0', "");
    let c_name = CString::new(clean_name).map_err(|_| "chunk name contains a NUL byte".to_string())?;
    let mut out_ptr: *mut u8 = ptr::null_mut();
    let mut out_len: usize = 0;
    let mut err_ptr: *mut c_char = ptr::null_mut();

    let status = unsafe {
        xenora_lua_compile(
            source.as_ptr() as *const c_char,
            source.len(),
            c_name.as_ptr(),
            if strip { 1 } else { 0 },
            &mut out_ptr,
            &mut out_len,
            &mut err_ptr,
        )
    };

    if status != 0 {
        let message = if err_ptr.is_null() {
            "Lua compiler failed without an error message".to_string()
        } else {
            let text = unsafe { CStr::from_ptr(err_ptr) }
                .to_string_lossy()
                .into_owned();
            unsafe { xenora_lua_free(err_ptr as *mut c_void) };
            text
        };
        if !out_ptr.is_null() {
            unsafe { xenora_lua_free(out_ptr as *mut c_void) };
        }
        return Err(message);
    }

    if out_ptr.is_null() {
        return Err("Lua compiler returned an empty buffer".to_string());
    }
    let bytes = unsafe { std::slice::from_raw_parts(out_ptr, out_len).to_vec() };
    unsafe { xenora_lua_free(out_ptr as *mut c_void) };
    if !err_ptr.is_null() {
        unsafe { xenora_lua_free(err_ptr as *mut c_void) };
    }
    Ok(bytes)
}
