// SPDX-License-Identifier: GPL-3.0-only
#![windows_subsystem = "windows"]
mod reveal;
use std::{path::PathBuf, time::Duration};
use windows::{
    core::*,
    Win32::{
        Foundation::*,
        System::{Com::*, Threading::CreateMutexW},
        UI::{HiDpi::*, Shell::*, WindowsAndMessaging::*},
    },
};

fn choose() -> Result<Option<PathBuf>> {
    unsafe {
        let picker: IFileOpenDialog =
            CoCreateInstance(&FileOpenDialog, None, CLSCTX_INPROC_SERVER)?;
        picker.SetTitle(w!("BubbleWall · Elige tu fondo / Choose wallpaper"))?;
        picker.SetOptions(
            FOS_FORCEFILESYSTEM | FOS_FILEMUSTEXIST | FOS_NOCHANGEDIR | FOS_DONTADDTORECENT,
        )?;
        picker.SetFileTypes(&[Common::COMDLG_FILTERSPEC {
            pszName: w!("Imágenes / Images"),
            pszSpec: w!("*.jpg;*.jpeg;*.png;*.bmp"),
        }])?;
        if let Err(e) = picker.Show(None) {
            if e.code() == HRESULT::from_win32(ERROR_CANCELLED.0) {
                return Ok(None);
            }
            return Err(e);
        }
        let path = picker.GetResult()?.GetDisplayName(SIGDN_FILESYSPATH)?;
        let value = path.to_string();
        CoTaskMemFree(Some(path.0.cast()));
        Ok(Some(PathBuf::from(value?)))
    }
}

fn run() -> Result<()> {
    let mut args = std::env::args_os().skip(1);
    let mut pos = None;
    let mut duration = 920u64;
    let mut path = None;
    let usage = || {
        Error::new(
            E_INVALIDARG,
            "BubbleWall [--from X Y] [--duration 0..3000] [image.jpg | image.png | image.bmp]",
        )
    };
    while let Some(arg) = args.next() {
        match arg.to_str() {
            Some("--from") => {
                let mut coord = || {
                    args.next()
                        .and_then(|x| x.to_str()?.parse::<i32>().ok())
                        .filter(|x| (-100000..=100000).contains(x))
                        .ok_or_else(usage)
                };
                pos = Some((coord()?, coord()?));
            }
            Some("--duration") => {
                duration = args
                    .next()
                    .and_then(|x| x.to_str()?.parse().ok())
                    .filter(|v| *v <= 3000)
                    .ok_or_else(usage)?
            }
            _ if path.is_none() => path = Some(PathBuf::from(arg)),
            _ => return Err(usage()),
        }
    }
    let path = match path {
        Some(p) => p,
        None => match choose()? {
            Some(p) => p,
            None => return Ok(()),
        },
    };
    let path = std::path::absolute(path).map_err(|_| usage())?;
    if !path.is_file()
        || !matches!(
            path.extension()
                .and_then(|e| e.to_str())
                .map(str::to_ascii_lowercase)
                .as_deref(),
            Some("png" | "jpg" | "jpeg" | "bmp")
        )
    {
        return Err(usage());
    }
    let mut pt = POINT::default();
    unsafe {
        GetCursorPos(&mut pt)?;
    }
    let desktop: IDesktopWallpaper =
        unsafe { CoCreateInstance(&DesktopWallpaper, None, CLSCTX_ALL)? };
    reveal::apply(
        pos.unwrap_or((pt.x, pt.y)),
        Duration::from_millis(duration),
        || unsafe { desktop.SetWallpaper(PCWSTR::null(), &HSTRING::from(path.as_os_str())) },
    )
}
fn main() {
    unsafe {
        let _ = SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
        let Ok(lock) = CreateMutexW(None, false, w!("Local\\BubbleWall.Reveal.0.1")) else {
            return;
        };
        if GetLastError() == ERROR_ALREADY_EXISTS {
            let _ = CloseHandle(lock);
            return;
        }
        let result = CoInitializeEx(None, COINIT_APARTMENTTHREADED)
            .ok()
            .and_then(|_| {
                let answer = run();
                CoUninitialize();
                answer
            });
        let _ = CloseHandle(lock);
        if let Err(e) = result {
            if std::env::var_os("BUBBLEWALL_SILENT").is_none() {
                let _ = MessageBoxW(
                    None,
                    &HSTRING::from(e.to_string()),
                    w!("BubbleWall"),
                    MB_OK | MB_ICONERROR,
                );
            }
            std::process::exit(1);
        }
    }
}
