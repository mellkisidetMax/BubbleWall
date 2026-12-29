// SPDX-License-Identifier: GPL-3.0-only
//! One temporary surface per display, in virtual desktop coordinates.
use std::time::{Duration, Instant};
use windows::core::*;
use windows::Win32::{
    Foundation::*,
    Graphics::{Dwm::DwmFlush, Gdi::*},
    UI::WindowsAndMessaging::*,
};

struct Pixels {
    w: u32,
    h: u32,
    bgra: Vec<u8>,
}
struct Monitor {
    x: i32,
    y: i32,
    w: i32,
    h: i32,
}

unsafe fn monitors() -> Vec<Monitor> {
    unsafe extern "system" fn visit(_: HMONITOR, _: HDC, r: *mut RECT, data: LPARAM) -> BOOL {
        let list = &mut *(data.0 as *mut Vec<Monitor>);
        let r = *r;
        list.push(Monitor {
            x: r.left,
            y: r.top,
            w: r.right - r.left,
            h: r.bottom - r.top,
        });
        BOOL(1)
    }
    let mut list = Vec::new();
    if !EnumDisplayMonitors(
        None,
        None,
        Some(visit),
        LPARAM(&mut list as *mut _ as isize),
    )
    .as_bool()
    {
        list.clear();
    }
    list
}

fn extent((x, y): (f32, f32), w: f32, h: f32) -> f32 {
    x.abs().max((w - x).abs()).hypot(y.abs().max((h - y).abs()))
}
struct Pane {
    hwnd: HWND,
    dc: HDC,
    bmp: HBITMAP,
    prev: HGDIOBJ,
    size: SIZE,
    bits: *mut u32,
    origin: (f32, f32),
    source: Vec<u8>,
}
impl Drop for Pane {
    fn drop(&mut self) {
        unsafe {
            let _ = DestroyWindow(self.hwnd);
            SelectObject(self.dc, self.prev);
            let _ = DeleteObject(self.bmp.into());
            let _ = DeleteDC(self.dc);
        }
    }
}

impl Pane {
    unsafe fn make(host: HWND, x: i32, y: i32, img: Pixels, click: (i32, i32)) -> Option<Self> {
        let size = SIZE {
            cx: img.w as _,
            cy: img.h as _,
        };
        let at = POINT { x, y };
        let above = GetWindow(host, GW_HWNDPREV).ok()?;
        let mut bi = BITMAPINFO::default();
        bi.bmiHeader = BITMAPINFOHEADER {
            biSize: size_of::<BITMAPINFOHEADER>() as u32,
            biWidth: size.cx,
            biHeight: -size.cy,
            biPlanes: 1,
            biBitCount: 32,
            biCompression: BI_RGB.0,
            ..Default::default()
        };
        let hwnd = CreateWindowExW(
            WS_EX_TOOLWINDOW | WS_EX_LAYERED | WS_EX_TRANSPARENT | WS_EX_NOACTIVATE,
            w!("STATIC"),
            w!("BubbleWall"),
            WS_POPUP | WS_DISABLED,
            at.x,
            at.y,
            size.cx,
            size.cy,
            None,
            None,
            None,
            None,
        )
        .ok()?;
        let dc = CreateCompatibleDC(None);
        if dc.is_invalid() {
            let _ = DestroyWindow(hwnd);
            return None;
        }
        let mut bits = std::ptr::null_mut();
        let Ok(bmp) = CreateDIBSection(Some(dc), &bi, DIB_RGB_COLORS, &mut bits, None, 0) else {
            let _ = DestroyWindow(hwnd);
            let _ = DeleteDC(dc);
            return None;
        };
        let prev = SelectObject(dc, bmp.into());
        let pane = Self {
            hwnd,
            dc,
            bmp,
            prev,
            size,
            bits: bits.cast(),
            origin: ((click.0 - x) as f32, (click.1 - y) as f32),
            source: img.bgra,
        };
        if bits.is_null() || prev.is_invalid() {
            return None;
        }
        std::ptr::copy_nonoverlapping(pane.source.as_ptr(), bits.cast(), pane.source.len());
        pane.alpha(255).ok()?;
        SetWindowPos(
            hwnd,
            Some(above),
            at.x,
            at.y,
            size.cx,
            size.cy,
            SWP_NOACTIVATE | SWP_SHOWWINDOW | SWP_NOOWNERZORDER,
        )
        .ok()?;
        Some(pane)
    }

    fn extent(&self) -> f32 {
        extent(self.origin, self.size.cx as f32, self.size.cy as f32)
    }

    // A single circle in virtual desktop coordinates. Only shade the soft rim.
    unsafe fn reveal(&mut self, r: f32) -> Result<()> {
        const SOFT: f32 = 36.;
        let (cx, cy) = self.origin;
        let w = self.size.cx as usize;
        let pixels = std::slice::from_raw_parts_mut(self.bits, w * self.size.cy as usize);
        let inner = (r - SOFT).max(0.);
        for (y, row) in pixels.chunks_exact_mut(w).enumerate() {
            let dy = y as f32 - cy;
            if dy.abs() >= r {
                continue;
            }
            let outer_x = (r * r - dy * dy).max(0.).sqrt();
            let inner_x = (inner * inner - dy * dy).max(0.).sqrt();
            let bound = |x: f32| x.clamp(0., w as f32) as usize;
            let (l, h) = (bound(cx - inner_x), bound(cx + inner_x));
            row[l..h].fill(0);
            for (a, b) in [(bound(cx - outer_x), l), (h, bound((cx + outer_x).ceil()))] {
                for x in a..b {
                    let dx = x as f32 - cx;
                    let u = (((dx * dx + dy * dy).sqrt() - r + SOFT) / SOFT).clamp(0., 1.);
                    let alpha = (255. * u * u * (3. - 2. * u)).round() as u32;
                    let k = 4 * (y * w + x);
                    let c = |i: usize| (self.source[k + i] as u32 * alpha + 127) / 255;
                    row[x] = c(0) | (c(1) << 8) | (c(2) << 16) | (alpha << 24);
                }
            }
        }
        self.alpha(255)
    }
    unsafe fn alpha(&self, a: u8) -> Result<()> {
        let blend = BLENDFUNCTION {
            BlendOp: AC_SRC_OVER as u8,
            SourceConstantAlpha: a,
            AlphaFormat: AC_SRC_ALPHA as u8,
            ..Default::default()
        };
        UpdateLayeredWindow(
            self.hwnd,
            None,
            None,
            Some(&self.size),
            Some(self.dc),
            Some(&POINT::default()),
            COLORREF(0),
            Some(&blend),
            ULW_ALPHA,
        )
    }
}

// Place transient click-through windows directly above the desktop, below apps.
// Leave Explorer's own windows and their styles alone.
// Ask Explorer for its own desktop surface once, including icon labels.
// No screen capture, files or cache. Never include other applications.
#[link(name = "user32")]
unsafe extern "system" {
    fn PrintWindow(hwnd: HWND, dc: HDC, flags: u32) -> i32;
}
unsafe fn desktop_frame(host: HWND) -> Option<(RECT, Vec<u32>)> {
    let view = FindWindowExW(Some(host), None, w!("SHELLDLL_DefView"), PCWSTR::null()).ok()?;
    let mut rect = RECT::default();
    GetWindowRect(view, &mut rect).ok()?;
    let (w, h) = (rect.right - rect.left, rect.bottom - rect.top);
    if w <= 0 || h <= 0 || w as i64 * h as i64 > 24_000_000 {
        return None;
    }
    let dc = CreateCompatibleDC(None);
    if dc.is_invalid() {
        return None;
    }
    let mut bi = BITMAPINFO::default();
    bi.bmiHeader = BITMAPINFOHEADER {
        biSize: size_of::<BITMAPINFOHEADER>() as _,
        biWidth: w,
        biHeight: -h,
        biPlanes: 1,
        biBitCount: 32,
        ..Default::default()
    };
    let mut bits = std::ptr::null_mut();
    let Ok(bmp) = CreateDIBSection(Some(dc), &bi, DIB_RGB_COLORS, &mut bits, None, 0) else {
        let _ = DeleteDC(dc);
        return None;
    };
    let prev = SelectObject(dc, bmp.into());
    let result = if !prev.is_invalid() && !bits.is_null() && PrintWindow(view, dc, 2) != 0 {
        let _ = GdiFlush();
        let src = std::slice::from_raw_parts(bits.cast::<u32>(), (w * h) as usize);
        if src.iter().any(|v| *v != 0) {
            Some((rect, src.to_vec()))
        } else {
            None
        }
    } else {
        None
    };
    SelectObject(dc, prev);
    let _ = DeleteObject(bmp.into());
    let _ = DeleteDC(dc);
    result
}

unsafe fn prepare(click: (i32, i32)) -> Option<Vec<Pane>> {
    let host = GetShellWindow();
    if host.is_invalid() {
        return None;
    }
    let monitors = monitors();
    let (rect, frame) = desktop_frame(host)?;
    let stride = (rect.right - rect.left) as usize;
    let mut images = vec![];
    for m in monitors {
        if m.w <= 0
            || m.h <= 0
            || m.x < rect.left
            || m.y < rect.top
            || m.x + m.w > rect.right
            || m.y + m.h > rect.bottom
        {
            return None;
        }

        let mut bgra = Vec::with_capacity((m.w * m.h * 4) as usize);
        for y in m.y..m.y + m.h {
            let offset = (y - rect.top) as usize * stride + (m.x - rect.left) as usize;
            let row = &frame[offset..offset + m.w as usize];
            bgra.extend_from_slice(std::slice::from_raw_parts(
                row.as_ptr().cast::<u8>(),
                row.len() * 4,
            ));
        }
        for p in bgra.chunks_exact_mut(4) {
            p[3] = 255;
        }
        images.push((
            m.x,
            m.y,
            Pixels {
                w: m.w as _,
                h: m.h as _,
                bgra,
            },
        ));
    }
    drop(frame);
    if images.is_empty() {
        return None;
    }
    images
        .into_iter()
        .map(|(x, y, img)| Pane::make(host, x, y, img, click))
        .collect()
}

fn ease(t: f32) -> f32 {
    t * (1. + t * (1. - t))
}

// SetWallpaper can return before Explorer has decoded the new picture.
// Keep the outgoing frame opaque until the desktop starts to change.
fn wait_for_desktop(panes: &[Pane]) {
    let started = Instant::now();
    while started.elapsed() < Duration::from_millis(850) {
        std::thread::sleep(Duration::from_millis(55));
        let Some((rect, screen)) = (unsafe { desktop_frame(GetShellWindow()) }) else {
            break;
        };
        let mut changed = 0;
        for pane in panes {
            let mut bounds = RECT::default();
            if unsafe { GetWindowRect(pane.hwnd, &mut bounds) }.is_err() {
                return;
            }
            for ix in 1..=5 {
                for iy in 1..=4 {
                    let x = pane.size.cx * ix / 6;
                    let y = pane.size.cy * iy / 5;
                    let px = bounds.left - rect.left + x;
                    let py = bounds.top - rect.top + y;
                    if px < 0
                        || py < 0
                        || px >= rect.right - rect.left
                        || py >= rect.bottom - rect.top
                    {
                        return;
                    }
                    let current =
                        screen[(py * (rect.right - rect.left) + px) as usize].to_le_bytes();
                    let start = ((pane.size.cx * y + x) * 4) as usize;
                    let previous = &pane.source[start..start + 3];
                    if previous.iter().zip(current).any(|(a, b)| a.abs_diff(b) > 6) {
                        changed += 1;
                    }
                    if changed >= 4 {
                        return;
                    }
                }
            }
        }
    }
}
pub fn apply(
    click: (i32, i32),
    duration: Duration,
    change: impl FnOnce() -> Result<()>,
) -> Result<()> {
    let mut enabled = BOOL(0);
    unsafe {
        let _ = SystemParametersInfoW(
            SPI_GETCLIENTAREAANIMATION,
            0,
            Some(&mut enabled as *mut _ as _),
            Default::default(),
        );
    }
    let panes = if enabled.as_bool() && !duration.is_zero() {
        unsafe { prepare(click) }
    } else {
        None
    };
    if panes.is_some() {
        unsafe {
            let _ = DwmFlush();
        }
    }
    change()?;
    if let Some(mut panes) = panes {
        unsafe {
            let _ = DwmFlush();
        }
        wait_for_desktop(&panes);
        let start = Instant::now();
        let far = panes.iter().map(Pane::extent).fold(0., f32::max) + 36.;
        while start.elapsed() < duration {
            let frame = Instant::now();
            let radius =
                far * ease((start.elapsed().as_secs_f32() / duration.as_secs_f32()).min(1.));
            if panes
                .iter_mut()
                .any(|p| unsafe { p.reveal(radius).is_err() })
            {
                break;
            }
            std::thread::sleep(Duration::from_millis(11).saturating_sub(frame.elapsed()));
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn crosses_left_display() {
        // Origin at (300, 150), display starts at (-900, -283).
        let far = extent((1200., 433.), 900., 1440.);
        assert!((far - 1200_f32.hypot(1007.)).abs() < 0.01);
        assert_eq!(extent((3., 4.), 6., 8.), 5.);
    }
    #[test]
    fn radius_never_reverses() {
        assert_eq!(ease(0.), 0.);
        assert_eq!(ease(1.), 1.);
        for i in 1..=1000 {
            assert!(ease(i as f32 / 1000.) >= ease((i - 1) as f32 / 1000.));
        }
    }
}
