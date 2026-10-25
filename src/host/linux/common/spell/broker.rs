//! Enchant 2 from the operating system.
//!
//! The library is opened at runtime. A missing library or a missing word list is
//! unavailable. The handle stays loaded so the function pointers remain valid.

use std::ffi::{c_char, c_void, CStr, CString};
use std::sync::{Mutex, MutexGuard};

type BrokerInit = unsafe extern "C" fn() -> *mut c_void;
type RequestDict = unsafe extern "C" fn(*mut c_void, *const c_char) -> *mut c_void;
#[cfg(test)]
type FreeDict = unsafe extern "C" fn(*mut c_void, *mut c_void);
type DictCheck = unsafe extern "C" fn(*mut c_void, *const c_char, isize) -> i32;
type DictSuggest =
    unsafe extern "C" fn(*mut c_void, *const c_char, isize, *mut libc::size_t) -> *mut *mut c_char;
type FreeStrings = unsafe extern "C" fn(*mut c_void, *mut *mut c_char);
type DictExists = unsafe extern "C" fn(*mut c_void, *const c_char) -> i32;
type Describe =
    unsafe extern "C" fn(*const c_char, *const c_char, *const c_char, *const c_char, *mut c_void);
type ListDicts = unsafe extern "C" fn(*mut c_void, Describe, *mut c_void);

struct Engine {
    broker: *mut c_void,
    request_dict: RequestDict,
    #[cfg(test)]
    request_pwl: RequestDict,
    #[cfg(test)]
    free_dict: FreeDict,
    dict_check: DictCheck,
    dict_suggest: Option<DictSuggest>,
    free_strings: Option<FreeStrings>,
    dict_exists: DictExists,
    list_dicts: ListDicts,
    system: Option<*mut c_void>,
    system_tried: bool,
}

// Enchant calls stay on this process lock. The raw pointers are not shared outside it.
unsafe impl Send for Engine {}

#[cfg(test)]
struct DictGuard {
    free: FreeDict,
    broker: *mut c_void,
    dict: *mut c_void,
}

#[cfg(test)]
impl Drop for DictGuard {
    fn drop(&mut self) {
        if !self.dict.is_null() {
            unsafe { (self.free)(self.broker, self.dict) };
        }
    }
}

enum Load {
    Pending,
    Missing,
    Ready(Engine),
}

static ENGINE: Mutex<Load> = Mutex::new(Load::Pending);

pub(crate) fn system<T>(body: impl FnOnce(&mut dyn FnMut(&str) -> bool) -> T) -> Option<T> {
    let mut slot = ready()?;
    let engine = engine(&mut slot)?;
    let dict = engine.ensure_system()?;
    let check = engine.dict_check;
    let mut ask = |word: &str| word_ok(check, dict, word);
    Some(body(&mut ask))
}

#[cfg(test)]
pub(crate) fn language<T>(
    tag: &str,
    body: impl FnOnce(&mut dyn FnMut(&str) -> bool) -> T,
) -> Option<T> {
    if tag.is_empty() || tag.contains('\0') {
        return None;
    }
    let mut slot = ready()?;
    let engine = engine(&mut slot)?;
    let dict = engine.request(tag)?;
    let check = engine.dict_check;
    let held = DictGuard {
        free: engine.free_dict,
        broker: engine.broker,
        dict,
    };
    let dict = held.dict;
    let mut ask = |word: &str| word_ok(check, dict, word);
    let value = body(&mut ask);
    drop(held);
    Some(value)
}

#[cfg(test)]
pub(crate) fn word_list<T>(
    path: &str,
    body: impl FnOnce(&mut dyn FnMut(&str) -> bool) -> T,
) -> Option<T> {
    if path.is_empty() || path.contains('\0') {
        return None;
    }
    let mut slot = ready()?;
    let engine = engine(&mut slot)?;
    let dict = engine.pwl(path)?;
    let check = engine.dict_check;
    let held = DictGuard {
        free: engine.free_dict,
        broker: engine.broker,
        dict,
    };
    let dict = held.dict;
    let mut ask = |word: &str| word_ok(check, dict, word);
    let value = body(&mut ask);
    drop(held);
    Some(value)
}

pub(crate) fn system_suggest(word: &str) -> Option<Vec<String>> {
    let mut slot = ready()?;
    let engine = engine(&mut slot)?;
    let dict = engine.ensure_system()?;
    let suggest = engine.dict_suggest?;
    let free_strings = engine.free_strings?;
    Some(collect_suggestions(suggest, free_strings, dict, word))
}

#[cfg(test)]
pub(crate) fn language_suggest(tag: &str, word: &str) -> Option<Vec<String>> {
    if tag.is_empty() || tag.contains('\0') {
        return None;
    }
    let mut slot = ready()?;
    let offered = {
        let engine = engine(&mut slot)?;
        let dict = engine.request(tag)?;
        let suggest = engine.dict_suggest?;
        let free_strings = engine.free_strings?;
        let held = DictGuard {
            free: engine.free_dict,
            broker: engine.broker,
            dict,
        };
        let offered = collect_suggestions(suggest, free_strings, held.dict, word);
        drop(held);
        offered
    };
    Some(offered)
}

#[cfg(test)]
pub(crate) fn word_list_suggest(path: &str, word: &str) -> Option<Vec<String>> {
    if path.is_empty() || path.contains('\0') {
        return None;
    }
    let mut slot = ready()?;
    let offered = {
        let engine = engine(&mut slot)?;
        let dict = engine.pwl(path)?;
        let suggest = engine.dict_suggest?;
        let free_strings = engine.free_strings?;
        let held = DictGuard {
            free: engine.free_dict,
            broker: engine.broker,
            dict,
        };
        let offered = collect_suggestions(suggest, free_strings, held.dict, word);
        drop(held);
        offered
    };
    Some(offered)
}

fn ready() -> Option<MutexGuard<'static, Load>> {
    let mut guard = ENGINE.lock().unwrap_or_else(|err| err.into_inner());
    if matches!(*guard, Load::Pending) {
        *guard = Engine::open().map_or(Load::Missing, Load::Ready);
    }
    if matches!(*guard, Load::Ready(_)) {
        Some(guard)
    } else {
        None
    }
}

fn engine(load: &mut Load) -> Option<&mut Engine> {
    match load {
        Load::Ready(engine) => Some(engine),
        Load::Pending | Load::Missing => None,
    }
}

fn collect_suggestions(
    suggest: DictSuggest,
    free_strings: FreeStrings,
    dict: *mut c_void,
    word: &str,
) -> Vec<String> {
    if dict.is_null() || word.is_empty() || word.len() > 64 || word.contains('\0') {
        return Vec::new();
    }
    let Ok(c_word) = CString::new(word) else {
        return Vec::new();
    };
    let Ok(len) = isize::try_from(word.len()) else {
        return Vec::new();
    };
    let mut count: libc::size_t = 0;
    let list = unsafe { suggest(dict, c_word.as_ptr(), len, &mut count) };
    if list.is_null() {
        return Vec::new();
    }
    let limit = usize::try_from(count).unwrap_or(0).min(48);
    let mut out = Vec::with_capacity(limit);
    for index in 0..limit {
        let ptr = unsafe { *list.add(index) };
        if ptr.is_null() {
            break;
        }
        let text = unsafe { CStr::from_ptr(ptr) }.to_string_lossy();
        if text.is_empty() {
            continue;
        }
        out.push(text.into_owned());
    }
    unsafe { free_strings(dict, list) };
    out
}

fn word_ok(check: DictCheck, dict: *mut c_void, word: &str) -> bool {
    if dict.is_null() {
        return true;
    }
    let Ok(c_word) = CString::new(word) else {
        return true;
    };
    let Ok(len) = isize::try_from(word.len()) else {
        return true;
    };
    unsafe { check(dict, c_word.as_ptr(), len) == 0 }
}

impl Engine {
    fn open() -> Option<Self> {
        let lib = open_lib()?;
        let init: BrokerInit = sym(lib, c"enchant_broker_init")?;
        let request_dict: RequestDict = sym(lib, c"enchant_broker_request_dict")?;
        #[cfg(test)]
        let request_pwl: RequestDict = sym(lib, c"enchant_broker_request_pwl_dict")?;
        #[cfg(test)]
        let free_dict: FreeDict = sym(lib, c"enchant_broker_free_dict")?;
        let dict_check: DictCheck = sym(lib, c"enchant_dict_check")?;
        let dict_suggest: Option<DictSuggest> = sym(lib, c"enchant_dict_suggest");
        let free_strings: Option<FreeStrings> = sym(lib, c"enchant_dict_free_string_list");
        let dict_exists: DictExists = sym(lib, c"enchant_broker_dict_exists")?;
        let list_dicts: ListDicts = sym(lib, c"enchant_broker_list_dicts")?;
        let broker = unsafe { init() };
        if broker.is_null() {
            return None;
        }
        Some(Self {
            broker,
            request_dict,
            #[cfg(test)]
            request_pwl,
            #[cfg(test)]
            free_dict,
            dict_check,
            dict_suggest,
            free_strings,
            dict_exists,
            list_dicts,
            system: None,
            system_tried: false,
        })
    }

    fn ensure_system(&mut self) -> Option<*mut c_void> {
        if self.system_tried {
            return self.system;
        }
        self.system_tried = true;
        let preferred = locale_tag();
        if let Some(dict) = self.request(&preferred) {
            self.system = Some(dict);
            return self.system;
        }
        if let Some((lang, _)) = preferred.split_once('_') {
            if let Some(dict) = self.request(lang) {
                self.system = Some(dict);
                return self.system;
            }
        }
        for tag in self.tags() {
            if let Some(dict) = self.request(&tag) {
                self.system = Some(dict);
                return self.system;
            }
        }
        None
    }

    fn request(&self, tag: &str) -> Option<*mut c_void> {
        let Ok(c_tag) = CString::new(tag) else {
            return None;
        };
        if unsafe { (self.dict_exists)(self.broker, c_tag.as_ptr()) } == 0 {
            return None;
        }
        let dict = unsafe { (self.request_dict)(self.broker, c_tag.as_ptr()) };
        if dict.is_null() {
            None
        } else {
            Some(dict)
        }
    }

    #[cfg(test)]
    fn pwl(&self, path: &str) -> Option<*mut c_void> {
        let Ok(c_path) = CString::new(path) else {
            return None;
        };
        let dict = unsafe { (self.request_pwl)(self.broker, c_path.as_ptr()) };
        if dict.is_null() {
            None
        } else {
            Some(dict)
        }
    }

    fn tags(&self) -> Vec<String> {
        let mut tags = Vec::new();
        let user = &mut tags as *mut Vec<String> as *mut c_void;
        unsafe { (self.list_dicts)(self.broker, push_tag, user) };
        tags
    }
}

fn locale_tag() -> String {
    for key in ["LC_ALL", "LC_MESSAGES", "LANG"] {
        let Ok(value) = std::env::var(key) else {
            continue;
        };
        let value = value.trim();
        if value.is_empty() || value == "C" || value == "POSIX" {
            continue;
        }
        let tag = value.split(['.', '@']).next().unwrap_or(value);
        let tag = tag.replace('-', "_");
        if !tag.is_empty() {
            return tag;
        }
    }
    String::new()
}

fn open_lib() -> Option<*mut c_void> {
    for name in [c"libenchant-2.so.2", c"libenchant-2.so"] {
        let lib = unsafe { libc::dlopen(name.as_ptr(), libc::RTLD_LAZY) };
        if !lib.is_null() {
            return Some(lib);
        }
    }
    None
}

fn sym<T>(lib: *mut c_void, name: &CStr) -> Option<T> {
    debug_assert_eq!(std::mem::size_of::<T>(), std::mem::size_of::<*mut c_void>());
    let raw = unsafe { libc::dlsym(lib, name.as_ptr()) };
    if raw.is_null() {
        None
    } else {
        Some(unsafe { std::mem::transmute_copy(&raw) })
    }
}

/// `user` is the `Vec<String>` passed to `enchant_broker_list_dicts` for this call.
unsafe extern "C" fn push_tag(
    lang: *const c_char,
    _provider: *const c_char,
    _desc: *const c_char,
    _file: *const c_char,
    user: *mut c_void,
) {
    if lang.is_null() || user.is_null() {
        return;
    }
    let tag = unsafe { CStr::from_ptr(lang) }
        .to_string_lossy()
        .into_owned();
    if tag.is_empty() {
        return;
    }
    let tags = unsafe { &mut *(user.cast::<Vec<String>>()) };
    tags.push(tag);
}
