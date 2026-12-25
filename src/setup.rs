//! Start with Windows, install and uninstall. All for the current user, so no administrator
//! rights are needed.

use crate::win::*;
use crate::{exe_path, icon_file, in_folder, load, run, show_error, Text, APP};
use core::ffi::c_void;
use core::mem::{transmute, zeroed};
use core::ptr::{null, null_mut};

const HKCU: Handle = 0x8000_0001u32 as i32 as isize as Handle;

fn run_key() -> Wstr {
    w!("Software\\Microsoft\\Windows\\CurrentVersion\\Run")
}
/// Where Windows notes what was switched off in Task Manager. First byte odd = off.
fn approved_key() -> Wstr {
    w!("Software\\Microsoft\\Windows\\CurrentVersion\\Explorer\\StartupApproved\\Run")
}
fn uninstall_key() -> Wstr {
    w!("Software\\Microsoft\\Windows\\CurrentVersion\\Uninstall\\TrayTrash")
}
fn name() -> Wstr {
    w!("TrayTrash")
}

/// Whether the taskbar uses the light theme.
pub unsafe fn light_taskbar() -> bool {
    let (mut value, mut size) = (0u32, 4);
    let key = w!("Software\\Microsoft\\Windows\\CurrentVersion\\Themes\\Personalize");
    // 0x10 = RRF_RT_REG_DWORD
    RegGetValueW(HKCU, key, w!("SystemUsesLightTheme"), 0x10, null_mut(), (&raw mut value).cast(), &mut size);
    value != 0
}

pub unsafe fn starts_with_windows() -> bool {
    // 2 = RRF_RT_REG_SZ
    if RegGetValueW(HKCU, run_key(), name(), 2, null_mut(), null_mut(), null_mut()) != 0 {
        return false;
    }
    let (mut approved, mut size) = ([0u8; 12], 12);
    // 8 = RRF_RT_REG_BINARY
    RegGetValueW(HKCU, approved_key(), name(), 8, null_mut(), approved.as_mut_ptr().cast(), &mut size);
    approved[0] & 1 == 0
}

unsafe fn set_text(key: Wstr, value: Wstr, text: &Text) -> bool {
    RegSetKeyValueW(HKCU, key, value, 1, text.ptr().cast(), (text.len as u32 + 1) * 2) == 0
}

pub unsafe fn set_start_with_windows(exe: &Text, on: bool) {
    RegDeleteKeyValueW(HKCU, approved_key(), name());
    if !on {
        RegDeleteKeyValueW(HKCU, run_key(), name());
    } else if !set_text(run_key(), name(), &quoted(exe)) {
        show_error(w!("Could not turn on starting with Windows."));
    }
}

unsafe fn quoted(path: &Text) -> Text {
    Text::new().add(w!("\"")).add(path.ptr()).add(w!("\""))
}

/// A path below a folder that Windows keeps in an environment variable.
unsafe fn below(variable: Wstr, path: Wstr) -> Text {
    let mut folder = [0u16; 300];
    let length = GetEnvironmentVariableW(variable, folder.as_mut_ptr(), 300);
    if length == 0 || length >= 300 {
        show_error(w!("Could not find your Windows profile folder."));
        ExitProcess(1)
    }
    Text::new().add(folder.as_ptr()).add(path)
}

unsafe fn install_folder() -> Text {
    below(w!("LOCALAPPDATA"), w!("\\Programs\\TrayTrash"))
}

unsafe fn shortcut_file() -> Text {
    below(w!("APPDATA"), w!("\\Microsoft\\Windows\\Start Menu\\Programs\\TrayTrash.lnk"))
}

/// Closes a running TrayTrash and waits until its exe is no longer in use.
unsafe fn close_running() {
    let window = FindWindowW(name(), null());
    if window.is_null() {
        return;
    }
    let mut id = 0;
    GetWindowThreadProcessId(window, &mut id);
    let process = OpenProcess(0x10_0000, 0, id); // SYNCHRONIZE
    PostMessageW(window, 0x10, 0, 0); // WM_CLOSE
    WaitForSingleObject(process, 5000);
    CloseHandle(process);
}

/// Asks to install. Returns None when cancelled, else whether to start with Windows.
unsafe fn ask(start_checked: bool) -> Option<bool> {
    let task_dialog: unsafe extern "system" fn(*const TaskDialogConfig, *mut i32, *mut i32, *mut i32) -> i32 =
        transmute(load(w!("comctl32.dll"), c"TaskDialogIndirect"));
    let button = TaskDialogButton { id: 100, text: w!("Install") };
    let mut dialog: TaskDialogConfig = zeroed();
    dialog.size = size_of::<TaskDialogConfig>() as u32;
    dialog.instance = GetModuleHandleW(null());
    dialog.flags = 0x8 | if start_checked { 0x100 } else { 0 }; // allow Esc | checkbox ticked
    dialog.common_buttons = 8; // Cancel
    dialog.title = w!("TrayTrash Setup");
    dialog.icon = 1 as Wstr; // resource 1 of this exe
    dialog.heading = w!("Install TrayTrash?");
    dialog.content = w!("A small recycle bin next to the clock.\n\nIf you do not see it after installing, click the ^ arrow on the taskbar and drag the bin out.");
    dialog.button_count = 1;
    dialog.buttons = &button;
    dialog.checkbox = w!("Start with Windows");
    let (mut pressed, mut checked) = (0, 0);
    if task_dialog(&dialog, &mut pressed, null_mut(), &mut checked) < 0 {
        show_error(w!("Could not show the setup window."));
    }
    (pressed == 100).then_some(checked != 0)
}

pub unsafe fn install() {
    let folder = install_folder();
    let exe = folder.add(w!("\\TrayTrash.exe"));
    let mut info: FileAttributes = zeroed();
    let update = GetFileAttributesExW(exe.ptr(), 0, &mut info) != 0;
    let Some(start) = ask(!update || starts_with_windows()) else { return };

    close_running();
    CreateDirectoryW(below(w!("LOCALAPPDATA"), w!("\\Programs")).ptr(), null_mut());
    CreateDirectoryW(folder.ptr(), null_mut());
    if CopyFileW(exe_path().ptr(), exe.ptr(), 0) == 0 {
        show_error(Text::new().add(w!("Could not write:\n")).add(exe.ptr()).ptr());
        return;
    }
    // CopyFile also copies the "downloaded file" mark, which would ask for permission at every logon.
    DeleteFileW(exe.add(w!(":Zone.Identifier")).ptr());

    set_start_with_windows(&exe, start);
    // Entry in Settings > Apps
    let key = uninstall_key();
    let listed = set_text(key, w!("DisplayName"), &Text::new().add(w!("TrayTrash")))
        && set_text(key, w!("DisplayVersion"), &Text::new().add(w!(env!("CARGO_PKG_VERSION"))))
        && set_text(key, w!("DisplayIcon"), &exe)
        && set_text(key, w!("InstallLocation"), &folder)
        && set_text(key, w!("UninstallString"), &quoted(&exe).add(w!(" /U0")));
    for value in [w!("NoModify"), w!("NoRepair")] {
        RegSetKeyValueW(HKCU, key, value, 4, (&raw const ONE).cast(), 4);
    }
    if !listed || !create_shortcut(&exe) {
        show_error(w!("Installed, but the Start menu or Settings > Apps entry could not be made."));
    }
    run(quoted(&exe), 0);
}

static ONE: u32 = 1;

unsafe fn create_shortcut(exe: &Text) -> bool {
    type Method<A> = unsafe extern "system" fn(*mut c_void, A) -> i32;
    /// COM method number `index` of an object.
    unsafe fn method<A>(object: *mut c_void, index: usize) -> Method<A> {
        let table = *object.cast::<*const Method<A>>();
        *table.add(index)
    }
    let initialize: unsafe extern "system" fn(Handle, u32) -> i32 = transmute(load(w!("ole32.dll"), c"CoInitializeEx"));
    let create: unsafe extern "system" fn(*const Guid, Handle, u32, *const Guid, *mut *mut c_void) -> i32 =
        transmute(load(w!("ole32.dll"), c"CoCreateInstance"));
    const COM: [u8; 8] = [0xC0, 0, 0, 0, 0, 0, 0, 0x46];
    let shell_link = Guid(0x00021401, 0, 0, COM);
    let i_shell_link = Guid(0x000214F9, 0, 0, COM);
    let i_persist_file = Guid(0x0000010B, 0, 0, COM);

    initialize(null_mut(), 2); // apartment threaded
    let mut link = null_mut();
    if create(&shell_link, null_mut(), 1, &i_shell_link, &mut link) < 0 {
        return false;
    }
    method::<Wstr>(link, 20)(link, exe.ptr()); // IShellLinkW::SetPath
    let query: unsafe extern "system" fn(*mut c_void, *const Guid, *mut *mut c_void) -> i32 =
        transmute(method::<Wstr>(link, 0));
    let mut file = null_mut();
    if query(link, &i_persist_file, &mut file) < 0 {
        return false;
    }
    let save: unsafe extern "system" fn(*mut c_void, Wstr, i32) -> i32 = transmute(method::<Wstr>(file, 6));
    // Not released: the process ends right after this.
    save(file, shortcut_file().ptr(), 1) >= 0
}

pub unsafe fn uninstall() {
    // MB_YESNO | MB_ICONQUESTION, 6 = Yes
    if MessageBoxW(null_mut(), w!("Remove TrayTrash and its settings?\n\nFiles in your recycle bin are not touched."), w!("TrayTrash"), 0x24) != 6 {
        return;
    }
    close_running();
    set_start_with_windows(&Text::new(), false);
    RegDeleteTreeW(HKCU, uninstall_key());
    DeleteFileW(shortcut_file().ptr());

    // Only our own files, and only in the install folder, wherever this copy was started from.
    let folder = install_folder();
    *APP.folder.get() = folder.add(w!("\\"));
    DeleteFileW(in_folder(w!("traytrash.ini")).ptr());
    DeleteFileW(in_folder(w!("traytrash-language.ini")).ptr());
    for level in 0..5 {
        DeleteFileW(icon_file(level).ptr());
    }
    // A running exe cannot delete itself, so cmd does it two seconds later. "rd" without /s
    // leaves the folder alone if anything else is in it.
    let mut windows = [0u16; 260];
    GetWindowsDirectoryW(windows.as_mut_ptr(), 260);
    let command = Text::new()
        .add(w!("\""))
        .add(windows.as_ptr())
        .add(w!("\\System32\\cmd.exe\" /d /c cd /d \"%SystemRoot%\" & ping -n 3 127.0.0.1 >nul & del \""))
        .add(in_folder(w!("TrayTrash.exe")).ptr())
        .add(w!("\" & rd \""))
        .add(folder.ptr())
        .add(w!("\""));
    run(command, 0x0800_0000); // CREATE_NO_WINDOW
}
