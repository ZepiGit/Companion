use companion_core::scoreboard::{detect, ScoreboardGeometry};
use std::{fs::File, io::BufReader, path::Path};

fn decode(path: &Path) -> (Vec<u8>, u32, u32) {
    let mut decoder = png::Decoder::new(BufReader::new(File::open(path).expect("fixture")));
    decoder.set_transformations(png::Transformations::EXPAND | png::Transformations::STRIP_16);
    let mut reader = decoder.read_info().expect("PNG header");
    let mut bytes = vec![0; reader.output_buffer_size().expect("PNG size")];
    let info = reader.next_frame(&mut bytes).expect("PNG pixels");
    let channels = info.color_type.samples();
    let mut bgra = Vec::with_capacity(info.width as usize * info.height as usize * 4);
    for p in bytes[..info.buffer_size()].chunks_exact(channels) {
        bgra.extend_from_slice(&[p[2], p[1], p[0], 255]);
    }
    (bgra, info.width, info.height)
}

fn fixture(name: &str) -> (Vec<u8>, u32, u32) {
    decode(
        &Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("tests/fixtures/scoreboard")
            .join(name),
    )
}

fn assert_geometry(g: &ScoreboardGeometry, scale: f64, tolerance: f64) {
    let near = |got: i32, expected: f64| {
        assert!(
            (f64::from(got) - expected * scale).abs() <= tolerance,
            "{got} != {} ± {tolerance}: {g:?}",
            expected * scale
        )
    };
    near(g.panel.x, 508.0);
    near(g.panel.y, 315.0);
    near(g.panel.x + g.panel.width as i32 - 1, 2048.0);
    near(g.panel.y + g.panel.height as i32, 931.0);
    near(g.header_separator_y, 407.0);
    near(g.seam_x, 1278.0);
    for (row, y) in g.rows.iter().zip([413., 515., 615., 716., 817.]) {
        near(row.y, y);
        near(row.height as i32, 101.0);
    }
}

#[test]
fn scoreboard_matches_measured_geometry() {
    let (pixels, w, h) = fixture("scoreboard-2560x1440-hud055.png");
    let g = detect(&pixels, w, h, w as usize * 4).expect("scoreboard geometry");
    assert_geometry(&g, 1.0, 3.0);
    assert_eq!((g.client_width, g.client_height), (w, h));
}

#[test]
fn closed_scoreboard_has_no_geometry() {
    let (pixels, w, h) = fixture("no-scoreboard-2560x1440.png");
    assert_eq!(detect(&pixels, w, h, w as usize * 4), None);
}

#[test]
fn downscaled_scoreboard_uses_image_features() {
    let (pixels, w, h) = fixture("scoreboard-2560x1440-hud055.png");
    let (nw, nh) = (w * 3 / 4, h * 3 / 4);
    let mut scaled = vec![0; nw as usize * nh as usize * 4];
    for y in 0..nh as usize {
        for x in 0..nw as usize {
            let src =
                ((y * h as usize / nh as usize) * w as usize + x * w as usize / nw as usize) * 4;
            let dst = (y * nw as usize + x) * 4;
            scaled[dst..dst + 4].copy_from_slice(&pixels[src..src + 4]);
        }
    }
    assert_geometry(
        &detect(&scaled, nw, nh, nw as usize * 4).expect("scaled scoreboard"),
        0.75,
        4.0,
    );
}

#[test]
fn malformed_buffers_are_rejected() {
    assert_eq!(detect(&[], 2560, 1440, 10240), None);
    assert_eq!(detect(&[0; 400], 100, 100, 1), None);
    assert_eq!(detect(&[], u32::MAX, u32::MAX, usize::MAX), None);
}
