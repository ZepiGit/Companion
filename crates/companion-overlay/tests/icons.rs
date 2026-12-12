//! Oracle for `icons::IconCache`: item icons arrive as base64 PNG from the
//! backend's `get_image`, decode on the fetching task and become textures on
//! the UI thread. Until then the panel holds a placeholder.

use std::future::Future;
use std::pin::Pin;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use base64::Engine;
use companion_overlay::icons::{decode_png, Icon, IconCache};
use companion_overlay::writes::WriteHost;
use serde_json::{json, Value};

const URL: &str = "https://ddragon.leagueoflegends.com/cdn/16.18.1/img/item/6653.png";

fn encode(
    width: u32,
    height: u32,
    color: png::ColorType,
    depth: png::BitDepth,
    data: &[u8],
) -> Vec<u8> {
    encode_with(width, height, color, depth, data, |_| {})
}

fn encode_with(
    width: u32,
    height: u32,
    color: png::ColorType,
    depth: png::BitDepth,
    data: &[u8],
    configure: impl FnOnce(&mut png::Encoder<'_, &mut Vec<u8>>),
) -> Vec<u8> {
    let mut bytes = Vec::new();
    {
        let mut encoder = png::Encoder::new(&mut bytes, width, height);
        encoder.set_color(color);
        encoder.set_depth(depth);
        configure(&mut encoder);
        let mut writer = encoder.write_header().expect("png header");
        writer.write_image_data(data).expect("png data");
    }
    bytes
}

fn base64_of(bytes: &[u8]) -> String {
    base64::engine::general_purpose::STANDARD.encode(bytes)
}

fn rgba_png(width: u32, height: u32) -> String {
    let data = vec![0x80; (width * height * 4) as usize];
    base64_of(&encode(
        width,
        height,
        png::ColorType::Rgba,
        png::BitDepth::Eight,
        &data,
    ))
}

#[test]
fn an_unknown_url_is_pending_and_asked_for_exactly_once() {
    let ctx = egui::Context::default();
    let (cache, mut requests) = IconCache::new();
    assert!(matches!(cache.icon(&ctx, URL), Icon::Pending));
    assert!(matches!(cache.icon(&ctx, URL), Icon::Pending));
    assert_eq!(requests.try_recv().as_deref(), Ok(URL));
    assert!(
        requests.try_recv().is_err(),
        "the second look is not a request"
    );
}

#[test]
fn a_detached_cache_stays_pending_until_an_image_is_delivered() {
    let ctx = egui::Context::default();
    let cache = IconCache::detached();
    assert!(matches!(cache.icon(&ctx, URL), Icon::Pending));
    assert!(
        matches!(cache.icon(&ctx, URL), Icon::Pending),
        "no look queues a request a detached cache could be asked through"
    );
    cache.deliver(URL, Ok(rgba_png(4, 4)));
    assert!(matches!(cache.icon(&ctx, URL), Icon::Ready(_)));
}

#[test]
fn a_delivered_png_becomes_a_texture_of_its_own_size() {
    let ctx = egui::Context::default();
    let (cache, _requests) = IconCache::new();
    cache.icon(&ctx, URL);
    cache.deliver(URL, Ok(rgba_png(64, 64)));
    match cache.icon(&ctx, URL) {
        Icon::Ready(texture) => assert_eq!(texture.size(), [64, 64]),
        other => panic!("expected a texture, got {other:?}"),
    }
}

/// Panels look every icon up in every frame: the decoded image is uploaded
/// on the first look and every later look hands out that same texture.
#[test]
fn a_delivered_icon_is_uploaded_once_and_reused() {
    let ctx = egui::Context::default();
    let (cache, _requests) = IconCache::new();
    cache.icon(&ctx, URL);
    cache.deliver(URL, Ok(rgba_png(16, 16)));
    let looks: Vec<egui::TextureId> = (0..3)
        .map(|_| match cache.icon(&ctx, URL) {
            Icon::Ready(texture) => texture.id(),
            other => panic!("expected a texture, got {other:?}"),
        })
        .collect();
    assert!(
        looks.iter().all(|id| *id == looks[0]),
        "every look reuses the first upload: {looks:?}"
    );
}

#[test]
fn a_broken_reply_marks_the_icon_failed() {
    let ctx = egui::Context::default();
    let (cache, _requests) = IconCache::new();
    let cases: [(&str, Result<String, String>); 4] = [
        ("host error", Err("refused".to_owned())),
        ("not base64", Ok("%%%".to_owned())),
        ("not a png", Ok(base64_of(b"plain text, no image"))),
        // A catalog icon is 64 px; a multi-megapixel image is not one.
        ("too large", Ok(rgba_png(2048, 2048))),
    ];
    for (index, (label, reply)) in cases.into_iter().enumerate() {
        let url = format!("{URL}?{index}");
        cache.icon(&ctx, &url);
        cache.deliver(&url, reply);
        assert!(
            matches!(cache.icon(&ctx, &url), Icon::Failed),
            "{label} must fail"
        );
    }
}

#[test]
fn a_host_error_is_asked_for_again_after_the_back_off() {
    // A transient failure (the CDN down for a moment, a host timeout) must not
    // turn the icon into its text for the rest of the overlay process.
    let ctx = egui::Context::default();
    let (cache, mut requests) = IconCache::new();
    cache.icon(&ctx, URL);
    assert_eq!(requests.try_recv().as_deref(), Ok(URL));
    cache.deliver(URL, Err("timeout".to_owned()));
    assert!(matches!(cache.icon(&ctx, URL), Icon::Failed));
    assert!(
        requests.try_recv().is_err(),
        "not asked again inside the back-off"
    );

    let (cache, mut requests) = IconCache::new();
    let cache = cache.with_retry_after(Duration::ZERO);
    cache.icon(&ctx, URL);
    assert_eq!(requests.try_recv().as_deref(), Ok(URL));
    cache.deliver(URL, Err("timeout".to_owned()));
    assert!(
        matches!(cache.icon(&ctx, URL), Icon::Pending),
        "after the back-off the look asks again"
    );
    assert_eq!(requests.try_recv().as_deref(), Ok(URL));
    assert!(matches!(cache.icon(&ctx, URL), Icon::Pending));
    assert!(requests.try_recv().is_err(), "asked once per failure");
    cache.deliver(URL, Ok(rgba_png(8, 8)));
    assert!(matches!(cache.icon(&ctx, URL), Icon::Ready(_)));
}

#[test]
fn bytes_that_are_no_icon_are_not_asked_for_again() {
    // The host answered; asking again would bring the same bytes.
    let ctx = egui::Context::default();
    let (cache, mut requests) = IconCache::new();
    let cache = cache.with_retry_after(Duration::ZERO);
    cache.icon(&ctx, URL);
    assert_eq!(requests.try_recv().as_deref(), Ok(URL));
    cache.deliver(URL, Ok(base64_of(b"plain text, no image")));
    assert!(matches!(cache.icon(&ctx, URL), Icon::Failed));
    assert!(matches!(cache.icon(&ctx, URL), Icon::Failed));
    assert!(requests.try_recv().is_err());
}

#[test]
fn a_detached_cache_keeps_a_host_error_failed() {
    // Nobody could answer a second request: the panel keeps the item name
    // instead of a placeholder that never fills.
    let ctx = egui::Context::default();
    let cache = IconCache::detached().with_retry_after(Duration::ZERO);
    cache.icon(&ctx, URL);
    cache.deliver(URL, Err("refused".to_owned()));
    assert!(matches!(cache.icon(&ctx, URL), Icon::Failed));
}

#[test]
fn every_png_colour_type_decodes_to_straight_rgba() {
    // Data Dragon serves RGBA, but a palette, grey or 16-bit icon must not
    // paint garbage.
    let rgba = encode(
        1,
        1,
        png::ColorType::Rgba,
        png::BitDepth::Eight,
        &[10, 20, 30, 255],
    );
    assert_eq!(
        decode_png(&rgba).expect("rgba").pixels[0].to_array(),
        [10, 20, 30, 255]
    );

    let rgb = encode(
        1,
        1,
        png::ColorType::Rgb,
        png::BitDepth::Eight,
        &[10, 20, 30],
    );
    assert_eq!(
        decode_png(&rgb).expect("rgb").pixels[0].to_array(),
        [10, 20, 30, 255]
    );

    let grey = encode(1, 1, png::ColorType::Grayscale, png::BitDepth::Eight, &[77]);
    assert_eq!(
        decode_png(&grey).expect("grey").pixels[0].to_array(),
        [77, 77, 77, 255]
    );

    let grey_alpha = encode(
        1,
        1,
        png::ColorType::GrayscaleAlpha,
        png::BitDepth::Eight,
        &[200, 100],
    );
    let image = decode_png(&grey_alpha).expect("grey alpha");
    assert_eq!(image.pixels[0].to_array()[3], 100);

    let palette = encode_with(
        1,
        1,
        png::ColorType::Indexed,
        png::BitDepth::Eight,
        &[1],
        |encoder| {
            encoder.set_palette(vec![0, 0, 0, 200, 100, 50]);
        },
    );
    assert_eq!(
        decode_png(&palette).expect("palette").pixels[0].to_array(),
        [200, 100, 50, 255]
    );

    let sixteen = encode(
        1,
        1,
        png::ColorType::Rgb,
        png::BitDepth::Sixteen,
        &[0xff, 0x00, 0x80, 0x00, 0x10, 0x00],
    );
    assert_eq!(
        decode_png(&sixteen).expect("16 bit").pixels[0].to_array(),
        [0xff, 0x80, 0x10, 255]
    );
}

/// Records the commands the fetch loop sends and answers from a table.
struct FakeHost {
    calls: Mutex<Vec<(String, Value)>>,
    reply: Result<Value, String>,
}

impl WriteHost for FakeHost {
    fn invoke(
        &self,
        command: &'static str,
        args: Value,
    ) -> Pin<Box<dyn Future<Output = Result<Value, String>> + Send>> {
        self.calls
            .lock()
            .expect("calls mutex")
            .push((command.to_owned(), args));
        let reply = self.reply.clone();
        Box::pin(async move { reply })
    }
}

#[tokio::test]
async fn the_fetch_loop_asks_get_image_and_stores_the_answer() {
    let ctx = egui::Context::default();
    let (cache, requests) = IconCache::new();
    let host = Arc::new(FakeHost {
        calls: Mutex::new(Vec::new()),
        reply: Ok(json!(rgba_png(8, 8))),
    });
    cache.icon(&ctx, URL);
    let loop_cache = cache.clone();
    let loop_host: Arc<dyn WriteHost> = host.clone();
    let task = tokio::spawn(async move { loop_cache.serve(requests, loop_host).await });

    // The loop ends when the last sender is gone; the cache holds it, so the
    // test polls for the texture instead.
    for _ in 0..200 {
        if matches!(cache.icon(&ctx, URL), Icon::Ready(_)) {
            break;
        }
        tokio::time::sleep(std::time::Duration::from_millis(10)).await;
    }
    assert!(matches!(cache.icon(&ctx, URL), Icon::Ready(_)));
    task.abort();
    let calls = host.calls.lock().expect("calls mutex").clone();
    assert_eq!(calls, vec![("get_image".to_owned(), json!({ "url": URL }))]);
}

#[tokio::test]
async fn a_failing_host_marks_the_icon_failed_and_the_loop_goes_on() {
    let ctx = egui::Context::default();
    let (cache, requests) = IconCache::new();
    let host = Arc::new(FakeHost {
        calls: Mutex::new(Vec::new()),
        reply: Err("Bild-URL nicht erlaubt".to_owned()),
    });
    cache.icon(&ctx, URL);
    cache.icon(&ctx, &format!("{URL}?second"));
    let loop_cache = cache.clone();
    let loop_host: Arc<dyn WriteHost> = host.clone();
    let task = tokio::spawn(async move { loop_cache.serve(requests, loop_host).await });
    for _ in 0..200 {
        if host.calls.lock().expect("calls mutex").len() == 2 {
            break;
        }
        tokio::time::sleep(std::time::Duration::from_millis(10)).await;
    }
    tokio::time::sleep(std::time::Duration::from_millis(20)).await;
    assert!(matches!(cache.icon(&ctx, URL), Icon::Failed));
    assert!(matches!(
        cache.icon(&ctx, &format!("{URL}?second")),
        Icon::Failed
    ));
    task.abort();
}
