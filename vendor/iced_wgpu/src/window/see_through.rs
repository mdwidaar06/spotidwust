//! Spotidwid: a see-through window on Windows.
//!
//! What a graphics driver shows in a window there covers all of it: neither
//! Vulkan nor DirectX keeps the picture's transparency. So a small window is
//! drawn into a picture of its own, which Windows gets with its transparency
//! (`UpdateLayeredWindow`). That copies each frame, which is little for a
//! window of this size, and too much for a big one.
#![allow(unsafe_code)]
use crate::graphics::compositor;

use raw_window_handle::RawWindowHandle;
use windows_sys::Win32::Foundation::{
    HWND, LPARAM, LRESULT, POINT, RECT, SIZE, WPARAM,
};
use windows_sys::Win32::Graphics::Dwm::DwmFlush;
use windows_sys::Win32::Graphics::Gdi::{
    AC_SRC_ALPHA, AC_SRC_OVER, BI_RGB, BITMAPINFO, BITMAPINFOHEADER,
    BLENDFUNCTION, CreateCompatibleDC, CreateDIBSection, DIB_RGB_COLORS,
    DeleteDC, DeleteObject, HBITMAP, HDC, HGDIOBJ, SelectObject,
};
use windows_sys::Win32::UI::Shell::{
    DefSubclassProc, RemoveWindowSubclass, SetWindowSubclass,
};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    GWL_EXSTYLE, GWL_STYLE, GetWindowLongW, GetWindowRect, IsWindowVisible,
    STYLESTRUCT, SetWindowLongW, ULW_ALPHA, UpdateLayeredWindow,
    WM_NCDESTROY, WM_STYLECHANGING, WS_EX_LAYERED, WS_MINIMIZEBOX,
    WS_SIZEBOX,
};

use std::ptr;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

const SUBCLASS_ID: usize = 0x5350_5354;

/// The window, and the picture it is drawn into.
#[derive(Debug)]
pub struct SeeThrough {
    window: HWND,
    picture: Option<Picture>,
}

#[derive(Debug)]
struct Picture {
    width: u32,
    height: u32,
    /// Bytes from one row to the next in `buffer`.
    stride: u32,
    texture: wgpu::Texture,
    view: wgpu::TextureView,
    buffer: wgpu::Buffer,
    bitmap: Bitmap,
}

impl SeeThrough {
    /// Takes the window if it is one to see through: a window that can neither
    /// be resized nor minimised, which in Spotidwid is the pop-out player only.
    /// The big window covers its area anyway.
    pub fn new(
        window: &impl compositor::Window,
        format: wgpu::TextureFormat,
    ) -> Option<Self> {
        if !matches!(
            format,
            wgpu::TextureFormat::Bgra8Unorm | wgpu::TextureFormat::Rgba8Unorm
        ) {
            return None;
        }

        let RawWindowHandle::Win32(handle) =
            window.window_handle().ok()?.as_raw()
        else {
            return None;
        };
        let window = handle.hwnd.get() as HWND;

        // SAFETY: the window exists, and this is its thread.
        unsafe {
            let style = GetWindowLongW(window, GWL_STYLE) as u32;
            if style & (WS_SIZEBOX | WS_MINIMIZEBOX) != 0 {
                return None;
            }
            if SetWindowSubclass(window, Some(stay_layered), SUBCLASS_ID, 0)
                == 0
            {
                return None;
            }
            let ex = GetWindowLongW(window, GWL_EXSTYLE);
            let _ =
                SetWindowLongW(window, GWL_EXSTYLE, ex | WS_EX_LAYERED as i32);
        }

        Some(Self {
            window,
            picture: None,
        })
    }

    pub fn configure(
        &mut self,
        device: &wgpu::Device,
        format: wgpu::TextureFormat,
        width: u32,
        height: u32,
    ) {
        if self
            .picture
            .as_ref()
            .is_some_and(|p| p.width == width && p.height == height)
        {
            return;
        }

        self.picture = Bitmap::new(width, height).map(|bitmap| {
            let texture = device.create_texture(&wgpu::TextureDescriptor {
                label: Some("see-through window"),
                size: wgpu::Extent3d {
                    width,
                    height,
                    depth_or_array_layers: 1,
                },
                mip_level_count: 1,
                sample_count: 1,
                dimension: wgpu::TextureDimension::D2,
                format,
                usage: wgpu::TextureUsages::RENDER_ATTACHMENT
                    | wgpu::TextureUsages::COPY_SRC,
                view_formats: &[],
            });
            let view =
                texture.create_view(&wgpu::TextureViewDescriptor::default());
            let stride =
                (width * 4).next_multiple_of(wgpu::COPY_BYTES_PER_ROW_ALIGNMENT);
            let buffer = device.create_buffer(&wgpu::BufferDescriptor {
                label: Some("see-through window"),
                size: u64::from(stride) * u64::from(height),
                usage: wgpu::BufferUsages::MAP_READ
                    | wgpu::BufferUsages::COPY_DST,
                mapped_at_creation: false,
            });

            Picture {
                width,
                height,
                stride,
                texture,
                view,
                buffer,
                bitmap,
            }
        });
    }

    /// What to draw into.
    pub fn frame(&self) -> Option<&wgpu::TextureView> {
        self.picture.as_ref().map(|p| &p.view)
    }

    /// Gives Windows what was drawn. With `wait`, returns once it is on the
    /// screen, so that nothing is drawn faster than the screen shows it.
    pub fn show(
        &mut self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        wait: bool,
    ) {
        let Some(picture) = &mut self.picture else {
            return;
        };

        let mut encoder =
            device.create_command_encoder(&wgpu::CommandEncoderDescriptor {
                label: Some("see-through window"),
            });
        encoder.copy_texture_to_buffer(
            picture.texture.as_image_copy(),
            wgpu::TexelCopyBufferInfo {
                buffer: &picture.buffer,
                layout: wgpu::TexelCopyBufferLayout {
                    offset: 0,
                    bytes_per_row: Some(picture.stride),
                    rows_per_image: None,
                },
            },
            picture.texture.size(),
        );
        let index = queue.submit([encoder.finish()]);

        let mapped = Arc::new(AtomicBool::new(false));
        let done = mapped.clone();
        picture
            .buffer
            .slice(..)
            .map_async(wgpu::MapMode::Read, move |result| {
                done.store(result.is_ok(), Ordering::Release);
            });
        let _ = device.poll(wgpu::PollType::Wait {
            submission_index: Some(index),
            timeout: None,
        });
        if !mapped.load(Ordering::Acquire) {
            log::warn!("the see-through window's picture couldn't be read");
            return;
        }

        let rgba = picture.texture.format() == wgpu::TextureFormat::Rgba8Unorm;
        let row = picture.width as usize * 4;
        {
            let data = picture.buffer.slice(..).get_mapped_range();
            for (to, from) in picture
                .bitmap
                .pixels()
                .chunks_exact_mut(row)
                .zip(data.chunks(picture.stride as usize))
            {
                to.copy_from_slice(&from[..row]);
                if rgba {
                    for pixel in to.chunks_exact_mut(4) {
                        pixel.swap(0, 2);
                    }
                }
            }
        }
        picture.buffer.unmap();

        let size = SIZE {
            cx: picture.width as i32,
            cy: picture.height as i32,
        };
        let from = POINT { x: 0, y: 0 };
        let blend = BLENDFUNCTION {
            BlendOp: AC_SRC_OVER as u8,
            BlendFlags: 0,
            SourceConstantAlpha: 255,
            AlphaFormat: AC_SRC_ALPHA as u8,
        };

        // SAFETY: the window and the bitmap exist, and the pointers are to
        // values that outlive the calls.
        unsafe {
            // The picture sets the window's size. One from before a change of
            // it would undo that; the next one has the new size.
            let mut rect = RECT {
                left: 0,
                top: 0,
                right: 0,
                bottom: 0,
            };
            if GetWindowRect(self.window, &raw mut rect) == 0
                || rect.right - rect.left != size.cx
                || rect.bottom - rect.top != size.cy
            {
                return;
            }
            if UpdateLayeredWindow(
                self.window,
                ptr::null_mut(),
                ptr::null(),
                &raw const size,
                picture.bitmap.dc,
                &raw const from,
                0,
                &raw const blend,
                ULW_ALPHA,
            ) == 0
            {
                log::warn!(
                    "the see-through window couldn't be shown: {}",
                    std::io::Error::last_os_error()
                );
            }
            if wait && IsWindowVisible(self.window) != 0 {
                let _ = DwmFlush();
            }
        }
    }
}

impl Drop for SeeThrough {
    fn drop(&mut self) {
        // SAFETY: harmless if the window is gone already.
        unsafe {
            let _ = RemoveWindowSubclass(
                self.window,
                Some(stay_layered),
                SUBCLASS_ID,
            );
        }
    }
}

/// winit writes all of a window's styles again whenever one changes (when it
/// is shown, for example), without the one that makes it see-through.
unsafe extern "system" fn stay_layered(
    window: HWND,
    message: u32,
    wparam: WPARAM,
    lparam: LPARAM,
    _id: usize,
    _data: usize,
) -> LRESULT {
    // SAFETY: Windows sends a STYLESTRUCT with this message.
    unsafe {
        if message == WM_STYLECHANGING && wparam as i32 == GWL_EXSTYLE {
            let styles = lparam as *mut STYLESTRUCT;
            if let Some(styles) = styles.as_mut() {
                styles.styleNew |= WS_EX_LAYERED;
            }
        } else if message == WM_NCDESTROY {
            let _ =
                RemoveWindowSubclass(window, Some(stay_layered), SUBCLASS_ID);
        }
        DefSubclassProc(window, message, wparam, lparam)
    }
}

/// A picture in memory that Windows can draw from: BGRA, top row first.
#[derive(Debug)]
struct Bitmap {
    dc: HDC,
    bitmap: HBITMAP,
    before: HGDIOBJ,
    bits: *mut u8,
    len: usize,
}

impl Bitmap {
    fn new(width: u32, height: u32) -> Option<Self> {
        // SAFETY: plain calls; everything made is given back in `drop`.
        unsafe {
            let dc = CreateCompatibleDC(ptr::null_mut());
            if dc.is_null() {
                return None;
            }
            let mut info: BITMAPINFO = std::mem::zeroed();
            info.bmiHeader = BITMAPINFOHEADER {
                biSize: size_of::<BITMAPINFOHEADER>() as u32,
                biWidth: width as i32,
                biHeight: -(height as i32),
                biPlanes: 1,
                biBitCount: 32,
                biCompression: BI_RGB,
                ..std::mem::zeroed()
            };
            let mut bits = ptr::null_mut();
            let bitmap = CreateDIBSection(
                dc,
                &raw const info,
                DIB_RGB_COLORS,
                &raw mut bits,
                ptr::null_mut(),
                0,
            );
            if bitmap.is_null() || bits.is_null() {
                let _ = DeleteDC(dc);
                return None;
            }
            let before = SelectObject(dc, bitmap);
            Some(Self {
                dc,
                bitmap,
                before,
                bits: bits.cast(),
                len: width as usize * height as usize * 4,
            })
        }
    }

    fn pixels(&mut self) -> &mut [u8] {
        // SAFETY: the bitmap holds this many bytes for as long as it exists.
        unsafe { std::slice::from_raw_parts_mut(self.bits, self.len) }
    }
}

impl Drop for Bitmap {
    fn drop(&mut self) {
        // SAFETY: made in `new`, and given back once.
        unsafe {
            let _ = SelectObject(self.dc, self.before);
            let _ = DeleteObject(self.bitmap);
            let _ = DeleteDC(self.dc);
        }
    }
}
