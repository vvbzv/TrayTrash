//! The few Win32 declarations the program needs.
#![allow(non_snake_case, clippy::upper_case_acronyms)]

use core::ffi::c_void;

pub type Handle = *mut c_void;
pub type Wstr = *const u16;
pub type WndProc = unsafe extern "system" fn(Handle, u32, usize, isize) -> isize;

#[repr(C)]
pub struct WndClass {
    pub style: u32,
    pub wnd_proc: WndProc,
    pub cls_extra: i32,
    pub wnd_extra: i32,
    pub instance: Handle,
    pub icon: Handle,
    pub cursor: Handle,
    pub background: Handle,
    pub menu_name: Wstr,
    pub class_name: Wstr,
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct Point {
    pub x: i32,
    pub y: i32,
}

#[repr(C)]
pub struct Msg {
    pub hwnd: Handle,
    pub message: u32,
    pub wparam: usize,
    pub lparam: isize,
    pub time: u32,
    pub pt: Point,
}

#[repr(C)]
pub struct NotifyIconData {
    pub size: u32,
    pub hwnd: Handle,
    pub id: u32,
    pub flags: u32,
    pub callback: u32,
    pub icon: Handle,
    pub tip: [u16; 128],
    pub state: u32,
    pub state_mask: u32,
    pub info: [u16; 256],
    pub version: u32,
    pub info_title: [u16; 64],
    pub info_flags: u32,
    pub guid: [u32; 4],
    pub balloon_icon: Handle,
}

#[repr(C)]
pub struct FindData {
    pub attributes: u32,
    pub times: [u32; 6],
    pub size_high: u32,
    pub size_low: u32,
    pub reserved: [u32; 2],
    pub name: [u16; 260],
    pub short_name: [u16; 14],
}

#[repr(C)]
pub struct FileAttributes {
    pub attributes: u32,
    pub created: [u32; 2],
    pub accessed: [u32; 2],
    pub written: [u32; 2],
    pub size: [u32; 2],
}

#[repr(C)]
pub struct UnicodeString {
    pub length: u16,
    pub max_length: u16,
    pub buffer: *mut u16,
}

#[repr(C)]
pub struct StartupInfo {
    pub cb: u32,
    pub pointers: [usize; 3],
    pub numbers: [u32; 8],
    pub show_window: u16,
    pub reserved: u16,
    pub handles: [usize; 4],
}

#[repr(C)]
pub struct ProcessInfo {
    pub process: Handle,
    pub thread: Handle,
    pub ids: [u32; 2],
}

#[repr(C)]
pub struct BitmapInfo {
    pub size: u32,
    pub width: i32,
    pub height: i32,
    pub planes: u16,
    pub bit_count: u16,
    pub rest: [u32; 7],
}

#[repr(C)]
pub struct MenuItemInfo {
    pub size: u32,
    pub mask: u32,
    pub kind: u32,
    pub state: u32,
    pub id: u32,
    pub submenu: Handle,
    pub checked: Handle,
    pub unchecked: Handle,
    pub data: usize,
    pub text: *mut u16,
    pub text_len: u32,
    pub bitmap: Handle,
}

#[repr(C)]
pub struct OpenFileName {
    pub size: u32,
    pub owner: Handle,
    pub instance: Handle,
    pub filter: Wstr,
    pub custom_filter: *mut u16,
    pub custom_filter_len: u32,
    pub filter_index: u32,
    pub file: *mut u16,
    pub file_len: u32,
    pub file_title: *mut u16,
    pub file_title_len: u32,
    pub initial_dir: Wstr,
    pub title: Wstr,
    pub flags: u32,
    pub offsets: [u16; 2],
    pub default_ext: Wstr,
    pub rest: [usize; 4],
    pub reserved: u32,
    pub flags_ex: u32,
}

#[repr(C)]
pub struct Guid(pub u32, pub u16, pub u16, pub [u8; 8]);

#[repr(C, packed)]
pub struct TaskDialogButton {
    pub id: i32,
    pub text: Wstr,
}

#[repr(C, packed)]
pub struct TaskDialogConfig {
    pub size: u32,
    pub parent: Handle,
    pub instance: Handle,
    pub flags: u32,
    pub common_buttons: u32,
    pub title: Wstr,
    pub icon: Wstr,
    pub heading: Wstr,
    pub content: Wstr,
    pub button_count: u32,
    pub buttons: *const TaskDialogButton,
    pub default_button: i32,
    pub radio_count: u32,
    pub radios: *const TaskDialogButton,
    pub default_radio: i32,
    pub checkbox: Wstr,
    pub rest: [usize; 7],
    pub width: u32,
}

const _: () = {
    assert!(size_of::<TaskDialogConfig>() == 160);
    assert!(size_of::<NotifyIconData>() == 976);
    assert!(size_of::<FindData>() == 592);
    assert!(size_of::<StartupInfo>() == 104);
    assert!(size_of::<MenuItemInfo>() == 80);
    assert!(size_of::<OpenFileName>() == 152);
    assert!(size_of::<BitmapInfo>() == 44);
};

#[link(name = "kernel32")]
extern "system" {
    pub fn CloseHandle(h: Handle) -> i32;
    pub fn CopyFileW(from: Wstr, to: Wstr, fail_if_exists: i32) -> i32;
    pub fn CreateDirectoryW(p: Wstr, sec: Handle) -> i32;
    pub fn CreateFileW(p: Wstr, access: u32, share: u32, sec: Handle, disp: u32, flags: u32, t: Handle) -> Handle;
    pub fn CreateMutexW(sec: Handle, own: i32, name: Wstr) -> Handle;
    pub fn CreateProcessW(app: Wstr, cmd: *mut u16, ps: Handle, ts: Handle, inherit: i32, flags: u32, env: Handle, dir: Wstr, si: *const StartupInfo, pi: *mut ProcessInfo) -> i32;
    pub fn DeleteFileW(p: Wstr) -> i32;
    pub fn ExitProcess(code: u32) -> !;
    pub fn FindClose(h: Handle) -> i32;
    pub fn FindFirstFileW(p: Wstr, d: *mut FindData) -> Handle;
    pub fn FindNextFileW(h: Handle, d: *mut FindData) -> i32;
    pub fn GetCommandLineW() -> Wstr;
    pub fn GetDriveTypeW(root: Wstr) -> u32;
    pub fn GetEnvironmentVariableW(name: Wstr, out: *mut u16, len: u32) -> u32;
    pub fn GetFileAttributesExW(p: Wstr, level: u32, out: *mut FileAttributes) -> i32;
    pub fn GetLastError() -> u32;
    pub fn GetLogicalDrives() -> u32;
    pub fn GetModuleFileNameW(m: Handle, out: *mut u16, len: u32) -> u32;
    pub fn GetModuleHandleW(name: Wstr) -> Handle;
    pub fn GetPrivateProfileIntW(sec: Wstr, key: Wstr, def: i32, file: Wstr) -> u32;
    pub fn GetPrivateProfileStringW(sec: Wstr, key: Wstr, def: Wstr, out: *mut u16, len: u32, file: Wstr) -> u32;
    pub fn GetProcAddress(m: Handle, name: *const u8) -> Option<unsafe extern "system" fn() -> isize>;
    pub fn GetWindowsDirectoryW(out: *mut u16, len: u32) -> u32;
    pub fn LoadLibraryExW(name: Wstr, file: Handle, flags: u32) -> Handle;
    pub fn OpenProcess(access: u32, inherit: i32, id: u32) -> Handle;
    pub fn ReadFile(h: Handle, buf: *mut c_void, len: u32, read: *mut u32, ov: Handle) -> i32;
    pub fn SetErrorMode(mode: u32) -> u32;
    pub fn SetProcessWorkingSetSize(p: Handle, min: usize, max: usize) -> i32;
    pub fn WaitForSingleObject(h: Handle, ms: u32) -> u32;
    pub fn WritePrivateProfileStringW(sec: Wstr, key: Wstr, val: Wstr, file: Wstr) -> i32;
}

// Taken from kernelbase, which every process has, so advapi32 need not be loaded.
#[link(name = "kernelbase", kind = "raw-dylib")]
extern "system" {
    pub fn RegDeleteKeyValueW(root: Handle, key: Wstr, value: Wstr) -> i32;
    pub fn RegDeleteTreeW(root: Handle, key: Wstr) -> i32;
    pub fn RegGetValueW(root: Handle, key: Wstr, value: Wstr, flags: u32, kind: *mut u32, data: *mut c_void, size: *mut u32) -> i32;
    pub fn RegSetKeyValueW(root: Handle, key: Wstr, value: Wstr, kind: u32, data: *const c_void, size: u32) -> i32;
}

#[link(name = "user32")]
extern "system" {
    pub fn AppendMenuW(m: Handle, flags: u32, id: usize, text: Wstr) -> i32;
    pub fn CreateIcon(inst: Handle, w: i32, h: i32, planes: u8, bpp: u8, and: *const u8, xor: *const u8) -> Handle;
    pub fn CreatePopupMenu() -> Handle;
    pub fn CreateWindowExW(ex: u32, class: Wstr, title: Wstr, style: u32, x: i32, y: i32, w: i32, h: i32, parent: Handle, menu: Handle, inst: Handle, param: Handle) -> Handle;
    pub fn DefWindowProcW(h: Handle, m: u32, w: usize, l: isize) -> isize;
    pub fn DestroyIcon(i: Handle) -> i32;
    pub fn DestroyMenu(m: Handle) -> i32;
    pub fn DestroyWindow(h: Handle) -> i32;
    pub fn DispatchMessageW(m: *const Msg) -> isize;
    pub fn DrawIconEx(dc: Handle, x: i32, y: i32, i: Handle, w: i32, h: i32, step: u32, brush: Handle, flags: u32) -> i32;
    pub fn FindWindowW(class: Wstr, title: Wstr) -> Handle;
    pub fn GetCursorPos(p: *mut Point) -> i32;
    pub fn GetMessageW(m: *mut Msg, h: Handle, min: u32, max: u32) -> i32;
    pub fn GetSystemMetrics(i: i32) -> i32;
    pub fn GetWindowThreadProcessId(h: Handle, id: *mut u32) -> u32;
    pub fn LoadImageW(inst: Handle, name: Wstr, kind: u32, w: i32, h: i32, flags: u32) -> Handle;
    pub fn MessageBoxW(h: Handle, text: Wstr, title: Wstr, kind: u32) -> i32;
    pub fn PostMessageW(h: Handle, m: u32, w: usize, l: isize) -> i32;
    pub fn PostQuitMessage(code: i32);
    pub fn RegisterClassW(c: *const WndClass) -> u16;
    pub fn RegisterWindowMessageW(name: Wstr) -> u32;
    pub fn SetForegroundWindow(h: Handle) -> i32;
    pub fn SetMenuItemInfoW(m: Handle, id: u32, by_pos: i32, i: *const MenuItemInfo) -> i32;
    pub fn SetCoalescableTimer(h: Handle, id: usize, ms: u32, f: Handle, tolerance: u32) -> usize;
    pub fn TrackPopupMenu(m: Handle, flags: u32, x: i32, y: i32, r: i32, h: Handle, rc: Handle) -> i32;
}

#[link(name = "user32")]
extern "C" {
    pub fn wsprintfW(out: *mut u16, fmt: Wstr, ...) -> i32;
}

#[link(name = "gdi32")]
extern "system" {
    pub fn CreateCompatibleDC(dc: Handle) -> Handle;
    pub fn CreateDIBSection(dc: Handle, bi: *const BitmapInfo, usage: u32, bits: *mut *mut c_void, sec: Handle, off: u32) -> Handle;
    pub fn DeleteDC(dc: Handle) -> i32;
    pub fn DeleteObject(o: Handle) -> i32;
    pub fn SelectObject(dc: Handle, o: Handle) -> Handle;
}

#[link(name = "shell32")]
extern "system" {
    pub fn Shell_NotifyIconW(op: u32, d: *const NotifyIconData) -> i32;
    pub fn SHEmptyRecycleBinW(h: Handle, root: Wstr, flags: u32) -> i32;
}

#[link(name = "shlwapi")]
extern "system" {
    pub fn StrFormatByteSizeW(size: i64, out: *mut u16, len: u32) -> *mut u16;
}

#[link(name = "ntdll")]
extern "system" {
    pub fn NtQueryInformationToken(t: Handle, class: u32, out: *mut c_void, len: u32, ret: *mut u32) -> i32;
    pub fn RtlConvertSidToUnicodeString(out: *mut UnicodeString, sid: *const c_void, alloc: u8) -> i32;
}
