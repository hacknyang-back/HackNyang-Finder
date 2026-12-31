#![windows_subsystem="windows"]
fn main(){unsafe{assert!(!windows_sys::Win32::System::LibraryLoader::GetModuleHandleW(std::ptr::null()).is_null());}}
