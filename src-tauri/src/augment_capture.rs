//! Read-only Fensteraufnahme und lokale OCR für die Augment-Auswahl.
//!
//! Windows Graphics Capture auf genau das League-Spielfenster (Klasse, Titel und
//! Prozesspfad geprüft), kein Desktop-Fallback, kein Prozessspeicher, keine
//! Eingaben. Die OCR läuft lokal über Windows.Media.Ocr; Bilder werden weder
//! gespeichert noch versendet. Genutzt vom Overlay-Runtime und vom Diagnose-Probe.
#![cfg(windows)]

use crate::augment_vision::{packed_bgra_into, Rect};
use std::time::{Duration, Instant};
use windows::{
    core::{w, Interface, HSTRING, PWSTR},
    Globalization::Language,
    Graphics::{
        Capture::{
            Direct3D11CaptureFramePool, GraphicsCaptureAccess, GraphicsCaptureAccessKind,
            GraphicsCaptureItem, GraphicsCaptureSession,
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
                GetDpiForWindow, SetThreadDpiAwarenessContext,
                DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2,
            },
            WindowsAndMessaging::{
                FindWindowW, GetClientRect, GetForegroundWindow, GetWindowThreadProcessId,
                IsIconic, IsWindow,
            },
        },
    },
};

pub type CaptureResult<T, E = String> = Result<T, E>;

fn fail(context: &str, error: impl std::fmt::Display) -> String {
    format!("{context}: {error}")
}

/// WinRT für den aktuellen Thread; beim Drop wieder abgemeldet.
pub struct WinRt;
impl WinRt {
    pub fn init() -> CaptureResult<Self> {
        unsafe { RoInitialize(RO_INIT_MULTITHREADED) }.map_err(|e| fail("WinRT", e))?;
        Ok(Self)
    }
}
impl Drop for WinRt {
    fn drop(&mut self) {
        unsafe { RoUninitialize() };
    }
}

/// Fenster- und Aufnahmekoordinaten in echten Bildschirmpixeln, unabhängig von
/// der Anzeigeskalierung.
pub fn per_monitor_dpi_thread() {
    unsafe {
        SetThreadDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct GameWindow {
    pub hwnd: HWND,
    pub pid: u32,
}

/// Das laufende Spielfenster — nur mit passender Klasse, Titel und Prozesspfad.
pub fn find_game() -> CaptureResult<GameWindow> {
    let hwnd =
        unsafe { FindWindowW(w!("RiotWindowClass"), w!("League of Legends (TM) Client")) }
            .map_err(|_| "Kein League-Spielfenster mit erwarteter Klasse und Titel".to_string())?;
    let mut pid = 0;
    unsafe {
        GetWindowThreadProcessId(hwnd, Some(&mut pid));
    }
    if pid == 0 {
        return Err("Kein verifizierbarer Spielprozess".into());
    }
    // Nur Dateipfad-Metadaten, ausdrücklich kein PROCESS_VM_READ.
    let handle = unsafe { OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid) }
        .map_err(|e| fail("Spielprozess-Pfad nicht lesbar", e))?;
    let mut buffer = [0u16; 32768];
    let mut len = buffer.len() as u32;
    let result = unsafe {
        QueryFullProcessImageNameW(
            handle,
            PROCESS_NAME_WIN32,
            PWSTR(buffer.as_mut_ptr()),
            &mut len,
        )
    };
    unsafe {
        let _ = CloseHandle(handle);
    }
    result.map_err(|e| fail("Spielprozess-Pfad", e))?;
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
    unsafe { GetForegroundWindow() == window.hwnd }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct WindowGeometry {
    /// Äußerer DWM-Rahmen = Größe der Aufnahme.
    pub frame: Rect,
    /// Clientbereich in Bildschirmpixeln.
    pub client: Rect,
    pub dpi: u32,
}

pub fn geometry(window: GameWindow) -> CaptureResult<WindowGeometry> {
    let hwnd = window.hwnd;
    if !unsafe { IsWindow(Some(hwnd)).as_bool() } || unsafe { IsIconic(hwnd).as_bool() } {
        return Err("Spielfenster fehlt oder ist minimiert".into());
    }
    let mut client = RECT::default();
    let mut frame = RECT::default();
    let mut origin = POINT::default();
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
        dpi: unsafe { GetDpiForWindow(hwnd) },
    })
}

/// Laufende Fensteraufnahme mit eigenem D3D11-Gerät.
pub struct Capture {
    device: ID3D11Device,
    context: ID3D11DeviceContext,
    session: GraphicsCaptureSession,
    pool: Direct3D11CaptureFramePool,
    size: SizeInt32,
    /// Staging-Textur + (Width, Height) des letzten Anlegens: der ROI ändert
    /// sich pro Session nie — jede Tick-neue Texturanlage kostet GPU-Zeit
    /// (Audit P1-1). Geometriewechsel bauen die ganze Vision neu auf.
    staging: Option<(ID3D11Texture2D, u32, u32)>,
}

impl Drop for Capture {
    fn drop(&mut self) {
        let _ = self.session.Close();
        let _ = self.pool.Close();
    }
}

impl Capture {
    /// `frame` muss der aktuelle DWM-Rahmen sein; widerspricht die Aufnahme ihm,
    /// wird nichts geraten.
    pub fn start(window: GameWindow, frame: Rect, borderless: bool) -> CaptureResult<Self> {
        if !GraphicsCaptureSession::IsSupported().unwrap_or(false) {
            return Err("Windows Graphics Capture nicht verfügbar".into());
        }
        let mut device = None;
        let mut context = None;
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
        let winrt: IDirect3DDevice = unsafe { CreateDirect3D11DeviceFromDXGIDevice(&dxgi) }
            .and_then(|device| device.cast())
            .map_err(|e| fail("WinRT-Gerät", e))?;
        let interop = windows::core::factory::<GraphicsCaptureItem, IGraphicsCaptureItemInterop>()
            .map_err(|e| fail("Capture-Interop", e))?;
        let item: GraphicsCaptureItem =
            unsafe { interop.CreateForWindow(window.hwnd) }.map_err(|e| fail("Capture-Ziel", e))?;
        let size = item.Size().map_err(|e| fail("Capture-Größe", e))?;
        if size.Width != frame.width as i32 || size.Height != frame.height as i32 {
            return Err("Aufnahme- und Fensterrahmen widersprechen sich".into());
        }
        let pool = Direct3D11CaptureFramePool::CreateFreeThreaded(
            &winrt,
            DirectXPixelFormat::B8G8R8A8UIntNormalized,
            2,
            size,
        )
        .map_err(|e| fail("Frame-Pool", e))?;
        let session = pool
            .CreateCaptureSession(&item)
            .map_err(|e| fail("Capture-Sitzung", e))?;
        let _ = session.SetIsCursorCaptureEnabled(false);
        // Der gelbe Windows-Rahmen fällt nur weg, wenn Windows dafür die
        // dokumentierte Freigabe erteilt. Ohne Freigabe bleibt er sichtbar.
        if borderless && borderless_allowed() {
            let _ = session.SetIsBorderRequired(false);
        }
        session
            .StartCapture()
            .map_err(|e| fail("Capture-Start", e))?;
        Ok(Self {
            device,
            context,
            session,
            pool,
            size,
            staging: None,
        })
    }

    /// Kopiert `region` (Aufnahmepixel) aus dem neuesten Frame in `out`.
    /// `Ok(false)`: seit dem letzten Aufruf kam kein neues Bild; `Ok(true)`:
    /// `out` enthält die gepackten BGRA-Pixel. Der Puffer bleibt beim Aufrufer
    /// und wird über Ticks wiederverwendet (Audit P1-1).
    pub fn latest(&mut self, region: Rect, out: &mut Vec<u8>) -> CaptureResult<bool> {
        let mut newest = None;
        while let Ok(frame) = self.pool.TryGetNextFrame() {
            if let Some(old) = newest.replace(frame) {
                let _ = old.Close();
            }
        }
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
                unsafe { access.GetInterface() }.map_err(|e| fail("Frame-Textur", e))?;
            self.copy_region(&texture, region, out)
        })();
        let _ = frame.Close();
        result.map(|_| true)
    }

    fn copy_region(
        &mut self,
        texture: &ID3D11Texture2D,
        region: Rect,
        out: &mut Vec<u8>,
    ) -> CaptureResult<()> {
        let mut desc = D3D11_TEXTURE2D_DESC::default();
        unsafe {
            texture.GetDesc(&mut desc);
        }
        if region.x < 0
            || region.y < 0
            || region.width == 0
            || region.height == 0
            || region.x as u32 + region.width > desc.Width
            || region.y as u32 + region.height > desc.Height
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
        // Nur neu anlegen, wenn keine (Width, Height)-passende Staging-Textur
        // existiert — der Copy-/Map-Pfad unten nutzt sie unverändert wieder.
        let recreate = !matches!(
            &self.staging,
            Some((_, width, height)) if *width == region.width && *height == region.height
        );
        if recreate {
            let mut staging = None;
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
        unsafe {
            self.context
                .CopySubresourceRegion(staging, 0, 0, 0, 0, texture, 0, Some(&source));
            self.context
                .Map(staging, 0, D3D11_MAP_READ, 0, Some(&mut mapped))
                .map_err(|e| fail("GPU-Puffer", e))?;
        }
        let packed = if mapped.pData.is_null() {
            None
        } else {
            (mapped.RowPitch as usize)
                .checked_mul(region.height as usize)
                .and_then(|size| {
                    let data =
                        unsafe { std::slice::from_raw_parts(mapped.pData.cast::<u8>(), size) };
                    packed_bgra_into(
                        out,
                        data,
                        region.width as usize,
                        region.height as usize,
                        mapped.RowPitch as usize,
                    )
                })
        };
        unsafe {
            self.context.Unmap(staging, 0);
        }
        packed.ok_or_else(|| "Ungültiger GPU-Puffer".into())
    }
}

fn borderless_allowed() -> bool {
    GraphicsCaptureAccess::RequestAccessAsync(GraphicsCaptureAccessKind::Borderless)
        .and_then(|operation| operation.get())
        .is_ok_and(|status| status == AppCapabilityAccessStatus::Allowed)
}

/// Lokale Texterkennung; nie Cloud.
pub struct Ocr {
    engine: OcrEngine,
}

impl Ocr {
    /// `language` im BCP-47-Format ("en-US"). Fehlt das Sprachpaket, gilt das
    /// Nutzerprofil (lateinische Schrift liest englische Kartennamen mit).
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

    pub fn max_dimension() -> u32 {
        OcrEngine::MaxImageDimension().unwrap_or(0)
    }

    /// Erkannte Textzeilen eines BGRA-Ausschnitts; nach drei Sekunden Abbruch.
    pub fn lines(&self, bgra: &[u8], width: u32, height: u32) -> CaptureResult<Vec<String>> {
        self.lines_cancellable(bgra, width, height, &|| false)
    }

    /// Der bestehende 5-ms-Wartepfad prüft den Opt-out mit; dafür ist weder
    /// ein zweiter Capture-Thread noch ein blockierendes Join nötig.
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
