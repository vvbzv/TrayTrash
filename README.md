<div align="center">
  <img src="docs/logo.svg" width="112" alt="TrayTrash logo: a white bin on a blue tile">
  <h1>TrayTrash</h1>
  <p>A tiny recycle bin for the Windows system tray, written in Rust.<br>
  One small exe that normally uses well under 1 MB of memory.</p>
  <p><a href="https://github.com/vvbzv/TrayTrash/releases/latest"><b>Download for Windows</b></a></p>
  <img src="docs/icons.png" width="479" alt="TrayTrash menu with the icons for an empty, 25%, 50%, 75% and full bin">
</div>

## Features

- Shows how full the recycle bin is, with the item count and size when you point at it
- Open or empty the bin from the tray menu, or with a double-click
- Can empty the bin automatically above a size limit, and tells you when it did (off by default)
- Follows the light or dark taskbar, or uses your own `.ico` files
- Can start with Windows

## Install

Download `TrayTrash-Setup.exe` from the
[Releases page](https://github.com/vvbzv/TrayTrash/releases/latest) and run it. It needs 64-bit Windows, and
no administrator rights. Windows may warn about an unknown publisher, because the file is not
signed.

If you do not see the bin after installing, click the `^` arrow on the taskbar and drag it out.
To remove it, use Settings > Apps.

<img src="docs/setup.png" width="398" alt="Setup window with a Start with Windows checkbox">

## Automatic emptying

Right-click the bin > Settings > Empty Automatically. **Above the limit, everything in the
recycle bin is permanently deleted without asking**, including what you deleted last.

<img src="docs/menu.png" width="449" alt="Empty Automatically menu: never, or above 1, 5, 10, 20 or 50 GB">

## Settings file

Settings are in `traytrash.ini`, next to the exe. These are only in the file; restart TrayTrash
after changing them:

```ini
[Configure]
; Any whole number of GB, 0 = never
AutoEmptyGB=15

[Tweak]
; Seconds between checks, 1 to 60
configUpdateSpeed=1

[History]
; Size at which the icon shows a full bin
MaxFillSizeMB=80960
```

Only fixed drives are counted: not USB sticks or network drives.

## Build

Needs [Rust](https://rustup.rs) with the Visual Studio C++ build tools.

```
cargo build --release
```

The installer is the same exe under another name: copy `target\release\TrayTrash.exe` to
`TrayTrash-Setup.exe`.

## Credits

Inspired by MiniBin by Mike Edward Moras. Not affiliated, and contains none of its code.
The idea for automatic emptying comes from [NanoBin](https://github.com/Weegley/NanoBin).

## License

[MIT](LICENSE)
