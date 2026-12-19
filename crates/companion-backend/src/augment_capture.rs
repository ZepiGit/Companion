//! Read-only window capture and local OCR for augment selection.
//!
//! Windows Graphics Capture targets only the League game window, after its class,
//! title and process path are checked. There is no desktop fallback, no process
//! memory access and no input. OCR runs locally through Windows.Media.Ocr, and
//! images are neither stored nor sent. Used by the augment overlay, the jungle
//! and relic trackers, and the scoreboard probe.
#![cfg(windows)]

use crate::augment_vision::{bgra_span_len, packed_bgra_into, Rect};
use std::time::{Duration, Instant};
use windows::{
    core::{w, Interface, HSTRING, PWSTR},
    Globalization::Language,
    Graphics::{
        Capture::{
            Direct3D11CaptureFrame, Direct3D11CaptureFramePool, GraphicsCaptureAccess,
            GraphicsCaptureAccessKind, GraphicsCaptureItem, GraphicsCaptureSession,
        },
        DirectX::{Direct3D11::IDirect3DDevice, DirectXPixelFormat},
        Imaging::{BitmapAlphaMode, BitmapPixelFormat, SoftwareBitmap},
        SizeInt32,
    },
    Media::Ocr::OcrEngine,
    Security::{
        Authorization::AppCapabilityAccess::AppCapabilityAccessStatus,
        Cryptography::CryptographicBuffer,
    },
    Win32::{
        Foundation::{CloseHandle, HMODULE, HWND, POINT, RECT},
        Graphics::{
            Direct3D::D3D_DRIVER_TYPE_HARDWARE,
            Direct3D11::{
                D3D11CreateDevice, ID3D11Device, ID3D11DeviceContext, ID3D11Texture2D, D3D11_BOX,
                D3D11_CPU_ACCESS_READ, D3D11_CREATE_DEVICE_BGRA_SUPPORT, D3D11_MAPPED_SUBRESOURCE,
                D3D11_MAP_READ, D3D11_SDK_VERSION, D3D11_TEXTURE2D_DESC, D3D11_USAGE_STAGING,
            },
            Dwm::{DwmGetWindowAttribute, DWMWA_EXTENDED_FRAME_BOUNDS},
            Dxgi::IDXGIDevice,
            Gdi::ClientToScreen,
        },
        System::{
            Threading::{
                OpenProcess, QueryFullProcessImageNameW, PROCESS_NAME_WIN32,
                PROCESS_QUERY_LIMITED_INFORMATION,
            },
            WinRT::{
                Direct3D11::{CreateDirect3D11DeviceFromDXGIDevice, IDirect3DDxgiInterfaceAccess},
                Graphics::Capture::IGraphicsCaptureItemInterop,
                RoInitialize, RoUninitialize, RO_INIT_MULTITHREADED,
            },
        },
        UI::{
            HiDpi::{
                GetDpiForWindow, GetThreadDpiAwarenessContext, SetThreadDpiAwarenessContext,
                DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2,
            },
            WindowsAndMessaging::{
                FindWindowW, GetClientRect, GetForegroundWindow, GetWindowThreadProcessId,
                IsIconic, IsWindow,
            },
        },
    },
};

pub type CaptureResult<T> = Result<T, String>;

/// Buffers in the frame pool. While every buffer holds a frame, the pool drops
/// each newer one instead of copying the window into it. `latest` keeps its
/// last frame open until the next call, so between two calls the window is not
/// copied at all, and each call costs the one copy it uses.
const POOL_BUFFERS: usize = 1;
/// How long `latest` waits for a frame drawn after its call began: a few display
/// frames, even at a low frame rate.
const FRESH_FRAME_WAIT: Duration = Duration::from_millis(50);

fn fail(context: &str, error: impl std::fmt::Display) -> String {
    format!("{context}: {error}")
}

/// WinRT apartment for the current thread, uninitialized on drop.
///
/// Every `RoUninitialize` must balance an `RoInitialize` on the same thread,
/// or it tears down an apartment that someone else on that thread still uses
/// (the UI thread's, for one). The type enforces both halves: the private
/// field makes [`WinRt::init`] the only way to obtain a guard, and the raw
/// pointer marker makes it `!Send` and `!Sync`, so it is dropped on the thread
/// that initialized it. Capture objects created under the guard must still be
/// dropped before it (callers declare it first or as their last field).
pub struct WinRt(std::marker::PhantomData<*const ()>);
impl WinRt {
    pub fn init() -> CaptureResult<Self> {
        // SAFETY: RoInitialize takes no pointers; a successful call is matched
        // by exactly one RoUninitialize, in this guard's drop on this thread.
        unsafe { RoInitialize(RO_INIT_MULTITHREADED) }.map_err(|e| fail("WinRT", e))?;
        Ok(Self(std::marker::PhantomData))
    }
}
impl Drop for WinRt {
    fn drop(&mut self) {
        // SAFETY: a `WinRt` exists only after a successful `RoInitialize` in
        // `init`, and being `!Send` it is dropped on that same thread, so this
        // call balances exactly that initialization.
        unsafe { RoUninitialize() };
    }
}

/// Sets per-monitor DPI awareness for this thread, so window and capture
/// coordinates are physical pixels regardless of display scaling.
pub fn per_monitor_dpi_thread() {
    // SAFETY: takes a predefined awareness-context constant and no pointers;
    // it changes only this thread's DPI awareness.
    unsafe {
        SetThreadDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct GameWindow {
    pub hwnd: HWND,
    pub pid: u32,
}

/// Finds the running game window. The class, title and process path must match.
pub fn find_game() -> CaptureResult<GameWindow> {
    let hwnd =
        // SAFETY: both arguments are `w!` literals, static NUL-terminated
        // wide strings.
        unsafe { FindWindowW(w!("RiotWindowClass"), w!("League of Legends (TM) Client")) }
            .map_err(|_| "Kein League-Spielfenster mit erwarteter Klasse und Titel".to_string())?;
    let mut pid = 0;
    // SAFETY: `pid` is a live local the call writes once; a window that has
    // gone meanwhile only makes the call fail and leave `pid` at 0.
    unsafe {
        GetWindowThreadProcessId(hwnd, Some(&mut pid));
    }
    if pid == 0 {
        return Err("Kein verifizierbarer Spielprozess".into());
    }
    // Only file-path metadata is read; PROCESS_VM_READ is deliberately not requested.
    // SAFETY: plain values only; the returned handle is closed below.
    let handle = unsafe { OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid) }
        .map_err(|e| fail("Spielprozess-Pfad nicht lesbar", e))?;
    let mut buffer = [0u16; 32768];
    let mut len = buffer.len() as u32;
    // SAFETY: `PWSTR` points at `buffer`, a live local array of exactly `len`
    // u16, the capacity the call is given; it writes at most that many and
    // stores the written count (without the NUL) back into `len`. `handle` is
    // the open process handle from above.
    let result = unsafe {
        QueryFullProcessImageNameW(
            handle,
            PROCESS_NAME_WIN32,
            PWSTR(buffer.as_mut_ptr()),
            &mut len,
        )
    };
    // SAFETY: `handle` came from the successful `OpenProcess` above and is
    // closed exactly once, here.
    unsafe {
        let _ = CloseHandle(handle);
    }
    result.map_err(|e| fail("Spielprozess-Pfad", e))?;
    // On success `len <= buffer.len()`: the call never reports more than the
    // capacity it was given.
    let path = String::from_utf16_lossy(&buffer[..len as usize]);
    if !path
        .replace('/', "\\")
        .to_lowercase()
        .ends_with("\\league of legends\\game\\league of legends.exe")
    {
        return Err("Fenster gehört nicht zum League-Spielpfad".into());
    }
    Ok(GameWindow { hwnd, pid })
}

pub fn is_foreground(window: GameWindow) -> bool {
    // SAFETY: a parameterless query; the comparison only reads handle values.
    unsafe { GetForegroundWindow() == window.hwnd }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct WindowGeometry {
    /// Outer DWM frame. Its size is the capture size.
    pub frame: Rect,
    /// Client area in screen pixels.
    pub client: Rect,
    pub dpi: u32,
}

pub fn geometry(window: GameWindow) -> CaptureResult<WindowGeometry> {
    let hwnd = window.hwnd;
    // SAFETY: a state query on the handle by value; a stale handle yields FALSE.
    let exists = unsafe { IsWindow(Some(hwnd)).as_bool() };
    // SAFETY: as above; only evaluated for a window that exists.
    if !exists || unsafe { IsIconic(hwnd).as_bool() } {
        return Err("Spielfenster fehlt oder ist minimiert".into());
    }
    let mut client = RECT::default();
    let mut frame = RECT::default();
    let mut origin = POINT::default();
    // SAFETY: `client`, `origin` and `frame` are live locals. The DWM call is
    // given a pointer to `frame` together with `size_of::<RECT>()`, the size of
    // the RECT that DWMWA_EXTENDED_FRAME_BOUNDS writes, so it stays inside it.
    unsafe {
        GetClientRect(hwnd, &mut client).map_err(|e| fail("Clientbereich", e))?;
        if !ClientToScreen(hwnd, &mut origin).as_bool() {
            return Err("Client-Ursprung unbekannt".into());
        }
        DwmGetWindowAttribute(
            hwnd,
            DWMWA_EXTENDED_FRAME_BOUNDS,
            (&mut frame as *mut RECT).cast(),
            std::mem::size_of::<RECT>() as u32,
        )
        .map_err(|e| fail("Fensterrahmen", e))?;
    }
    let size = |a: i32, b: i32| u32::try_from(b - a).map_err(|e| fail("Fenstergröße", e));
    Ok(WindowGeometry {
        frame: Rect {
            x: frame.left,
            y: frame.top,
            width: size(frame.left, frame.right)?,
            height: size(frame.top, frame.bottom)?,
        },
        client: Rect {
            x: origin.x,
            y: origin.y,
            width: size(client.left, client.right)?,
            height: size(client.top, client.bottom)?,
        },
        // SAFETY: a query on the window handle by value; no pointers.
        dpi: unsafe { GetDpiForWindow(hwnd) },
    })
}

/// The game window and its current geometry in one lookup: the pair every
/// capture start and revalidation needs together.
pub fn locate() -> CaptureResult<(GameWindow, WindowGeometry)> {
    let window = find_game()?;
    Ok((window, geometry(window)?))
}

/// Device lifetime is independent of the window capture session.
#[derive(Default)]
pub struct CaptureDevice {
    inner: Option<(ID3D11Device, ID3D11DeviceContext, IDirect3DDevice)>,
}

impl CaptureDevice {
    fn get(&mut self) -> CaptureResult<&(ID3D11Device, ID3D11DeviceContext, IDirect3DDevice)> {
        if self
            .inner
            .as_ref()
            // SAFETY: `device` is a live ID3D11Device this struct holds a
            // reference to; the query takes no pointers.
            .is_some_and(|(device, _, _)| unsafe { device.GetDeviceRemovedReason() }.is_err())
        {
            self.inner = None;
        }
        if self.inner.is_none() {
            let mut device = None;
            let mut context = None;
            // SAFETY: no adapter, software module or feature-level array is
            // passed; `device` and `context` are live `Option` locals the call
            // fills with owned interface references.
            unsafe {
                D3D11CreateDevice(
                    None,
                    D3D_DRIVER_TYPE_HARDWARE,
                    HMODULE::default(),
                    D3D11_CREATE_DEVICE_BGRA_SUPPORT,
                    None,
                    D3D11_SDK_VERSION,
                    Some(&mut device),
                    None,
                    Some(&mut context),
                )
                .map_err(|e| fail("D3D11-Gerät", e))?;
            }
            let device = device.ok_or("D3D11-Gerät fehlt")?;
            let context = context.ok_or("D3D11-Kontext fehlt")?;
            let dxgi: IDXGIDevice = device.cast().map_err(|e| fail("DXGI", e))?;
            // SAFETY: `dxgi` is a live IDXGIDevice of the device just created;
            // the call adds its own reference to it.
            let winrt: IDirect3DDevice = unsafe { CreateDirect3D11DeviceFromDXGIDevice(&dxgi) }
                .and_then(|device| device.cast())
                .map_err(|e| fail("WinRT-Gerät", e))?;
            self.inner = Some((device, context, winrt));
        }
        Ok(self.inner.as_ref().expect("Capture-Gerät gesetzt"))
    }
}

/// A window capture session using a caller-owned D3D11 device.
pub struct Capture {
    device: ID3D11Device,
    context: ID3D11DeviceContext,
    session: GraphicsCaptureSession,
    pool: Direct3D11CaptureFramePool,
    size: SizeInt32,
    /// Staging texture and the (width, height) it was created for. The ROI never
    /// changes within a session, and recreating the texture on every tick would
    /// cost GPU time. A geometry change rebuilds the whole vision pipeline.
    staging: Option<(ID3D11Texture2D, u32, u32)>,
    /// The frame the last `latest` returned, open until the next call: it fills
    /// the pool, so the pool copies nothing in between.
    held: Option<Direct3D11CaptureFrame>,
}

impl Drop for Capture {
    fn drop(&mut self) {
        if let Some(frame) = self.held.take() {
            let _ = frame.Close();
        }
        let _ = self.session.Close();
        let _ = self.pool.Close();
    }
}

impl Capture {
    /// Starts on `geometry.frame`, which must be the window's current DWM
    /// frame; a capture that disagrees with it is rejected. The borderless
    /// request is always made (and granted only with the documented grant).
    pub fn start_with(
        device: &mut CaptureDevice,
        window: GameWindow,
        geometry: WindowGeometry,
    ) -> CaptureResult<Self> {
        let frame = geometry.frame;
        let mut capture_size = None;
        let mut borderless_granted = false;
        let result = (|| {
            if !GraphicsCaptureSession::IsSupported().unwrap_or(false) {
                return Err(
                    "Capture-Unterstützung: Windows Graphics Capture nicht verfügbar".into(),
                );
            }
            let (device, context, winrt) = device.get()?;
            let interop =
                windows::core::factory::<GraphicsCaptureItem, IGraphicsCaptureItemInterop>()
                    .map_err(|e| fail("Capture-Interop", e))?;
            // SAFETY: `interop` is a live activation-factory interface; the
            // window handle is passed by value and the item is returned as an
            // owned reference (a stale handle only makes the call fail).
            let item: GraphicsCaptureItem = unsafe { interop.CreateForWindow(window.hwnd) }
                .map_err(|e| fail("Capture-Ziel", e))?;
            let size = item.Size().map_err(|e| fail("Capture-Größe", e))?;
            capture_size = Some((size.Width, size.Height));
            if size.Width != frame.width as i32 || size.Height != frame.height as i32 {
                return Err(
                    "Capture-Größenvergleich: Aufnahme- und Fensterrahmen widersprechen sich"
                        .into(),
                );
            }
            let pool = Direct3D11CaptureFramePool::CreateFreeThreaded(
                winrt,
                DirectXPixelFormat::B8G8R8A8UIntNormalized,
                POOL_BUFFERS as i32,
                size,
            )
            .map_err(|e| fail("Frame-Pool", e))?;
            let session = match pool.CreateCaptureSession(&item) {
                Ok(session) => session,
                Err(error) => {
                    let _ = pool.Close();
                    return Err(fail("Capture-Sitzung", error));
                }
            };
            let capture = Self {
                device: device.clone(),
                context: context.clone(),
                session,
                pool,
                size,
                staging: None,
                held: None,
            };
            let _ = capture.session.SetIsCursorCaptureEnabled(false);
            // Without the documented grant the yellow Windows border stays visible.
            borderless_granted = borderless_allowed();
            if borderless_granted {
                let _ = capture.session.SetIsBorderRequired(false);
            }
            capture
                .session
                .StartCapture()
                .map_err(|e| fail("Capture-Start", e))?;
            Ok(capture)
        })();
        result.map_err(|error: String| {
            format!(
                "{error}; window={window:?}; frame={frame:?}; client={:?}; dpi={:?}; dpi_now={}; dpi_context={:?}; capture_size={capture_size:?}; buffers={POOL_BUFFERS}; borderless_requested=true; borderless_granted={borderless_granted}; foreground={}",
                // `Some(..)` keeps the diagnostic text of the earlier optional form.
                Some(geometry.client),
                Some(geometry.dpi),
                // SAFETY: a query on the window handle by value; no pointers.
                unsafe { GetDpiForWindow(window.hwnd) },
                // SAFETY: a parameterless query of this thread's state.
                unsafe { GetThreadDpiAwarenessContext() },
                is_foreground(window)
            )
        })
    }

    /// Copies `region` (capture pixels) from the newest frame into `out`.
    /// `Ok(false)`: no frame drawn since the last call, or none within
    /// `FRESH_FRAME_WAIT` of this one. `Ok(true)`: `out` holds the packed BGRA
    /// pixels. The frame the last call kept is released first and the frame
    /// drawn after that taken (`take_newest`), so the pixels are about as old as
    /// the call, the time callers stamp them with. The caller owns the buffer and
    /// reuses it across ticks.
    pub fn latest(&mut self, region: Rect, out: &mut Vec<u8>) -> CaptureResult<bool> {
        let pool = &self.pool;
        let newest = take_newest(
            self.held.take(),
            || pool.TryGetNextFrame().ok(),
            |frame: Direct3D11CaptureFrame| {
                let _ = frame.Close();
            },
            POOL_BUFFERS,
            FRESH_FRAME_WAIT,
        );
        let Some(frame) = newest else {
            return Ok(false);
        };
        let result = (|| {
            let size = frame.ContentSize().map_err(|e| fail("Frame-Größe", e))?;
            if size.Width != self.size.Width || size.Height != self.size.Height {
                return Err("Aufnahmegröße geändert".to_string());
            }
            let access: IDirect3DDxgiInterfaceAccess = frame
                .Surface()
                .and_then(|surface| surface.cast())
                .map_err(|e| fail("Frame-Oberfläche", e))?;
            let texture: ID3D11Texture2D =
                // SAFETY: `access` is a live interface of the frame's surface,
                // and `frame` stays open until `copy_region` has used the
                // texture; the call returns an owned reference.
                unsafe { access.GetInterface() }.map_err(|e| fail("Frame-Textur", e))?;
            self.copy_region(&texture, region, out)
        })();
        match result {
            Ok(()) => {
                self.held = Some(frame);
                Ok(true)
            }
            Err(error) => {
                let _ = frame.Close();
                Err(error)
            }
        }
    }

    fn copy_region(
        &mut self,
        texture: &ID3D11Texture2D,
        region: Rect,
        out: &mut Vec<u8>,
    ) -> CaptureResult<()> {
        let mut desc = D3D11_TEXTURE2D_DESC::default();
        // SAFETY: `texture` is a live interface the caller borrows; `desc` is a
        // live local of the struct type the call fills.
        unsafe {
            texture.GetDesc(&mut desc);
        }
        if region.x < 0
            || region.y < 0
            || region.width == 0
            || region.height == 0
            || (region.x as u32)
                .checked_add(region.width)
                .is_none_or(|right| right > desc.Width)
            || (region.y as u32)
                .checked_add(region.height)
                .is_none_or(|bottom| bottom > desc.Height)
        {
            return Err("Ausschnitt liegt außerhalb der Aufnahme".into());
        }
        desc.Width = region.width;
        desc.Height = region.height;
        desc.MipLevels = 1;
        desc.ArraySize = 1;
        desc.Usage = D3D11_USAGE_STAGING;
        desc.BindFlags = 0;
        desc.CPUAccessFlags = D3D11_CPU_ACCESS_READ.0 as u32;
        desc.MiscFlags = 0;
        // Recreate only when no staging texture with this (width, height) exists.
        // The copy and map path below reuses it unchanged.
        let recreate = !matches!(
            &self.staging,
            Some((_, width, height)) if *width == region.width && *height == region.height
        );
        if recreate {
            let mut staging = None;
            // SAFETY: `desc` is a fully initialised staging-texture description,
            // no initial data is passed, and `staging` is a live `Option` local
            // the call fills with an owned reference.
            unsafe {
                self.device
                    .CreateTexture2D(&desc, None, Some(&mut staging))
                    .map_err(|e| fail("Staging-Textur", e))?;
            }
            let staging = staging.ok_or("Staging-Textur fehlt")?;
            self.staging = Some((staging, region.width, region.height));
        }
        let staging = &self.staging.as_ref().expect("Staging-Textur gesetzt").0;
        let source = D3D11_BOX {
            left: region.x as u32,
            top: region.y as u32,
            front: 0,
            right: region.x as u32 + region.width,
            bottom: region.y as u32 + region.height,
            back: 1,
        };
        let mut mapped = D3D11_MAPPED_SUBRESOURCE::default();
        // SAFETY: `staging` and `texture` are live textures of the same device
        // as `self.context`. `source` lies inside `texture` (checked above,
        // without overflow) and has the size of `staging`, the copy's
        // destination at (0, 0). `mapped` is a live local the call fills.
        unsafe {
            self.context
                .CopySubresourceRegion(staging, 0, 0, 0, 0, texture, 0, Some(&source));
            self.context
                .Map(staging, 0, D3D11_MAP_READ, 0, Some(&mut mapped))
                .map_err(|e| fail("GPU-Puffer", e))?;
        }
        // Only the span the rows actually cover is claimed: `Map` guarantees
        // `RowPitch` bytes from one row start to the next, not padding after
        // the last row, so `RowPitch * height` could reach past the mapping.
        let span = bgra_span_len(
            region.width as usize,
            region.height as usize,
            mapped.RowPitch as usize,
        );
        let packed = match span {
            Some(len) if !mapped.pData.is_null() => {
                // SAFETY: `staging` is a `region.width x region.height` BGRA
                // (4 bytes per pixel) texture mapped for read just above, and it
                // stays mapped until the `Unmap` below, after the last use of
                // `data`. `Map` succeeded and returned a non-null `pData` with
                // `RowPitch` bytes between row starts, so `len` (every row up to
                // the last pixel of the last one) lies inside the mapping. The
                // bytes are only read, and nothing else writes the staging
                // texture while this thread holds the mapping.
                let data = unsafe { std::slice::from_raw_parts(mapped.pData.cast::<u8>(), len) };
                packed_bgra_into(
                    out,
                    data,
                    region.width as usize,
                    region.height as usize,
                    mapped.RowPitch as usize,
                )
            }
            _ => None,
        };
        // SAFETY: `staging` was mapped by the successful `Map` above and is
        // unmapped exactly once here; `data` is not used past this point.
        unsafe {
            self.context.Unmap(staging, 0);
        }
        packed.ok_or_else(|| "Ungültiger GPU-Puffer".into())
    }
}

/// Closes `held`, the frame the previous call kept open, then takes every frame
/// out of the pool and returns the newest, closing the rest. Frames are taken
/// only once per tick, so a pool whose buffers were all taken, by `held` or by
/// frames waiting in it, has dropped everything drawn since it filled up: what
/// waits in it is up to a tick old, and with `held` in its only buffer nothing
/// waits at all. Emptying it lets the pool accept again, and the next frame,
/// drawn after this call began, replaces the waiting ones when it comes within
/// `wait`. Without one, the newest waiting frame stands in, but only in a pool
/// of several buffers: in a pool of one it would keep the next frame out. A pool
/// with a free buffer missed nothing, so its newest frame is current and
/// nothing waits.
fn take_newest<F>(
    held: Option<F>,
    mut next: impl FnMut() -> Option<F>,
    mut close: impl FnMut(F),
    buffers: usize,
    wait: Duration,
) -> Option<F> {
    let free = buffers - usize::from(held.is_some());
    // First, or its buffer stays taken and the pool can deliver nothing.
    if let Some(frame) = held {
        close(frame);
    }
    let mut newest = None;
    let mut taken = 0;
    while let Some(frame) = next() {
        taken += 1;
        if let Some(old) = newest.replace(frame) {
            close(old);
        }
    }
    if taken < free {
        return newest;
    }
    if buffers == 1 {
        if let Some(stale) = newest.take() {
            close(stale);
        }
    }
    let deadline = Instant::now() + wait;
    loop {
        if let Some(frame) = next() {
            if let Some(old) = newest.replace(frame) {
                close(old);
            }
            return newest;
        }
        if Instant::now() >= deadline {
            return newest;
        }
        std::thread::sleep(Duration::from_millis(1));
    }
}

fn borderless_allowed() -> bool {
    GraphicsCaptureAccess::RequestAccessAsync(GraphicsCaptureAccessKind::Borderless)
        .and_then(|operation| operation.get())
        .is_ok_and(|status| status == AppCapabilityAccessStatus::Allowed)
}

/// Local text recognition. Nothing is sent to the cloud.
pub struct Ocr {
    engine: OcrEngine,
}

impl Ocr {
    /// `language` in BCP-47 format ("en-US"). If that language pack is missing,
    /// the user profile languages are used. Latin script still reads English
    /// card names.
    pub fn new(language: Option<&str>) -> CaptureResult<Self> {
        let preferred = language
            .and_then(|tag| Language::CreateLanguage(&HSTRING::from(tag)).ok())
            .filter(|language| OcrEngine::IsLanguageSupported(language).unwrap_or(false))
            .and_then(|language| OcrEngine::TryCreateFromLanguage(&language).ok());
        let engine = match preferred {
            Some(engine) => engine,
            None => OcrEngine::TryCreateFromUserProfileLanguages()
                .map_err(|e| fail("Lokales OCR-Sprachpaket fehlt", e))?,
        };
        Ok(Self { engine })
    }

    fn max_dimension() -> u32 {
        OcrEngine::MaxImageDimension().unwrap_or(0)
    }

    /// The existing 5 ms wait loop also checks the cancel flag, so no second
    /// capture thread or blocking join is needed.
    pub fn lines_cancellable(
        &self,
        bgra: &[u8],
        width: u32,
        height: u32,
        cancelled: &impl Fn() -> bool,
    ) -> CaptureResult<Vec<String>> {
        if cancelled() {
            return Err("Lokale OCR abgebrochen".into());
        }
        let limit = Self::max_dimension();
        if width == 0 || height == 0 || width > limit || height > limit {
            return Err("OCR-Ausschnitt außerhalb der OCR-Grenze".into());
        }
        let buffer =
            CryptographicBuffer::CreateFromByteArray(bgra).map_err(|e| fail("OCR-Puffer", e))?;
        let bitmap = SoftwareBitmap::CreateCopyWithAlphaFromBuffer(
            &buffer,
            BitmapPixelFormat::Bgra8,
            width as i32,
            height as i32,
            BitmapAlphaMode::Ignore,
        )
        .map_err(|e| fail("OCR-Bitmap", e))?;
        let operation = self
            .engine
            .RecognizeAsync(&bitmap)
            .map_err(|e| fail("OCR-Start", e))?;
        let waited = wait_for_ocr(
            || {
                operation
                    .Status()
                    .map(|status| status.0 == 0)
                    .unwrap_or(false)
            },
            cancelled,
            || {
                let _ = operation.Cancel();
            },
        );
        if let Err(error) = waited {
            let _ = bitmap.Close();
            return Err(error);
        }
        let result = operation.GetResults();
        let _ = bitmap.Close();
        if cancelled() {
            return Err("Lokale OCR abgebrochen".into());
        }
        let result = result.map_err(|e| fail("OCR", e))?;
        let lines = result.Lines().map_err(|e| fail("OCR-Zeilen", e))?;
        Ok(lines
            .into_iter()
            .filter_map(|line| line.Text().ok().map(|text| text.to_string()))
            .collect())
    }
}

fn wait_for_ocr(
    pending: impl Fn() -> bool,
    cancelled: &impl Fn() -> bool,
    cancel: impl Fn(),
) -> CaptureResult<()> {
    let started = Instant::now();
    loop {
        if cancelled() {
            cancel();
            return Err("Lokale OCR abgebrochen".into());
        }
        if started.elapsed() > Duration::from_secs(3) {
            cancel();
            return Err("Lokale OCR nach drei Sekunden abgebrochen".into());
        }
        if !pending() {
            return Ok(());
        }
        std::thread::sleep(Duration::from_millis(5));
    }
}

#[cfg(test)]
mod cancellation_tests {
    use super::*;
    use std::cell::Cell;

    #[test]
    fn off_during_ocr_cancels_pending_operation_before_returning_results() {
        let polls = Cell::new(0);
        let cancelled = Cell::new(false);
        let started = Instant::now();
        let result = wait_for_ocr(
            || {
                polls.set(polls.get() + 1);
                true
            },
            &|| polls.get() >= 1,
            || cancelled.set(true),
        );
        assert!(result.is_err());
        assert!(cancelled.get());
        assert_eq!(polls.get(), 1);
        assert!(started.elapsed() < Duration::from_secs(1));
    }
}

#[cfg(test)]
mod frame_pool_tests {
    use super::*;
    use std::cell::{Cell, RefCell};
    use std::collections::VecDeque;

    /// The pool as `take_newest` polls it: one scripted answer per poll,
    /// nothing once the script ran out.
    fn pool(answers: &[Option<u32>]) -> RefCell<VecDeque<Option<u32>>> {
        RefCell::new(answers.iter().copied().collect())
    }

    #[test]
    fn a_full_pool_gives_way_to_the_frame_drawn_after_it() {
        let polls = pool(&[Some(1), Some(2), None, None, Some(3)]);
        let mut closed = Vec::new();
        let newest = take_newest(
            None,
            || polls.borrow_mut().pop_front().flatten(),
            |frame| closed.push(frame),
            2,
            Duration::from_secs(5),
        );
        assert_eq!(newest, Some(3));
        assert_eq!(closed, [1, 2]);
        assert!(polls.borrow().is_empty());
    }

    #[test]
    fn a_pool_with_a_free_buffer_missed_nothing_and_waits_for_nothing() {
        for (answers, expected) in [(vec![Some(1), None], Some(1)), (vec![None], None)] {
            let mut script = answers;
            script.push(Some(9));
            let polls = pool(&script);
            let mut closed = Vec::new();
            let newest = take_newest(
                None,
                || polls.borrow_mut().pop_front().flatten(),
                |frame| closed.push(frame),
                2,
                Duration::from_secs(5),
            );
            assert_eq!(newest, expected);
            assert!(closed.is_empty());
            assert_eq!(*polls.borrow(), [Some(9)], "no poll after the pool ran dry");
        }
    }

    #[test]
    fn without_a_newer_frame_the_newest_waiting_one_stands_in() {
        let polls = pool(&[Some(1), Some(2)]);
        let mut closed = Vec::new();
        let started = Instant::now();
        let newest = take_newest(
            None,
            || polls.borrow_mut().pop_front().flatten(),
            |frame| closed.push(frame),
            2,
            Duration::from_millis(20),
        );
        assert_eq!(newest, Some(2));
        assert_eq!(closed, [1]);
        assert!(started.elapsed() >= Duration::from_millis(20));
    }

    #[test]
    fn a_released_frame_never_comes_back_when_nothing_newer_is_drawn() {
        let polls = pool(&[]);
        let mut closed = Vec::new();
        let started = Instant::now();
        let newest = take_newest(
            Some(7),
            || polls.borrow_mut().pop_front().flatten(),
            |frame| closed.push(frame),
            1,
            Duration::from_millis(20),
        );
        assert_eq!(newest, None);
        assert_eq!(closed, [7]);
        assert!(started.elapsed() >= Duration::from_millis(20));
    }

    /// The window as WGC captures it: each present is copied into a free buffer
    /// of the pool, or dropped while none is free.
    struct Window {
        buffers: usize,
        taken: Cell<usize>,
        waiting: RefCell<VecDeque<u32>>,
        drawn: Cell<u32>,
        copies: Cell<u32>,
    }

    impl Window {
        fn present(&self) {
            self.drawn.set(self.drawn.get() + 1);
            if self.taken.get() < self.buffers {
                self.taken.set(self.taken.get() + 1);
                self.copies.set(self.copies.get() + 1);
                self.waiting.borrow_mut().push_back(self.drawn.get());
            }
        }

        /// One `TryGetNextFrame`. While the pool has nothing, the game draws on.
        fn poll(&self) -> Option<u32> {
            let frame = self.waiting.borrow_mut().pop_front();
            if frame.is_none() {
                self.present();
            }
            frame
        }

        fn close(&self, _frame: u32) {
            self.taken.set(self.taken.get() - 1);
        }
    }

    #[test]
    fn keeping_the_last_frame_makes_each_call_cost_one_copy_of_a_frame_drawn_during_it() {
        let window = Window {
            buffers: POOL_BUFFERS,
            taken: Cell::new(0),
            waiting: RefCell::default(),
            drawn: Cell::new(0),
            copies: Cell::new(0),
        };
        let mut held = None;
        for call in 0..6 {
            let copies = window.copies.get();
            // The game draws twenty frames between two ticks.
            for _ in 0..20 {
                window.present();
            }
            let drawn = window.drawn.get();
            held = take_newest(
                held,
                || window.poll(),
                |frame| window.close(frame),
                POOL_BUFFERS,
                Duration::from_secs(5),
            );
            assert!(
                held.is_some_and(|frame| frame > drawn),
                "call {call}: {held:?}"
            );
            // The first call finds the frame the pool took when it filled up.
            let expected = if call == 0 { 2 } else { 1 };
            assert_eq!(window.copies.get() - copies, expected, "call {call}");
        }
    }
}
