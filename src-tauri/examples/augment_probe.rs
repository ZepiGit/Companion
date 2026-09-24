//! Diagnose der Augment-Kartenerkennung mit genau dem Code des Overlays
//! (`augment_vision` + `augment_capture`). Nur explizit aufgerufen:
//!
//!   augment_probe --analyze-file <Katalog.json> <Bild> --mode <arena|mayhem>
//!   augment_probe --observe-league <Katalog.json> --mode <arena|mayhem>
//!
//! Keine Eingaben, keine Uploads, keine gespeicherten Bilder. `--observe-league`
//! lässt den gelben Windows-Aufnahmerahmen bewusst sichtbar.
#[cfg(windows)]
mod probe {
    use lol_companion::augment_capture::{self as capture, Capture, Ocr, WinRt};
    use lol_companion::augment_vision::{
        analysis_crop, card_frames, catalog_for_mode, crop_bgra, match_card, text_key, title_rect,
        title_scale, CatalogName, Rect,
    };
    use serde_json::{json, Value};
    use std::path::Path;
    use std::time::{Duration, Instant};

    type Result<T, E = Box<dyn std::error::Error>> = std::result::Result<T, E>;

    /// Diagnose-Signale über der Kartenfläche (Warnungen, Shop); die Runtime
    /// braucht sie nicht, weil ohne exakten Kartennamen kein Badge entsteht.
    const SIGNALS: &[&str] = &[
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
    ];
    const BLOCKING: &[&str] = &[
        "afk warning",
        "network warning",
        "reconnecting",
        "recommended",
        "all items",
        "item sets",
        "builds into",
        "disconnected",
    ];

    fn catalog(path: &Path, mode: &str) -> Result<Vec<CatalogName>> {
        let arena = match mode {
            "arena" => true,
            "mayhem" => false,
            _ => return Err("--mode muss arena oder mayhem sein".into()),
        };
        let body: Value = serde_json::from_slice(&std::fs::read(path)?)?;
        let entries = body.as_array().ok_or("Katalog muss ein Array sein")?;
        Ok(catalog_for_mode(
            entries.iter().filter_map(|entry| {
                Some((
                    entry["id"].as_i64()?,
                    entry["nameTRA"].as_str()?.to_string(),
                ))
            }),
            arena,
        ))
    }

    fn analyze_pixels(
        ocr: &Ocr,
        names: &[CatalogName],
        pixels: &[u8],
        frame: Rect,
    ) -> Result<Value> {
        let roi = analysis_crop(frame, frame).ok_or("Bildmaße ungeeignet")?;
        let (width, height) = (frame.width as usize, frame.height as usize);
        let started = Instant::now();
        let region =
            crop_bgra(pixels, width, height, roi, 1).ok_or("Analyseausschnitt ungültig")?;
        let scene = ocr.lines(&region, roi.width, roi.height)?;
        let signals: Vec<String> = scene
            .iter()
            .map(|line| text_key(line))
            .filter(|key| SIGNALS.contains(&key.as_str()))
            .collect();
        let blocked = signals.iter().any(|key| BLOCKING.contains(&key.as_str()));
        let frames = card_frames(
            &region,
            roi.width as usize,
            roi.height as usize,
            roi.width as usize * 4,
            height,
        );
        let mut cards = Vec::new();
        let mut recognized = 0;
        if !blocked {
            for (slot, rect) in frames.iter().enumerate() {
                let source = Rect {
                    x: rect.x + roi.x,
                    y: rect.y + roi.y,
                    ..*rect
                };
                let title = title_rect(source);
                let scale = title_scale(title);
                let bytes =
                    crop_bgra(pixels, width, height, title, scale).ok_or("Namensband ungültig")?;
                let lines = ocr.lines(
                    &bytes,
                    title.width * scale as u32,
                    title.height * scale as u32,
                )?;
                let evidence: Vec<Value> = match_card(&lines, names)
                    .map(|entry| {
                        vec![json!({"candidateIdentities": [{"id": entry.id, "name": entry.name}]})]
                    })
                    .unwrap_or_default();
                recognized += usize::from(!evidence.is_empty());
                cards.push(json!({"slot": slot, "cardRectPx": source, "nameEvidence": evidence}));
            }
        }
        Ok(json!({
            "kind": "offline_fixture_probe",
            "imagePx": frame,
            "analysisCropPx": roi,
            "candidateFrameCount": frames.len(),
            "blockedDialog": blocked,
            "uiSignals": signals,
            "cards": cards,
            "threeNamesRecognized": cards.len() == 3 && recognized == 3,
            "selectionState": "unverified",
            "elapsedMs": started.elapsed().as_millis(),
            "imagesSaved": false,
            "imagesUploaded": false,
        }))
    }

    fn analyze_file(names: &[CatalogName], image: &Path) -> Result<()> {
        use windows::{
            Graphics::Imaging::{
                BitmapAlphaMode, BitmapDecoder, BitmapPixelFormat, SoftwareBitmap,
            },
            Security::Cryptography::CryptographicBuffer,
            Storage::{FileAccessMode, Streams::FileRandomAccessStream},
        };
        let _winrt = WinRt::init()?;
        let ocr = Ocr::new(None)?;
        let absolute = std::fs::canonicalize(image)?;
        let path = absolute
            .to_string_lossy()
            .trim_start_matches(r"\\?\")
            .to_string();
        let stream = FileRandomAccessStream::OpenAsync(
            &windows::core::HSTRING::from(path),
            FileAccessMode::Read,
        )?
        .get()?;
        let decoder = BitmapDecoder::CreateAsync(&stream)?.get()?;
        let pixel_count = u64::from(decoder.PixelWidth()?) * u64::from(decoder.PixelHeight()?);
        if pixel_count == 0 || pixel_count > 16_777_216 {
            return Err("Bild überschreitet Diagnose-Pixellimit".into());
        }
        let source = decoder.GetSoftwareBitmapAsync()?.get()?;
        let bitmap = SoftwareBitmap::ConvertWithAlpha(
            &source,
            BitmapPixelFormat::Bgra8,
            BitmapAlphaMode::Ignore,
        )?;
        let frame = Rect {
            x: 0,
            y: 0,
            width: u32::try_from(bitmap.PixelWidth()?)?,
            height: u32::try_from(bitmap.PixelHeight()?)?,
        };
        let mut pixels = vec![0u8; frame.width as usize * frame.height as usize * 4];
        let buffer = CryptographicBuffer::CreateFromByteArray(&pixels)?;
        bitmap.CopyToBuffer(&buffer)?;
        let reader = windows::Storage::Streams::DataReader::FromBuffer(&buffer)?;
        reader.ReadBytes(&mut pixels)?;
        reader.Close()?;
        bitmap.Close()?;
        source.Close()?;
        stream.Close()?;
        let mut result = analyze_pixels(&ocr, names, &pixels, frame)?;
        result["image"] = json!(image
            .file_name()
            .map(|name| name.to_string_lossy().to_string()));
        println!("{result}");
        Ok(())
    }

    fn observe(names: &[CatalogName]) -> Result<()> {
        capture::per_monitor_dpi_thread();
        let _winrt = WinRt::init()?;
        let window = capture::find_game()?;
        let geometry = capture::geometry(window)?;
        let ocr = Ocr::new(None)?;
        let mut session = Capture::start(window, geometry.frame, false)?;
        let client = Rect {
            x: geometry.client.x - geometry.frame.x,
            y: geometry.client.y - geometry.frame.y,
            width: geometry.client.width,
            height: geometry.client.height,
        };
        let started = Instant::now();
        let mut count = 0;
        let mut pixels = Vec::new();
        while started.elapsed() < Duration::from_secs(8) && count < 2 {
            if !session.latest(client, &mut pixels)? {
                std::thread::sleep(Duration::from_millis(20));
                continue;
            }
            if capture::find_game()? != window || capture::geometry(window)? != geometry {
                return Err("Fenster oder Geometrie während der Aufnahme geändert".into());
            }
            let frame = Rect {
                x: 0,
                y: 0,
                ..client
            };
            let analysis = analyze_pixels(&ocr, names, &pixels, frame)?;
            count += 1;
            println!(
                "{}",
                json!({"kind": "capture_probe_only", "frame": count, "pid": window.pid,
                    "foreground": capture::is_foreground(window), "dpi": geometry.dpi,
                    "frameScreenPx": geometry.frame, "clientScreenPx": geometry.client,
                    "analysis": analysis, "imagesSaved": false, "imagesUploaded": false})
            );
        }
        if count == 0 {
            return Err("Keine Aufnahme innerhalb von acht Sekunden".into());
        }
        Ok(())
    }

    pub fn main() {
        let args: Vec<String> = std::env::args().skip(1).collect();
        let result = match args.as_slice() {
            [flag, catalog_path, image, mode_flag, mode]
                if flag == "--analyze-file" && mode_flag == "--mode" =>
            {
                catalog(Path::new(catalog_path), mode)
                    .and_then(|names| analyze_file(&names, Path::new(image)))
            }
            [flag, catalog_path, mode_flag, mode]
                if flag == "--observe-league" && mode_flag == "--mode" =>
            {
                catalog(Path::new(catalog_path), mode).and_then(|names| observe(&names))
            }
            _ => {
                eprintln!("Aufruf: augment_probe --analyze-file <Katalog.json> <Bild> --mode <arena|mayhem> | --observe-league <Katalog.json> --mode <arena|mayhem>");
                std::process::exit(2);
            }
        };
        if let Err(error) = result {
            eprintln!("Probe fehlgeschlagen: {error}");
            std::process::exit(1);
        }
    }
}

#[cfg(windows)]
fn main() {
    probe::main();
}

#[cfg(not(windows))]
fn main() {
    eprintln!("augment_probe läuft nur unter Windows.");
    std::process::exit(2);
}
