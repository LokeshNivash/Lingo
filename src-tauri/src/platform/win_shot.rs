//! Windows area capture (GDI) + on-device OCR (Windows.Media.Ocr). Pixels live in memory only.
//! Windows OCR only reads languages with an installed OCR pack; Indic scripts usually have none.
use super::Target;
use windows::{
    Graphics::Imaging::{BitmapPixelFormat, SoftwareBitmap},
    Media::Ocr::OcrEngine,
    Storage::Streams::DataWriter,
    Win32::Graphics::Gdi::{
        BitBlt, CreateCompatibleBitmap, CreateCompatibleDC, DeleteDC, DeleteObject, GetDC, GetDIBits, ReleaseDC, SelectObject, BITMAPINFO,
        BITMAPINFOHEADER, BI_RGB, DIB_RGB_COLORS, SRCCOPY,
    },
};

pub struct Image {
    w: i32,
    h: i32,
    bgra: Vec<u8>,
}

/// Grab a rectangle given in overlay CSS pixels (display-relative); converted to physical pixels.
pub fn grab(t: &Target, x: f64, y: f64, w: f64, h: f64) -> Option<Image> {
    let s = t.scale;
    let (px, py, pw, ph) = (t.ox + (x * s) as i32, t.oy + (y * s) as i32, (w * s) as i32, (h * s) as i32);
    if pw <= 0 || ph <= 0 {
        return None;
    }
    unsafe {
        let screen = GetDC(None);
        let mem = CreateCompatibleDC(Some(screen));
        let bmp = CreateCompatibleBitmap(screen, pw, ph);
        let old = SelectObject(mem, bmp.into());
        let copied = BitBlt(mem, 0, 0, pw, ph, Some(screen), px, py, SRCCOPY).is_ok();
        let mut bi = BITMAPINFO {
            bmiHeader: BITMAPINFOHEADER {
                biSize: std::mem::size_of::<BITMAPINFOHEADER>() as u32,
                biWidth: pw,
                biHeight: -ph, // top-down
                biPlanes: 1,
                biBitCount: 32,
                biCompression: BI_RGB.0,
                ..Default::default()
            },
            ..Default::default()
        };
        let mut bgra = vec![0u8; (pw * ph * 4) as usize];
        let rows = GetDIBits(mem, bmp, 0, ph as u32, Some(bgra.as_mut_ptr() as *mut _), &mut bi, DIB_RGB_COLORS);
        SelectObject(mem, old);
        let _ = DeleteObject(bmp.into());
        let _ = DeleteDC(mem);
        ReleaseDC(None, screen);
        (copied && rows > 0).then_some(Image { w: pw, h: ph, bgra })
    }
}

impl Image {
    pub fn ocr(&self) -> Option<String> {
        let engine = OcrEngine::TryCreateFromUserProfileLanguages().ok()?;
        let writer = DataWriter::new().ok()?;
        writer.WriteBytes(&self.bgra).ok()?;
        let buf = writer.DetachBuffer().ok()?;
        let bmp = SoftwareBitmap::CreateCopyFromBuffer(&buf, BitmapPixelFormat::Bgra8, self.w, self.h).ok()?;
        let t = engine.RecognizeAsync(&bmp).ok()?.join().ok()?.Text().ok()?.to_string();
        (!t.trim().is_empty()).then_some(t)
    }

    /// Minimal PNG (stored deflate blocks, no compression): avoids an image-codec dependency.
    pub fn png(&self) -> Option<Vec<u8>> {
        let (w, h) = (self.w as usize, self.h as usize);
        let mut raw = Vec::with_capacity(h * (w * 3 + 1));
        for row in self.bgra.chunks(w * 4) {
            raw.push(0); // filter: none
            for px in row.chunks(4) {
                raw.extend_from_slice(&[px[2], px[1], px[0]]);
            }
        }
        let mut z = vec![0x78, 0x01];
        let mut chunks = raw.chunks(65535).peekable();
        while let Some(c) = chunks.next() {
            z.push(chunks.peek().is_none() as u8);
            z.extend_from_slice(&(c.len() as u16).to_le_bytes());
            z.extend_from_slice(&(!(c.len() as u16)).to_le_bytes());
            z.extend_from_slice(c);
        }
        let (mut a, mut b) = (1u32, 0u32);
        for &v in &raw {
            a = (a + v as u32) % 65521;
            b = (b + a) % 65521;
        }
        z.extend_from_slice(&((b << 16) | a).to_be_bytes());
        let mut out = vec![0x89, b'P', b'N', b'G', 0x0D, 0x0A, 0x1A, 0x0A];
        let mut ihdr = Vec::new();
        ihdr.extend_from_slice(&(w as u32).to_be_bytes());
        ihdr.extend_from_slice(&(h as u32).to_be_bytes());
        ihdr.extend_from_slice(&[8, 2, 0, 0, 0]); // 8-bit RGB
        chunk(&mut out, b"IHDR", &ihdr);
        chunk(&mut out, b"IDAT", &z);
        chunk(&mut out, b"IEND", &[]);
        Some(out)
    }
}

fn chunk(out: &mut Vec<u8>, ty: &[u8; 4], data: &[u8]) {
    out.extend_from_slice(&(data.len() as u32).to_be_bytes());
    out.extend_from_slice(ty);
    out.extend_from_slice(data);
    let mut crc = 0xFFFF_FFFFu32;
    for &byte in ty.iter().chain(data) {
        crc ^= byte as u32;
        for _ in 0..8 {
            crc = if crc & 1 != 0 { (crc >> 1) ^ 0xEDB8_8320 } else { crc >> 1 };
        }
    }
    out.extend_from_slice(&(!crc).to_be_bytes());
}
