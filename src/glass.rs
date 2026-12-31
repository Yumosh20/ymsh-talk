//! Liquid Glass im Overlay. Windows kann seinen Live-Blur nur als Rechteck zeichnen, deshalb
//! wird beim Einblenden das Bild dahinter klein aufgenommen; das Overlay formt daraus die Linse.
//! Das Bild bleibt im Arbeitsspeicher und wird nirgends gespeichert. Am Mac macht das die Vibrancy.

/// Bildschirmausschnitt (physische Pixel) verkleinert als RGBA.
#[cfg(windows)]
pub fn behind(x: i32, y: i32, w: i32, h: i32, out_w: i32, out_h: i32) -> Option<Vec<u8>> {
    use core::ffi::c_void;
    #[repr(C)]
    struct Header {
        size: u32,
        width: i32,
        height: i32,
        planes: u16,
        bits: u16,
        rest: [u32; 6],
    }
    #[link(name = "user32")]
    extern "system" {
        fn GetDC(window: *mut c_void) -> *mut c_void;
        fn ReleaseDC(window: *mut c_void, dc: *mut c_void) -> i32;
    }
    #[link(name = "gdi32")]
    extern "system" {
        fn CreateCompatibleDC(dc: *mut c_void) -> *mut c_void;
        fn CreateCompatibleBitmap(dc: *mut c_void, w: i32, h: i32) -> *mut c_void;
        fn SelectObject(dc: *mut c_void, object: *mut c_void) -> *mut c_void;
        fn SetStretchBltMode(dc: *mut c_void, mode: i32) -> i32;
        fn StretchBlt(to: *mut c_void, x: i32, y: i32, w: i32, h: i32, from: *mut c_void, sx: i32, sy: i32, sw: i32, sh: i32, op: u32) -> i32;
        fn GetDIBits(dc: *mut c_void, bitmap: *mut c_void, start: u32, lines: u32, bits: *mut u8, info: *mut Header, usage: u32) -> i32;
        fn DeleteObject(object: *mut c_void) -> i32;
        fn DeleteDC(dc: *mut c_void) -> i32;
    }
    let mut pixels = vec![0u8; (out_w * out_h * 4) as usize];
    unsafe {
        let screen = GetDC(std::ptr::null_mut());
        let memory = CreateCompatibleDC(screen);
        let bitmap = CreateCompatibleBitmap(screen, out_w, out_h);
        let previous = SelectObject(memory, bitmap);
        SetStretchBltMode(memory, 4); // HALFTONE: mittelt beim Verkleinern
        let copied = StretchBlt(memory, 0, 0, out_w, out_h, screen, x, y, w, h, 0x00CC_0020);
        SelectObject(memory, previous);
        // Negative Höhe: Zeilen von oben nach unten.
        let mut header = Header { size: 40, width: out_w, height: -out_h, planes: 1, bits: 32, rest: [0; 6] };
        let lines = GetDIBits(memory, bitmap, 0, out_h as u32, pixels.as_mut_ptr(), &mut header, 0);
        DeleteObject(bitmap);
        DeleteDC(memory);
        ReleaseDC(std::ptr::null_mut(), screen);
        if copied == 0 || lines == 0 {
            return None;
        }
    }
    for p in pixels.chunks_exact_mut(4) {
        p.swap(0, 2);
        p[3] = 255;
    }
    Some(pixels)
}

#[cfg(not(windows))]
pub fn behind(_: i32, _: i32, _: i32, _: i32, _: i32, _: i32) -> Option<Vec<u8>> {
    None
}
