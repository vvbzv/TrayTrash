//! Recycle bin in the system tray, built to stay as small in memory as possible.
//!
//! The resident process never touches the shell's recycle bin or file dialog code: that
//! loads megabytes that are not released again. It reads the $Recycle.Bin folders itself,
//! and starts a short-lived copy of this exe for emptying ("/E") and icon picking ("/I").
#![no_std]
#![no_main]

use core::cell::{Cell, UnsafeCell};
use core::mem::zeroed;
use core::ptr::{null, null_mut};
use win::*;

const WM_DESTROY: u32 = 0x02;
const WM_SETTINGCHANGE: u32 = 0x1A;
const WM_TIMER: u32 = 0x113;
const WM_TRAY: u32 = 0x8001;
const WM_ICONS_CHANGED: u32 = 0x8002;
const WM_AUTO_EMPTIED: u32 = 0x8003; // wparam: 1 = succeeded, 0 = failed
const WM_LBUTTONDBLCLK: u32 = 0x203;
const WM_RBUTTONUP: u32 = 0x205;

const OPEN: usize = 1;
const EMPTY: usize = 2;
const ABOUT: usize = 3;
const EXIT: usize = 4;
const DOUBLE_CLICK_OPEN: usize = 10;
const DOUBLE_CLICK_EMPTY: usize = 11;
const CONFIRM: usize = 12;
const SOUND: usize = 13;
const PROGRESS: usize = 14;
const TWO_STATES: usize = 15;
const START_WITH_WINDOWS: usize = 16;
const ICON: usize = 20; // 20..=24, one per fill level
const RESET_ICONS: usize = 25;
const AUTO_EMPTY: usize = 30; // 30..=35, one per entry of AUTO_EMPTY_GB
const AUTO_EMPTY_GB: [u32; 6] = [0, 1, 5, 10, 20, 50]; // 0 = never

const fn wide<const N: usize>(s: &str) -> [u16; N] {
    let mut out = [0; N];
    let mut i = 0;
    while i < s.len() {
        assert!(s.as_bytes()[i] < 128, "ASCII only");
        out[i] = s.as_bytes()[i] as u16;
        i += 1;
    }
    out
}

/// Zero-terminated UTF-16 literal.
macro_rules! w {
    ($s:expr) => {{
        static W: [u16; $s.len() + 1] = $crate::wide($s);
        W.as_ptr()
    }};
}

mod icon;
mod setup; // after w!, which it uses
mod win;

/// Fixed-size text buffer, always zero-terminated. Text that does not fit is cut off.
#[derive(Clone, Copy)]
struct Text {
    chars: [u16; 600],
    len: usize,
}

impl Text {
    const fn new() -> Self {
        Text { chars: [0; 600], len: 0 }
    }

    unsafe fn add(mut self, mut s: Wstr) -> Self {
        while *s != 0 && self.len < self.chars.len() - 1 {
            self.chars[self.len] = *s;
            self.len += 1;
            s = s.add(1);
        }
        self.chars[self.len] = 0;
        self
    }

    fn ptr(&self) -> Wstr {
        self.chars.as_ptr()
    }
}

struct App {
    window: Cell<Handle>,
    taskbar_created: Cell<u32>,
    icon: Cell<Handle>,
    in_tray: Cell<bool>,
    menu_open: Cell<bool>,
    ticks: Cell<u32>,
    fingerprint: Cell<u64>,
    items: Cell<u32>,
    bytes: Cell<u64>,
    auto_empty_gb: Cell<u32>, // 0 = never
    auto_emptying: Cell<Option<(u32, u64)>>, // items and bytes being deleted
    folder: UnsafeCell<Text>, // folder of the exe, ends with a backslash
    sid: UnsafeCell<Text>,
}

// SAFETY: every process of this program uses a single thread of its own.
unsafe impl Sync for App {}

static APP: App = App {
    window: Cell::new(null_mut()),
    taskbar_created: Cell::new(0),
    icon: Cell::new(null_mut()),
    in_tray: Cell::new(false),
    menu_open: Cell::new(false),
    ticks: Cell::new(0),
    fingerprint: Cell::new(0),
    items: Cell::new(0),
    bytes: Cell::new(0),
    auto_empty_gb: Cell::new(0),
    auto_emptying: Cell::new(None),
    folder: UnsafeCell::new(Text::new()),
    sid: UnsafeCell::new(Text::new()),
};

#[panic_handler]
fn panic(_: &core::panic::PanicInfo) -> ! {
    unsafe { ExitProcess(101) }
}

unsafe fn in_folder(name: Wstr) -> Text {
    (*APP.folder.get()).add(name)
}

unsafe fn exe_path() -> Text {
    let mut path = Text::new();
    path.len = GetModuleFileNameW(null_mut(), path.chars.as_mut_ptr(), 400) as usize;
    path
}

unsafe fn show_error(text: Wstr) {
    MessageBoxW(null_mut(), text, w!("TrayTrash"), 0x10);
}

// ---- settings ----

unsafe fn setting(key: Wstr, default: i32) -> bool {
    GetPrivateProfileIntW(w!("Configure"), key, default, in_folder(w!("traytrash.ini")).ptr()) != 0
}

unsafe fn save(section: Wstr, key: Wstr, value: Wstr) -> bool {
    WritePrivateProfileStringW(section, key, value, in_folder(w!("traytrash.ini")).ptr()) != 0
}

unsafe fn save_setting(key: Wstr, value: u32) {
    let mut number = [0u16; 16];
    wsprintfW(number.as_mut_ptr(), w!("%u"), value);
    if !save(w!("Configure"), key, number.as_ptr()) {
        show_error(w!("Could not save the setting to traytrash.ini.\nMove TrayTrash to a folder you can write to."));
    }
}

unsafe fn confirm() -> bool {
    setting(w!("RecycleConfirm"), 1)
}
unsafe fn sound() -> bool {
    setting(w!("RecycleSound"), 1)
}
unsafe fn progress() -> bool {
    setting(w!("RecycleProgress"), 1)
}
unsafe fn two_states() -> bool {
    setting(w!("IconsTwoStates"), 0)
}
unsafe fn double_click_opens() -> bool {
    setting(w!("DblClickOpen"), 1)
}

// ---- recycle bin contents ----

unsafe fn read_sid() -> bool {
    let mut token_user = [0usize; 12];
    let mut used = 0;
    // -4 = the current process token, class 1 = TokenUser (starts with a pointer to the SID)
    if NtQueryInformationToken(-4isize as Handle, 1, token_user.as_mut_ptr().cast(), 96, &mut used) < 0 {
        return false;
    }
    let sid = &mut *APP.sid.get();
    let mut out = UnicodeString { length: 0, max_length: 512, buffer: sid.chars.as_mut_ptr() };
    if RtlConvertSidToUnicodeString(&mut out, token_user[0] as Handle, 0) < 0 {
        return false;
    }
    sid.len = out.length as usize / 2;
    true
}

/// Calls `f` with the user's recycle folder on every fixed drive, without trailing backslash,
/// and when that folder last changed. The time is None on FAT and exFAT: those have one shared
/// folder instead of one per user, and do not reliably update its time.
unsafe fn each_bin(mut f: impl FnMut(Text, Option<[u32; 2]>)) {
    let drives = GetLogicalDrives();
    for letter in 0..26u16 {
        if drives >> letter & 1 == 0 {
            continue;
        }
        let root = [b'A' as u16 + letter, b':' as u16, b'\\' as u16, 0];
        // 3 = fixed. Network drives have no bin and can hang; sticks and CDs have none either.
        if GetDriveTypeW(root.as_ptr()) == 3 {
            let shared = Text::new().add(root.as_ptr()).add(w!("$Recycle.Bin"));
            let own = shared.add(w!("\\")).add((*APP.sid.get()).ptr());
            let mut info: FileAttributes = zeroed();
            if GetFileAttributesExW(own.ptr(), 0, &mut info) != 0 {
                f(own, Some(info.written));
            } else {
                f(shared, None);
            }
        }
    }
}

/// Calls `f` for every $I and $R file in a bin.
unsafe fn each_file(bin: &Text, mut f: impl FnMut(&mut FindData)) {
    let mut found: FindData = zeroed();
    let search = FindFirstFileW(bin.add(w!("\\$*")).ptr(), &mut found);
    if search as isize == -1 {
        return;
    }
    loop {
        f(&mut found);
        if FindNextFileW(search, &mut found) == 0 {
            break;
        }
    }
    FindClose(search);
}

/// Changes whenever something enters or leaves a bin. Holds no handle, so drives can be ejected.
unsafe fn fingerprint() -> u64 {
    let mut hash = 1u64;
    let mut mix = |part: u32| hash = (hash ^ part as u64).wrapping_mul(0x100000001B3);
    each_bin(|bin, changed| match changed {
        Some(time) => time.into_iter().for_each(&mut mix),
        None => each_file(&bin, |file| {
            // The random part of the name: $Rxxxxxx
            file.name[1..8].iter().for_each(|&c| mix(c as u32));
        }),
    });
    hash
}

/// Original size of a deleted folder, stored at byte 8 of its $I file.
unsafe fn deleted_folder_size(path: Wstr) -> u64 {
    // GENERIC_READ, share everything, OPEN_EXISTING
    let file = CreateFileW(path, 0x8000_0000, 7, null_mut(), 3, 0, null_mut());
    if file as isize == -1 {
        return 0;
    }
    let mut header = [0u64; 2];
    let mut read = 0;
    let ok = ReadFile(file, header.as_mut_ptr().cast(), 16, &mut read, null_mut());
    CloseHandle(file);
    if ok != 0 && read == 16 { header[1] } else { 0 }
}

/// Every deleted item is a pair: $Ixxxxxx (details) and $Rxxxxxx (the content).
unsafe fn scan() -> (u32, u64) {
    let (mut items, mut bytes) = (0u32, 0u64);
    each_bin(|bin, _| {
        each_file(&bin, |found| {
            if found.name[1] == b'I' as u16 {
                items += 1;
            } else if found.name[1] == b'R' as u16 {
                bytes = bytes.wrapping_add(if found.attributes & 0x10 != 0 {
                    found.name[1] = b'I' as u16;
                    deleted_folder_size(bin.add(w!("\\")).add(found.name.as_ptr()).ptr())
                } else {
                    (found.size_high as u64) << 32 | found.size_low as u64
                });
            }
        });
    });
    (items, bytes)
}

// ---- icons and tray ----

unsafe fn icon_file(level: usize) -> Text {
    in_folder([w!("empty.ico"), w!("25.ico"), w!("50.ico"), w!("75.ico"), w!("full.ico")][level])
}

const ICON_MAX: usize = 64;

/// light: for a light background
unsafe fn load_icon(level: usize, light: bool) -> Handle {
    let size = GetSystemMetrics(49); // SM_CXSMICON
    // IMAGE_ICON, LR_LOADFROMFILE
    let custom = LoadImageW(null_mut(), icon_file(level).ptr(), 1, size, size, 0x10);
    if !custom.is_null() {
        return custom;
    }
    let n = size.clamp(16, ICON_MAX as i32);
    let mut pixels = [0u32; ICON_MAX * ICON_MAX];
    let mask = [0u8; ICON_MAX * ICON_MAX / 8];
    icon::draw(&mut pixels, n as usize, level as i32, light);
    CreateIcon(null_mut(), n, n, 1, 32, mask.as_ptr(), pixels.as_ptr().cast())
}

/// 0 = empty, 1 = 25%, 2 = 50%, 3 = 75%, 4 = full
unsafe fn fill_level(items: u32, bytes: u64) -> usize {
    if items == 0 {
        return 0;
    }
    if two_states() {
        return 4;
    }
    let ini = in_folder(w!("traytrash.ini"));
    let mut full_mb = GetPrivateProfileIntW(w!("History"), w!("MaxFillSizeMB"), 80960, ini.ptr()).max(1) as u64;
    let mb = bytes >> 20;
    // Adaptive: "full" is the largest size seen so far.
    if GetPrivateProfileIntW(w!("Tweak"), w!("NonAdaptiveFillSize"), 1, ini.ptr()) == 0 && mb > full_mb {
        full_mb = mb;
        let mut number = [0u16; 16];
        wsprintfW(number.as_mut_ptr(), w!("%u"), mb as u32);
        save(w!("History"), w!("MaxFillSizeMB"), number.as_ptr());
    }
    1 + (mb * 4 / full_mb).min(3) as usize
}

unsafe fn tray_data() -> NotifyIconData {
    let mut data: NotifyIconData = zeroed();
    data.size = size_of::<NotifyIconData>() as u32;
    data.hwnd = APP.window.get();
    data.id = 1;
    data
}

unsafe fn update_tray() {
    let (items, bytes) = (APP.items.get(), APP.bytes.get());
    let mut data = tray_data();
    data.flags = 7; // NIF_MESSAGE | NIF_ICON | NIF_TIP
    data.callback = WM_TRAY;
    data.icon = load_icon(fill_level(items, bytes), setup::light_taskbar());
    if items == 0 {
        wsprintfW(data.tip.as_mut_ptr(), w!("Recycle Bin: empty"));
    } else {
        let mut size = [0u16; 32];
        StrFormatByteSizeW(bytes as i64, size.as_mut_ptr(), 32);
        let format = if items == 1 { w!("Recycle Bin: %u item, %s") } else { w!("Recycle Bin: %u items, %s") };
        wsprintfW(data.tip.as_mut_ptr(), format, items, size.as_ptr());
    }
    // 1 = NIM_MODIFY, 0 = NIM_ADD. At logon the taskbar may not exist yet; the timer retries.
    let shown = Shell_NotifyIconW(1, &data) != 0 || Shell_NotifyIconW(0, &data) != 0;
    APP.in_tray.set(shown);
    let old = APP.icon.replace(data.icon);
    if !old.is_null() {
        DestroyIcon(old);
    }
}

unsafe fn remove_from_tray() {
    Shell_NotifyIconW(2, &tray_data());
}

unsafe fn over_limit(gb: u32) -> bool {
    gb > 0 && APP.bytes.get() > (gb as u64) << 30
}

unsafe fn empty_if_over_limit() {
    if over_limit(APP.auto_empty_gb.get()) && APP.auto_emptying.get().is_none() {
        // The helper reports back with WM_AUTO_EMPTIED. After a failure, the next try is
        // when the contents of the bin change.
        APP.auto_emptying.set(run_helper(b'A', 7).then_some((APP.items.get(), APP.bytes.get())));
    }
}

unsafe fn auto_emptied(succeeded: bool) {
    let Some((items, bytes)) = APP.auto_emptying.take().filter(|_| succeeded) else { return };
    tick();
    let mut data = tray_data();
    data.flags = 0x10; // NIF_INFO
    data.info_flags = 0x81; // NIIF_INFO | NIIF_RESPECT_QUIET_TIME
    let mut size = [0u16; 32];
    StrFormatByteSizeW(bytes as i64, size.as_mut_ptr(), 32);
    wsprintfW(data.info_title.as_mut_ptr(), w!("Recycle bin emptied"));
    let format = w!("It was over your %u GB limit. Deleted: %u item(s), %s.");
    wsprintfW(data.info.as_mut_ptr(), format, APP.auto_empty_gb.get(), items, size.as_ptr());
    Shell_NotifyIconW(1, &data);
}

unsafe fn tick() {
    let ticks = APP.ticks.get().wrapping_add(1);
    APP.ticks.set(ticks);
    let now = fingerprint();
    if now != APP.fingerprint.replace(now) {
        let (items, bytes) = scan();
        if (items, bytes) != (APP.items.replace(items), APP.bytes.replace(bytes)) {
            update_tray();
            empty_if_over_limit();
        }
    }
    if !APP.in_tray.get() {
        update_tray();
    }
    // Shortly after startup, then now and then for what occasional events left behind.
    if ticks % 30 == 2 {
        release_unused_memory();
    }
}

/// Gives back pages that are not in regular use.
unsafe fn release_unused_memory() {
    SetProcessWorkingSetSize(-1isize as Handle, usize::MAX, usize::MAX);
}

// ---- actions ----

/// flags: 0 = normal, 0x08000000 = no console window. Returns whether it started.
unsafe fn run(mut command: Text, flags: u32) -> bool {
    let mut startup: StartupInfo = zeroed();
    startup.cb = size_of::<StartupInfo>() as u32;
    let mut process: ProcessInfo = zeroed();
    let command_line = command.chars.as_mut_ptr();
    if CreateProcessW(null(), command_line, null_mut(), null_mut(), 0, flags, null_mut(), null(), &startup, &mut process) == 0 {
        show_error(Text::new().add(w!("Could not start:\n")).add(command.ptr()).ptr());
        return false;
    }
    CloseHandle(process.process);
    CloseHandle(process.thread);
    true
}

/// Starts a short-lived copy of this exe.
/// mode: 'E' = empty the bin, 'A' = empty it automatically and report back, 'I' = pick an icon
unsafe fn run_helper(mode: u8, digit: u32) -> bool {
    let argument = [b'"' as u16, b' ' as u16, b'/' as u16, mode as u16, b'0' as u16 + digit as u16, 0];
    run(Text::new().add(w!("\"")).add(exe_path().ptr()).add(argument.as_ptr()), 0)
}

unsafe fn open_bin() {
    let mut windows = [0u16; 260];
    GetWindowsDirectoryW(windows.as_mut_ptr(), 260);
    run(Text::new().add(w!("\"")).add(windows.as_ptr()).add(w!("\\explorer.exe\" shell:RecycleBinFolder")), 0);
}

unsafe fn empty_bin() {
    if APP.items.get() > 0 {
        // SHERB_NOCONFIRMATION = 1, SHERB_NOPROGRESSUI = 2, SHERB_NOSOUND = 4
        run_helper(b'E', !confirm() as u32 | (!progress() as u32) << 1 | (!sound() as u32) << 2);
    }
}

unsafe fn set_auto_empty(gb: u32) {
    if gb > 0 {
        let mut question = [0u16; 1024]; // the most wsprintfW writes
        let now = if over_limit(gb) { w!("\n\nIt holds more than that now, so it will be emptied right away.") } else { w!("") };
        let format = w!("Empty the recycle bin automatically?\n\nWhenever it holds more than %u GB, everything in it will be permanently deleted without asking, including what you deleted last.%s");
        wsprintfW(question.as_mut_ptr(), format, gb, now);
        // MB_YESNO | MB_ICONWARNING | No is the default button. 6 = Yes
        if MessageBoxW(null_mut(), question.as_ptr(), w!("TrayTrash"), 0x134) != 6 {
            return;
        }
    }
    save_setting(w!("AutoEmptyGB"), gb);
    APP.auto_empty_gb.set(gb);
    empty_if_over_limit();
}

unsafe fn act(command: usize) {
    match command {
        OPEN => open_bin(),
        EMPTY => empty_bin(),
        ABOUT => {
            MessageBoxW(
                null_mut(),
                w!(concat!(
                    "TrayTrash ",
                    env!("CARGO_PKG_VERSION"),
                    "\n\nA tiny recycle bin for the system tray.\nFree and open source, MIT license.\n\nInspired by MiniBin by Mike Edward Moras. Not affiliated, contains none of its code."
                )),
                w!("TrayTrash"),
                0x40,
            );
        }
        EXIT => {
            DestroyWindow(APP.window.get());
        }
        DOUBLE_CLICK_OPEN => save_setting(w!("DblClickOpen"), 1),
        DOUBLE_CLICK_EMPTY => save_setting(w!("DblClickOpen"), 0),
        CONFIRM => save_setting(w!("RecycleConfirm"), !confirm() as u32),
        SOUND => save_setting(w!("RecycleSound"), !sound() as u32),
        PROGRESS => save_setting(w!("RecycleProgress"), !progress() as u32),
        TWO_STATES => {
            save_setting(w!("IconsTwoStates"), !two_states() as u32);
            update_tray();
        }
        START_WITH_WINDOWS => setup::set_start_with_windows(&exe_path(), !setup::starts_with_windows()),
        RESET_ICONS => {
            for level in 0..5 {
                DeleteFileW(icon_file(level).ptr());
            }
            update_tray();
        }
        _ if (ICON..ICON + 5).contains(&command) => {
            run_helper(b'I', (command - ICON) as u32);
        }
        _ if (AUTO_EMPTY..AUTO_EMPTY + 6).contains(&command) => set_auto_empty(AUTO_EMPTY_GB[command - AUTO_EMPTY]),
        _ => {}
    }
}

// ---- menu ----

/// Adds an item, with its text taken from traytrash-language.ini when that has one.
unsafe fn add_item(menu: Handle, id: usize, flags: u32, key: Wstr, text: Wstr) {
    let mut label = [0u16; 128];
    let file = in_folder(w!("traytrash-language.ini"));
    GetPrivateProfileStringW(w!("Translate"), key, text, label.as_mut_ptr(), 128, file.ptr());
    AppendMenuW(menu, flags, id, label.as_ptr());
}

unsafe fn icon_bitmap(level: usize) -> Handle {
    let size = GetSystemMetrics(49);
    let mut info: BitmapInfo = zeroed();
    info.size = 40;
    info.width = size;
    info.height = size;
    info.planes = 1;
    info.bit_count = 32;
    let mut bits = null_mut();
    let bitmap = CreateDIBSection(null_mut(), &info, 0, &mut bits, null_mut(), 0);
    let dc = CreateCompatibleDC(null_mut());
    let old = SelectObject(dc, bitmap);
    let icon = load_icon(level, true); // menus are always light
    DrawIconEx(dc, 0, 0, icon, size, size, 0, null_mut(), 3); // DI_NORMAL
    DestroyIcon(icon);
    SelectObject(dc, old);
    DeleteDC(dc);
    bitmap
}

unsafe fn show_menu() {
    const POPUP: u32 = 0x10;
    const SEPARATOR: u32 = 0x800;
    let check = |on: bool| if on { 8 } else { 0 };
    let radio = check;

    let double_click = CreatePopupMenu();
    let opens = double_click_opens();
    add_item(double_click, DOUBLE_CLICK_OPEN, radio(opens), w!("Open"), w!("Open Recycle Bin"));
    add_item(double_click, DOUBLE_CLICK_EMPTY, radio(!opens), w!("Empty"), w!("Empty Recycle Bin"));

    let system = CreatePopupMenu();
    add_item(system, CONFIRM, check(confirm()), w!("Configure_System_Confirm"), w!("Ask First"));
    add_item(system, SOUND, check(sound()), w!("Configure_System_Sound"), w!("Play a Sound"));
    add_item(system, PROGRESS, check(progress()), w!("Configure_System_Progress"), w!("Show Progress"));

    let auto = CreatePopupMenu();
    let labels = [w!("Never"), w!("Above 1 GB"), w!("Above 5 GB"), w!("Above 10 GB"), w!("Above 20 GB"), w!("Above 50 GB")];
    let keys = [w!("Auto_Never"), w!("Auto_1"), w!("Auto_5"), w!("Auto_10"), w!("Auto_20"), w!("Auto_50")];
    for (i, gb) in AUTO_EMPTY_GB.into_iter().enumerate() {
        add_item(auto, AUTO_EMPTY + i, radio(APP.auto_empty_gb.get() == gb), keys[i], labels[i]);
    }

    let icons = CreatePopupMenu();
    add_item(icons, TWO_STATES, check(two_states()), w!("Configure_Icons_TwoState"), w!("Show Only Empty or Full"));
    AppendMenuW(icons, SEPARATOR, 0, null());
    add_item(icons, ICON, 0, w!("Configure_Icons_Empty"), w!("Replace Empty..."));
    add_item(icons, ICON + 1, 0, w!("Configure_Icons_25"), w!("Replace 25%..."));
    add_item(icons, ICON + 2, 0, w!("Configure_Icons_50"), w!("Replace 50%..."));
    add_item(icons, ICON + 3, 0, w!("Configure_Icons_75"), w!("Replace 75%..."));
    add_item(icons, ICON + 4, 0, w!("Configure_Icons_Full"), w!("Replace Full..."));
    let mut previews = [null_mut(); 5];
    for (level, preview) in previews.iter_mut().enumerate() {
        *preview = icon_bitmap(level);
        let mut item: MenuItemInfo = zeroed();
        item.size = size_of::<MenuItemInfo>() as u32;
        item.mask = 0x80; // MIIM_BITMAP
        item.bitmap = *preview;
        SetMenuItemInfoW(icons, (ICON + level) as u32, 0, &item);
    }
    AppendMenuW(icons, SEPARATOR, 0, null());
    add_item(icons, RESET_ICONS, 0, w!("Configure_Reset_Icons"), w!("Restore Built-in Icons"));

    let configure = CreatePopupMenu();
    add_item(configure, double_click as usize, POPUP, w!("Configure_DoubleClick"), w!("On Double-Click"));
    add_item(configure, system as usize, POPUP, w!("Configure_System"), w!("When Emptying"));
    add_item(configure, auto as usize, POPUP, w!("Configure_Auto"), w!("Empty Automatically"));
    add_item(configure, icons as usize, POPUP, w!("Configure_Icons"), w!("Icons"));
    AppendMenuW(configure, SEPARATOR, 0, null());
    let starts = check(setup::starts_with_windows());
    add_item(configure, START_WITH_WINDOWS, starts, w!("Configure_StartWithWindows"), w!("Start with Windows"));
    AppendMenuW(configure, SEPARATOR, 0, null());
    add_item(configure, ABOUT, 0, w!("Configure_About"), w!("About"));

    let menu = CreatePopupMenu();
    add_item(menu, OPEN, 0, w!("Open"), w!("Open Recycle Bin"));
    add_item(menu, EMPTY, (APP.items.get() == 0) as u32, w!("Empty"), w!("Empty Recycle Bin")); // 1 = greyed
    AppendMenuW(menu, SEPARATOR, 0, null());
    add_item(menu, configure as usize, POPUP, w!("Configure"), w!("Settings"));
    AppendMenuW(menu, SEPARATOR, 0, null());
    add_item(menu, EXIT, 0, w!("Exit"), w!("Quit"));

    let window = APP.window.get();
    let mut at = Point { x: 0, y: 0 };
    GetCursorPos(&mut at);
    // Without focus the menu would not close when the user clicks elsewhere.
    SetForegroundWindow(window);
    let chosen = TrackPopupMenu(menu, 0x100, at.x, at.y, 0, window, null_mut()); // TPM_RETURNCMD
    PostMessageW(window, 0, 0, 0);
    DestroyMenu(menu); // destroys the submenus too
    for preview in previews {
        DeleteObject(preview);
    }
    act(chosen as usize);
}

unsafe extern "system" fn window_proc(window: Handle, message: u32, wparam: usize, lparam: isize) -> isize {
    match message {
        WM_TIMER => tick(),
        WM_AUTO_EMPTIED => auto_emptied(wparam == 1),
        // Settings change when the user switches between light and dark.
        WM_ICONS_CHANGED | WM_SETTINGCHANGE => update_tray(),
        WM_TRAY => match lparam as u32 {
            WM_RBUTTONUP if !APP.menu_open.replace(true) => {
                show_menu();
                APP.menu_open.set(false);
                release_unused_memory();
            }
            WM_LBUTTONDBLCLK => {
                if double_click_opens() {
                    open_bin()
                } else {
                    empty_bin()
                }
            }
            _ => {}
        },
        WM_DESTROY => {
            remove_from_tray();
            PostQuitMessage(0);
        }
        // Explorer restarted: put the icon back.
        _ if message == APP.taskbar_created.get() => update_tray(),
        _ => return DefWindowProcW(window, message, wparam, lparam),
    }
    0
}

// ---- helper processes ----

/// Loaded here instead of linked, so the resident process never maps these DLLs.
unsafe fn load(dll: Wstr, name: &core::ffi::CStr) -> unsafe extern "system" fn() -> isize {
    let module = LoadLibraryExW(dll, null_mut(), 0x800); // System32 only
    match GetProcAddress(module, name.as_ptr().cast()) {
        Some(function) => function,
        None => {
            show_error(w!("A Windows component could not be loaded."));
            ExitProcess(1)
        }
    }
}

unsafe fn pick_icon(level: usize) {
    let initialize: unsafe extern "system" fn(Handle, u32) -> i32 =
        core::mem::transmute(load(w!("ole32.dll"), c"CoInitializeEx"));
    let get_open_file_name: unsafe extern "system" fn(*mut OpenFileName) -> i32 =
        core::mem::transmute(load(w!("comdlg32.dll"), c"GetOpenFileNameW"));
    initialize(null_mut(), 2); // apartment threaded
    let mut path = [0u16; 600];
    let mut dialog: OpenFileName = zeroed();
    dialog.size = size_of::<OpenFileName>() as u32;
    dialog.filter = w!("Icon Files\0*.ico\0");
    dialog.file = path.as_mut_ptr();
    dialog.file_len = path.len() as u32;
    // OFN_EXPLORER | OFN_FILEMUSTEXIST | OFN_HIDEREADONLY | OFN_NOCHANGEDIR
    dialog.flags = 0x80000 | 0x1000 | 0x4 | 0x8;
    if get_open_file_name(&mut dialog) == 0 {
        return;
    }
    if CopyFileW(path.as_ptr(), icon_file(level).ptr(), 0) == 0 {
        show_error(w!("Could not copy the icon next to TrayTrash.exe.\nMove TrayTrash to a folder you can write to."));
        return;
    }
    PostMessageW(FindWindowW(w!("TrayTrash"), null()), WM_ICONS_CHANGED, 0, 0);
}

/// Whether this copy was started as the installer, which is the same exe under another name.
fn is_setup(file_name: &[u16]) -> bool {
    file_name.windows(5).any(|part| part == wide::<5>("Setup"))
}

/// Returns the "/E5" style argument as (mode, digit), if there is one.
unsafe fn helper_argument() -> Option<(u8, u32)> {
    let mut p = GetCommandLineW();
    let end = if *p == b'"' as u16 { b'"' } else { b' ' } as u16;
    p = p.add(1);
    while *p != 0 && *p != end {
        p = p.add(1);
    }
    while *p == b'"' as u16 || *p == b' ' as u16 {
        p = p.add(1);
    }
    if *p != b'/' as u16 || *p.add(1) == 0 {
        return None;
    }
    let digit = (*p.add(2) as u32).wrapping_sub(b'0' as u32);
    (digit < 8).then_some((*p.add(1) as u8, digit))
}

#[no_mangle]
unsafe extern "system" fn start() -> ! {
    let folder = &mut *APP.folder.get();
    *folder = exe_path();
    let mut length = folder.len;
    while length > 0 && folder.chars[length - 1] != b'\\' as u16 {
        length -= 1;
    }
    let run_setup = is_setup(&folder.chars[length..folder.len]);
    folder.chars[length] = 0;
    folder.len = length;

    match helper_argument() {
        Some((b'E', flags)) => {
            SHEmptyRecycleBinW(null_mut(), null(), flags);
            ExitProcess(0)
        }
        Some((b'A', flags)) => {
            let succeeded = SHEmptyRecycleBinW(null_mut(), null(), flags) >= 0;
            PostMessageW(FindWindowW(w!("TrayTrash"), null()), WM_AUTO_EMPTIED, succeeded as usize, 0);
            ExitProcess(0)
        }
        Some((b'I', level)) if level < 5 => {
            pick_icon(level as usize);
            ExitProcess(0)
        }
        Some((b'U', _)) => {
            setup::uninstall();
            ExitProcess(0)
        }
        _ if run_setup => {
            setup::install();
            ExitProcess(0)
        }
        _ => {}
    }

    CreateMutexW(null_mut(), 0, w!("TrayTrash"));
    if GetLastError() == 183 {
        ExitProcess(0) // already running
    }
    SetErrorMode(1); // no "insert a disk" pop-ups
    if !read_sid() {
        show_error(w!("Could not read the current user's ID."));
        ExitProcess(1)
    }

    let mut class: WndClass = zeroed_class();
    class.instance = GetModuleHandleW(null());
    class.class_name = w!("TrayTrash");
    RegisterClassW(&class);
    APP.taskbar_created.set(RegisterWindowMessageW(w!("TaskbarCreated")));
    // A hidden normal window: message-only windows do not receive TaskbarCreated.
    let window = CreateWindowExW(0, class.class_name, class.class_name, 0x8000_0000, 0, 0, 0, 0, null_mut(), null_mut(), class.instance, null_mut());
    if window.is_null() {
        show_error(w!("Could not create the TrayTrash window."));
        ExitProcess(1)
    }
    APP.window.set(window);
    APP.auto_empty_gb.set(GetPrivateProfileIntW(w!("Configure"), w!("AutoEmptyGB"), 0, in_folder(w!("traytrash.ini")).ptr()));
    tick();
    let ini = in_folder(w!("traytrash.ini"));
    let seconds = GetPrivateProfileIntW(w!("Tweak"), w!("configUpdateSpeed"), 1, ini.ptr()).clamp(1, 60);
    // Up to 0.3 s late is fine: Windows then wakes the CPU once for several programs.
    SetCoalescableTimer(window, 1, seconds * 1000, null_mut(), 300);

    let mut message: Msg = zeroed();
    while GetMessageW(&mut message, null_mut(), 0, 0) > 0 {
        DispatchMessageW(&message);
    }
    ExitProcess(0)
}

fn zeroed_class() -> WndClass {
    WndClass {
        style: 0,
        wnd_proc: window_proc,
        cls_extra: 0,
        wnd_extra: 0,
        instance: null_mut(),
        icon: null_mut(),
        cursor: null_mut(),
        background: null_mut(),
        menu_name: null(),
        class_name: null(),
    }
}
