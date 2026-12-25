#[path = "src/icon.rs"]
mod icon;

/// Blue tile with a white bin: visible on light and dark backgrounds. 0xAARRGGBB, top row first.
fn app_icon(n: usize) -> Vec<u32> {
    let bin = n * 3 / 4;
    let mut drawing = vec![0; bin * bin];
    icon::draw(&mut drawing, bin, 2, false);
    let radius = n as f32 / 5.0;
    let edge = (n - bin) / 2;
    let mut out = vec![0; n * n];
    for (i, pixel) in out.iter_mut().enumerate() {
        let (x, y) = (i % n, i / n);
        let past = |v: usize| {
            let v = v as f32 + 0.5;
            (radius - v).max(v - (n as f32 - radius)).max(0.0)
        };
        let cover = (radius + 0.5 - past(x).hypot(past(y))).clamp(0.0, 1.0);
        let inside = (edge..edge + bin).contains(&x) && (edge..edge + bin).contains(&y);
        let top = if inside { drawing[(y - edge) * bin + x - edge] } else { 0 };
        let blend = |shift: u32| {
            let (new, old) = (top >> shift & 255, 0x0F548Cu32 >> shift & 255);
            (new * (top >> 24) + old * (255 - (top >> 24))) / 255 << shift
        };
        *pixel = ((cover * 255.0) as u32) << 24 | blend(16) | blend(8) | blend(0);
    }
    out
}

/// Appends one entry in the .res format that link.exe reads.
fn add_resource(res: &mut Vec<u8>, kind: u16, id: u16, data: &[u8]) {
    res.extend((data.len() as u32).to_le_bytes());
    res.extend(32u32.to_le_bytes()); // header size
    for part in [0xFFFF, kind, 0xFFFF, id, 0, 0, 0x1010, 0x409, 0, 0, 0, 0] {
        res.extend(u16::to_le_bytes(part));
    }
    res.extend(data);
    res.resize(res.len().next_multiple_of(4), 0);
}

fn icon_resources() -> Vec<u8> {
    let mut res = Vec::new();
    add_resource(&mut res, 0, 0, &[]);
    let sizes = [16usize, 20, 24, 32, 48, 64];
    let mut group: Vec<u8> = [0u16, 1, sizes.len() as u16].iter().flat_map(|v| v.to_le_bytes()).collect();
    for (i, n) in sizes.into_iter().enumerate() {
        let mut image: Vec<u8> = Vec::new();
        for v in [40, n as u32, 2 * n as u32, 32 << 16 | 1, 0, 0, 0, 0, 0, 0] {
            image.extend(v.to_le_bytes());
        }
        for row in app_icon(n).chunks(n).rev() {
            image.extend(row.iter().flat_map(|p| p.to_le_bytes()));
        }
        image.resize(image.len() + n.div_ceil(32) * 4 * n, 0); // unused 1-bit mask
        let id = i as u16 + 1;
        group.extend([n as u8, n as u8, 0, 0, 1, 0, 32, 0]);
        group.extend((image.len() as u32).to_le_bytes());
        group.extend(id.to_le_bytes());
        add_resource(&mut res, 3, id, &image); // 3 = RT_ICON
    }
    add_resource(&mut res, 14, 1, &group); // 14 = RT_GROUP_ICON
    res
}

fn main() {
    let dir = std::env::var("CARGO_MANIFEST_DIR").unwrap();
    let res = std::env::var("OUT_DIR").unwrap() + "\\icon.res";
    std::fs::write(&res, icon_resources()).unwrap();
    // No C runtime startup: it would only add code and private memory. The two static
    // libraries just supply memcpy, memset and __chkstk, which rustc emits calls to.
    for arg in [
        "/ENTRY:start",
        "/SUBSYSTEM:WINDOWS",
        "/NODEFAULTLIB",
        "libvcruntime.lib",
        "libcmt.lib",
        "/MANIFEST:EMBED",
        &format!("/MANIFESTINPUT:{dir}\\app.manifest"),
        &res,
    ] {
        println!("cargo:rustc-link-arg-bins={arg}");
    }
    println!("cargo:rerun-if-changed=app.manifest");
    println!("cargo:rerun-if-changed=build.rs");
    println!("cargo:rerun-if-changed=src/icon.rs");
}
