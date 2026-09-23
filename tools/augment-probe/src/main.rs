use companion_augment_probe::{analysis_crop, card_frames, crop_bgra, packed_bgra, text_key, Rect};
use serde_json::{json, Value};
use std::{
    path::Path,
    time::{Duration, Instant},
};
use windows::{
    core::{w, Interface, PWSTR},
    Graphics::{
        Capture::{Direct3D11CaptureFramePool, GraphicsCaptureItem, GraphicsCaptureSession},
        DirectX::{Direct3D11::IDirect3DDevice, DirectXPixelFormat},
        Imaging::{BitmapAlphaMode, BitmapPixelFormat, SoftwareBitmap},
    },
    Media::Ocr::OcrEngine,
    Security::Cryptography::CryptographicBuffer,
    Win32::{
        Foundation::{CloseHandle, HMODULE, HWND, POINT, RECT},
        Graphics::{
            Direct3D::D3D_DRIVER_TYPE_HARDWARE,
            Direct3D11::*,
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

type Result<T> = std::result::Result<T, Box<dyn std::error::Error>>;

struct Runtime;
impl Drop for Runtime {
    fn drop(&mut self) {
        unsafe {
            RoUninitialize();
        }
    }
}
struct Capture {
    session: GraphicsCaptureSession,
    pool: Direct3D11CaptureFramePool,
}
impl Drop for Capture {
    fn drop(&mut self) {
        let _ = self.session.Close();
        let _ = self.pool.Close();
    }
}

fn verified_game() -> Result<(HWND, u32)> {
    let hwnd =
        unsafe { FindWindowW(w!("RiotWindowClass"), w!("League of Legends (TM) Client")) }
            .map_err(|_| "Kein sichtbares League-Spiel-Fenster mit erwarteter Klasse und Titel")?;
    let mut pid = 0;
    unsafe {
        GetWindowThreadProcessId(hwnd, Some(&mut pid));
    }
    if pid == 0 {
        return Err("Kein verifizierbarer Spielprozess".into());
    }
    // Nur Dateipfad-Metadaten, ausdrücklich kein PROCESS_VM_READ.
    let handle =
        unsafe { OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid) }.map_err(|error| {
            format!("Fensterbesitzer-Dateipfad nicht lesbar; kein Capture: {error}")
        })?;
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
    result?;
    let path = String::from_utf16(&buffer[..len as usize])?;
    if !path
        .replace('/', "\\")
        .to_lowercase()
        .ends_with("\\league of legends\\game\\league of legends.exe")
    {
        return Err("Fenster gehört nicht zum League-Spielpfad".into());
    }
    Ok((hwnd, pid))
}

fn geometry(hwnd: HWND) -> Result<(Rect, Rect)> {
    if !unsafe { IsWindow(Some(hwnd)).as_bool() } || unsafe { IsIconic(hwnd).as_bool() } {
        return Err("Spielfenster fehlt oder ist minimiert".into());
    }
    let mut client = RECT::default();
    let mut frame = RECT::default();
    let mut origin = POINT::default();
    unsafe {
        GetClientRect(hwnd, &mut client)?;
        if !ClientToScreen(hwnd, &mut origin).as_bool() {
            return Err("Client-Ursprung unbekannt".into());
        }
        DwmGetWindowAttribute(
            hwnd,
            DWMWA_EXTENDED_FRAME_BOUNDS,
            (&mut frame as *mut RECT).cast(),
            std::mem::size_of::<RECT>() as u32,
        )?;
    }
    let width = u32::try_from(client.right - client.left)?;
    let height = u32::try_from(client.bottom - client.top)?;
    Ok((
        Rect {
            x: frame.left,
            y: frame.top,
            width: u32::try_from(frame.right - frame.left)?,
            height: u32::try_from(frame.bottom - frame.top)?,
        },
        Rect {
            x: origin.x,
            y: origin.y,
            width,
            height,
        },
    ))
}

fn copy_crop(
    device: &ID3D11Device,
    context: &ID3D11DeviceContext,
    texture: &ID3D11Texture2D,
    roi: Rect,
) -> Result<Vec<u8>> {
    let mut desc = D3D11_TEXTURE2D_DESC::default();
    unsafe {
        texture.GetDesc(&mut desc);
    }
    if roi.x < 0
        || roi.y < 0
        || roi.x as u32 + roi.width > desc.Width
        || roi.y as u32 + roi.height > desc.Height
    {
        return Err("ROI liegt außerhalb der Textur".into());
    }
    desc.Width = roi.width;
    desc.Height = roi.height;
    desc.MipLevels = 1;
    desc.ArraySize = 1;
    desc.Usage = D3D11_USAGE_STAGING;
    desc.BindFlags = 0;
    desc.CPUAccessFlags = D3D11_CPU_ACCESS_READ.0 as u32;
    desc.MiscFlags = 0;
    let mut staging = None;
    unsafe {
        device.CreateTexture2D(&desc, None, Some(&mut staging))?;
    }
    let staging = staging.ok_or("Staging-Textur fehlt")?;
    let region = D3D11_BOX {
        left: roi.x as u32,
        top: roi.y as u32,
        front: 0,
        right: roi.x as u32 + roi.width,
        bottom: roi.y as u32 + roi.height,
        back: 1,
    };
    let mut mapped = D3D11_MAPPED_SUBRESOURCE::default();
    unsafe {
        context.CopySubresourceRegion(&staging, 0, 0, 0, 0, texture, 0, Some(&region));
        context.Map(&staging, 0, D3D11_MAP_READ, 0, Some(&mut mapped))?;
    }
    let size = (mapped.RowPitch as usize).checked_mul(roi.height as usize);
    let bytes = if mapped.pData.is_null() {
        None
    } else {
        size.and_then(|size| {
            let data = unsafe { std::slice::from_raw_parts(mapped.pData.cast::<u8>(), size) };
            packed_bgra(
                data,
                roi.width as usize,
                roi.height as usize,
                mapped.RowPitch as usize,
            )
        })
    };
    unsafe {
        context.Unmap(&staging, 0);
    }
    bytes.ok_or_else(|| "Ungültiger GPU-Puffer".into())
}

fn recognize_crop(engine: &OcrEngine, entries: &[Value], bgra: &[u8], roi: Rect) -> Result<Value> {
    if roi.width > OcrEngine::MaxImageDimension()? || roi.height > OcrEngine::MaxImageDimension()? {
        return Err("OCR-Ausschnitt zu groß".into());
    }
    let buffer = CryptographicBuffer::CreateFromByteArray(bgra)?;
    let bitmap = SoftwareBitmap::CreateCopyWithAlphaFromBuffer(
        &buffer,
        BitmapPixelFormat::Bgra8,
        roi.width as i32,
        roi.height as i32,
        BitmapAlphaMode::Ignore,
    )?;
    let ocr_start = Instant::now();
    let operation = engine.RecognizeAsync(&bitmap)?;
    while operation.Status()?.0 == 0 {
        if ocr_start.elapsed() > Duration::from_secs(3) {
            let _ = operation.Cancel();
            let _ = bitmap.Close();
            return Err("Lokale OCR nach drei Sekunden abgebrochen".into());
        }
        std::thread::sleep(Duration::from_millis(10));
    }
    let result = operation.GetResults();
    let _ = bitmap.Close();
    let result = result?;
    let mut matches = Vec::new();
    let mut ui_signals = Vec::new();
    let lines = result.Lines()?;
    for line in &lines {
        let key = text_key(&line.Text()?.to_string());
        let candidates: Vec<Value> = entries.iter().filter(|a| a["nameTRA"].as_str().is_some_and(|n| text_key(n) == key)).map(|a| json!({"id":a["id"],"sourceKey":a["augmentNameId"],"name":a["nameTRA"],"rarity":a["rarity"]})).collect();
        if !candidates.is_empty() {
            let mut bounds = [f64::INFINITY, f64::INFINITY, 0.0_f64, 0.0_f64];
            for word in line.Words()? {
                let r = word.BoundingRect()?;
                bounds[0] = bounds[0].min(f64::from(r.X));
                bounds[1] = bounds[1].min(f64::from(r.Y));
                bounds[2] = bounds[2].max(f64::from(r.X + r.Width));
                bounds[3] = bounds[3].max(f64::from(r.Y + r.Height));
            }
            let center_fraction = (bounds[0] + bounds[2]) / 2.0 / f64::from(roi.width);
            matches.push(json!({"candidateIdentities":candidates,"textRectInCropPx":bounds,"horizontalCenterFraction":center_fraction}));
        }
        if [
            "afk warning",
            "network warning",
            "reconnecting",
            "recommended",
            "all items",
            "item sets",
            "builds into",
            "disconnected",
            "choose an augment",
            "select an augment",
            "reroll",
            "hide",
            "show",
            "show augments",
            "hide augments",
        ]
        .contains(&key.as_str())
        {
            ui_signals.push(key);
        }
    }
    Ok(
        json!({"ocrMs":ocr_start.elapsed().as_millis(),"lineCount":lines.Size()?,"matchedCatalogNames":matches,"uiSignals":ui_signals}),
    )
}

fn analyze_pixels(
    engine: &OcrEngine,
    entries: &[Value],
    pixels: &[u8],
    frame: Rect,
) -> Result<Value> {
    let roi = analysis_crop(frame, frame).ok_or("Bildmaße ungeeignet")?;
    let width = frame.width as usize;
    let height = frame.height as usize;
    let start = Instant::now();
    let region = crop_bgra(pixels, width, height, roi, 1).ok_or("Diagnoseausschnitt ungültig")?;
    let scene = recognize_crop(
        engine,
        entries,
        &region,
        Rect {
            x: 0,
            y: 0,
            width: roi.width,
            height: roi.height,
        },
    )?;
    let blocked = scene["uiSignals"].as_array().is_some_and(|signals| {
        signals.iter().any(|s| {
            matches!(
                s.as_str(),
                Some(
                    "afk warning"
                        | "network warning"
                        | "reconnecting"
                        | "recommended"
                        | "all items"
                        | "item sets"
                        | "builds into"
                        | "disconnected"
                )
            )
        })
    });
    let frames = card_frames(
        &region,
        roi.width as usize,
        roi.height as usize,
        roi.width as usize * 4,
        height,
    );
    let mut cards = Vec::new();
    if !blocked {
        for (slot, r) in frames.iter().enumerate() {
            let source = Rect {
                x: r.x + roi.x,
                y: r.y + roi.y,
                width: r.width,
                height: r.height,
            };
            let title = Rect {
                x: source.x + (source.width / 20) as i32,
                y: source.y + (source.height * 38 / 100) as i32,
                width: source.width * 90 / 100,
                height: source.height * 24 / 100,
            };
            let scale = if title.height < 100 { 3 } else { 2 };
            let bytes = crop_bgra(pixels, width, height, title, scale)
                .ok_or("Karten-Namensausschnitt ungültig")?;
            let ocr = recognize_crop(
                engine,
                entries,
                &bytes,
                Rect {
                    x: 0,
                    y: 0,
                    width: title.width * scale as u32,
                    height: title.height * scale as u32,
                },
            )?;
            cards.push(
                json!({"slot":slot,"cardRectPx":source,"nameEvidence":ocr["matchedCatalogNames"]}),
            );
        }
    }
    let names_complete = cards.len() == 3
        && cards
            .iter()
            .all(|c| c["nameEvidence"].as_array().is_some_and(|a| a.len() == 1));
    Ok(
        json!({"kind":"offline_fixture_probe","imagePx":frame,"analysisCropPx":roi,"candidateFrameCount":frames.len(),"blockedDialog":blocked,"uiSignals":scene["uiSignals"],"cards":cards,"threeNamesRecognized":names_complete,"selectionState":"unverified","identityMode":"unresolved","elapsedMs":start.elapsed().as_millis(),"imagesSaved":false,"imagesUploaded":false}),
    )
}

fn analyze_image_file(catalog_path: &Path, image_path: &Path) -> Result<()> {
    use windows::{
        Graphics::Imaging::BitmapDecoder,
        Storage::{FileAccessMode, Streams::FileRandomAccessStream},
    };
    let catalog: Value = serde_json::from_slice(&std::fs::read(catalog_path)?)?;
    let entries = catalog.as_array().ok_or("Katalog muss ein Array sein")?;
    unsafe {
        RoInitialize(RO_INIT_MULTITHREADED)?;
    }
    let _runtime = Runtime;
    let languages: Vec<String> = OcrEngine::AvailableRecognizerLanguages()?
        .into_iter()
        .filter_map(|l| l.LanguageTag().ok().map(|t| t.to_string()))
        .collect();
    eprintln!("Installierte lokale OCR-Sprachen: {}", languages.join(", "));
    let engine = OcrEngine::TryCreateFromUserProfileLanguages()
        .map_err(|error| format!("Kein lokales OCR-Profil verfügbar: {error}"))?;
    let absolute = std::fs::canonicalize(image_path)?;
    let path_text = absolute
        .to_string_lossy()
        .trim_start_matches(r"\\?\")
        .to_string();
    let stream = FileRandomAccessStream::OpenAsync(
        &windows::core::HSTRING::from(path_text),
        FileAccessMode::Read,
    )?
    .get()?;
    let decoder = BitmapDecoder::CreateAsync(&stream)?.get()?;
    let pixel_count = u64::from(decoder.PixelWidth()?) * u64::from(decoder.PixelHeight()?);
    if pixel_count == 0 || pixel_count > 16_777_216 {
        return Err("Offline-Bild überschreitet Diagnose-Pixellimit".into());
    }
    let source = decoder.GetSoftwareBitmapAsync()?.get()?;
    let bitmap = SoftwareBitmap::ConvertWithAlpha(
        &source,
        BitmapPixelFormat::Bgra8,
        BitmapAlphaMode::Ignore,
    )?;
    let width = u32::try_from(bitmap.PixelWidth()?)?;
    let height = u32::try_from(bitmap.PixelHeight()?)?;
    let frame = Rect {
        x: 0,
        y: 0,
        width,
        height,
    };
    analysis_crop(frame, frame).ok_or("Bildmaße ungeeignet")?;
    let mut pixels = vec![0u8; width as usize * height as usize * 4];
    let buffer = CryptographicBuffer::CreateFromByteArray(&pixels)?;
    bitmap.CopyToBuffer(&buffer)?;
    let reader = windows::Storage::Streams::DataReader::FromBuffer(&buffer)?;
    reader.ReadBytes(&mut pixels)?;
    reader.Close()?;
    bitmap.Close()?;
    source.Close()?;
    stream.Close()?;
    let mut result = analyze_pixels(&engine, entries, &pixels, frame)?;
    result["image"] = json!(image_path
        .file_name()
        .map(|n| n.to_string_lossy().to_string()));
    println!("{result}");
    Ok(())
}

fn run(catalog_path: &Path) -> Result<()> {
    let catalog: Value = serde_json::from_slice(&std::fs::read(catalog_path)?)?;
    let entries = catalog.as_array().ok_or("Katalog muss ein Array sein")?;
    let (hwnd, pid) = verified_game()?;
    let (frame_rect, client_rect) = geometry(hwnd)?;
    let roi =
        analysis_crop(frame_rect, client_rect).ok_or("Client-Geometrie nicht im Capture-Frame")?;
    unsafe {
        RoInitialize(RO_INIT_MULTITHREADED)?;
    }
    let _runtime = Runtime;
    if !GraphicsCaptureSession::IsSupported()? {
        return Err("Windows Graphics Capture nicht verfügbar".into());
    }
    let engine = OcrEngine::TryCreateFromUserProfileLanguages()
        .map_err(|error| format!("Lokales OCR-Sprachpaket nicht verfügbar: {error}"))?;
    if roi.width > OcrEngine::MaxImageDimension()? || roi.height > OcrEngine::MaxImageDimension()? {
        return Err("Diagnose-ROI überschreitet lokale OCR-Grenze".into());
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
        )?;
    }
    let device = device.ok_or("D3D11-Gerät fehlt")?;
    let context = context.ok_or("D3D11-Kontext fehlt")?;
    let dxgi: IDXGIDevice = device.cast()?;
    let winrt: IDirect3DDevice = unsafe { CreateDirect3D11DeviceFromDXGIDevice(&dxgi)? }.cast()?;
    let interop = windows::core::factory::<GraphicsCaptureItem, IGraphicsCaptureItemInterop>()?;
    let item: GraphicsCaptureItem = unsafe { interop.CreateForWindow(hwnd)? };
    let size = item.Size()?;
    if size.Width != frame_rect.width as i32 || size.Height != frame_rect.height as i32 {
        return Err("WGC- und DWM-Rahmen widersprechen sich; kein geratenes Mapping".into());
    }
    let pool = Direct3D11CaptureFramePool::CreateFreeThreaded(
        &winrt,
        DirectXPixelFormat::B8G8R8A8UIntNormalized,
        2,
        size,
    )?;
    let session = pool.CreateCaptureSession(&item)?;
    session.SetIsCursorCaptureEnabled(false)?;
    // Windows-Capture-Rahmen bleibt sichtbar; kein rahmenloser Consent-Bypass.
    let capture = Capture { session, pool };
    capture.session.StartCapture()?;
    let start = Instant::now();
    let mut count = 0;
    let mut previous_time = None;
    while start.elapsed() < Duration::from_secs(8) && count < 2 {
        let frame = match capture.pool.TryGetNextFrame() {
            Ok(frame) => frame,
            Err(_) => {
                std::thread::sleep(Duration::from_millis(20));
                continue;
            }
        };
        let observed = (|| -> Result<Value> {
            if verified_game()? != (hwnd, pid) || geometry(hwnd)? != (frame_rect, client_rect) {
                return Err("Fenster/Prozess/Geometrie während Capture geändert".into());
            }
            let size_now = frame.ContentSize()?;
            if size_now.Width != size.Width || size_now.Height != size.Height {
                return Err("Capture-Größe geändert".into());
            }
            let timestamp = frame.SystemRelativeTime()?.Duration;
            if previous_time.is_some_and(|t| timestamp <= t) {
                return Err("Kein frischer Capture-Zeitstempel".into());
            }
            previous_time = Some(timestamp);
            let access: IDirect3DDxgiInterfaceAccess = frame.Surface()?.cast()?;
            let texture: ID3D11Texture2D = unsafe { access.GetInterface()? };
            let client_capture = Rect {
                x: client_rect.x - frame_rect.x,
                y: client_rect.y - frame_rect.y,
                width: client_rect.width,
                height: client_rect.height,
            };
            let bytes = copy_crop(&device, &context, &texture, client_capture)?;
            let non_black = bytes
                .as_chunks::<4>()
                .0
                .iter()
                .filter(|p| p[0] > 8 || p[1] > 8 || p[2] > 8)
                .count();
            if non_black < (roi.width as usize * roi.height as usize) / 100 {
                return Err("Schwarzbild oder nahezu leerer Bereich".into());
            }
            let analysis = analyze_pixels(
                &engine,
                entries,
                &bytes,
                Rect {
                    x: 0,
                    y: 0,
                    width: client_rect.width,
                    height: client_rect.height,
                },
            )?;
            Ok(
                json!({"kind":"capture_probe_only","frame":count+1,"pid":pid,"foreground":unsafe{GetForegroundWindow()}==hwnd,"dpi":unsafe{GetDpiForWindow(hwnd)},"frameScreenPx":frame_rect,"clientScreenPx":client_rect,"captureQpc100ns":timestamp,"analysis":analysis,"selectionState":"unverified","imagesSaved":false,"imagesUploaded":false}),
            )
        })();
        let _ = frame.Close();
        println!("{}", observed?);
        count += 1;
    }
    if count == 0 {
        return Err("Keine Capture-Frames innerhalb von acht Sekunden".into());
    }
    Ok(())
}

fn main() {
    let args: Vec<_> = std::env::args_os().collect();
    let result = if args.len() == 3 && args[1] == "--observe-league" {
        unsafe {
            SetThreadDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
        }
        run(Path::new(&args[2]))
    } else if args.len() == 4 && args[1] == "--analyze-file" {
        analyze_image_file(Path::new(&args[2]), Path::new(&args[3]))
    } else {
        eprintln!("Nur Diagnose: --observe-league <Katalog.json> oder --analyze-file <Katalog.json> <Bild.png>. Kein produktiver Auswahl-Detektor; keine Eingaben/Uploads. Live-Aufnahme nur explizit, mit Windows-Rahmen.");
        std::process::exit(2);
    };
    if let Err(error) = result {
        eprintln!("Probe geschlossen fehlgeschlagen: {error}");
        std::process::exit(1);
    }
}
