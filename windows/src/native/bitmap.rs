use super::*;
use tiny_skia::Pixmap;

/// Reuse one top-down 32-bit DIB for the lifetime of a particular face size.
/// The DC and its selected bitmap are owned by the UI thread.
pub(super) struct Bitmap {
    pub(super) dc: HDC,
    bitmap: HBITMAP,
    previous: HGDIOBJ,
    bits: *mut u8,
    pub size: SIZE,
}

impl Bitmap {
    pub fn new(width: i32, height: i32) -> Result<Self> {
        let info = BITMAPINFO {
            bmiHeader: BITMAPINFOHEADER {
                biSize: size_of::<BITMAPINFOHEADER>() as u32,
                biWidth: width,
                biHeight: -height,
                biPlanes: 1,
                biBitCount: 32,
                biCompression: BI_RGB,
                ..Default::default()
            },
            ..Default::default()
        };
        let mut bits = null_mut();
        // SAFETY: info is a fully initialized BI_RGB header. The system owns
        // the backing allocation until DeleteObject, after deselection in Drop.
        unsafe {
            let dc = CreateCompatibleDC(null_mut());
            ensure!(!dc.is_null(), "Could not create the clock's device context");
            let bitmap = CreateDIBSection(dc, &info, DIB_RGB_COLORS, &mut bits, null_mut(), 0);
            if bitmap.is_null() {
                DeleteDC(dc);
                bail!("Could not allocate the clock bitmap");
            }
            let previous = SelectObject(dc, bitmap);
            if previous.is_null() {
                DeleteObject(bitmap);
                DeleteDC(dc);
                bail!("Could not select the clock bitmap");
            }
            Ok(Self {
                dc,
                bitmap,
                previous,
                bits: bits.cast(),
                size: SIZE {
                    cx: width,
                    cy: height,
                },
            })
        }
    }

    pub fn present(&mut self, handle: HWND, origin: Position, pixels: &Pixmap) -> Result<()> {
        let dest = POINT {
            x: origin.x,
            y: origin.y,
        };
        let blend = BLENDFUNCTION {
            BlendOp: AC_SRC_OVER as u8,
            BlendFlags: 0,
            SourceConstantAlpha: 255,
            AlphaFormat: AC_SRC_ALPHA as u8,
        };
        let data = pixels.data();
        ensure!(
            data.len() == self.size.cx as usize * self.size.cy as usize * 4,
            "Invalid bitmap size"
        );
        // SAFETY: BGRA DIB rows are naturally DWORD-aligned. The size check
        // above guarantees an exact fit, and UpdateLayeredWindow copies them.
        unsafe {
            std::ptr::copy_nonoverlapping(data.as_ptr(), self.bits, data.len());
            check(UpdateLayeredWindow(
                handle,
                null_mut(),
                &dest,
                &self.size,
                self.dc,
                &POINT::default(),
                0,
                &blend,
                ULW_ALPHA,
            ))
        }
    }
}

impl Drop for Bitmap {
    fn drop(&mut self) {
        unsafe {
            SelectObject(self.dc, self.previous);
            DeleteObject(self.bitmap);
            DeleteDC(self.dc);
        }
    }
}
