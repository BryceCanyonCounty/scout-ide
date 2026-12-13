//! Bounded playback of the sandbox's actual line events. Never calls Lua code to display a value.
use mlua::ffi;
use std::{cell::RefCell, ffi::CStr};

#[derive(Clone, Debug, serde::Serialize, serde::Deserialize)]
pub struct Frame {
    pub line: i32,
    pub locals: Vec<(String, String)>,
}
thread_local! {
    static RECORDING: RefCell<Option<(String, Vec<Frame>)>> = const { RefCell::new(None) };
}
pub fn start(file: &str) {
    RECORDING.set(Some((file.into(), Vec::new())));
}
pub fn take() -> Vec<Frame> {
    RECORDING.take().map(|(_, v)| v).unwrap_or_default()
}
pub fn mask() -> i32 {
    RECORDING.with_borrow(|v| if v.is_some() { ffi::LUA_MASKLINE } else { 0 })
}

// SAFETY: called from Lua's debug hook with its live frame. Lua reserves at least
// LUA_MINSTACK free slots for the hook. Only lua_getlocal pushes, one value at a
// time. Read strings only when already strings to avoid allocation and conversions.
pub unsafe fn record(state: *mut ffi::lua_State, ar: *mut ffi::lua_Debug) {
    RECORDING.with_borrow_mut(|slot| {
        let Some((file, frames)) = slot else { return };
        if frames.len() >= 1024 || ffi::lua_getinfo(state, c"S".as_ptr(), ar) == 0 {
            return;
        }
        if (*ar).source.is_null()
            || (*ar).srclen != file.len()
            || std::slice::from_raw_parts((*ar).source.cast::<u8>(), file.len()) != file.as_bytes()
        {
            return;
        }
        let mut locals = Vec::new();
        for i in 1..=24 {
            let name = ffi::lua_getlocal(state, ar, i);
            if name.is_null() {
                break;
            }
            let key = CStr::from_ptr(name).to_bytes();
            if !key.starts_with(b"(") && key.len() <= 96 {
                let value = match ffi::lua_type(state, -1) {
                    ffi::LUA_TNUMBER if ffi::lua_isinteger(state, -1) != 0 => {
                        ffi::lua_tointeger(state, -1).to_string()
                    }
                    ffi::LUA_TNUMBER => ffi::lua_tonumber(state, -1).to_string(),
                    ffi::LUA_TBOOLEAN => (ffi::lua_toboolean(state, -1) != 0).to_string(),
                    ffi::LUA_TSTRING => {
                        let mut len = 0;
                        let ptr = ffi::lua_tolstring(state, -1, &mut len);
                        let text = String::from_utf8_lossy(std::slice::from_raw_parts(
                            ptr.cast::<u8>(),
                            len.min(100),
                        ));
                        format!("{text:?}{}", if len > 100 { "…" } else { "" })
                    }
                    kind => CStr::from_ptr(ffi::lua_typename(state, kind))
                        .to_string_lossy()
                        .into_owned(),
                };
                locals.push((String::from_utf8_lossy(key).into_owned(), value));
            }
            ffi::lua_pop(state, 1);
        }
        frames.push(Frame {
            line: (*ar).currentline,
            locals,
        });
    })
}
