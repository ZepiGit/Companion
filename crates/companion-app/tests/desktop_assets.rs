#![cfg(not(target_arch = "wasm32"))]

use companion_app::desktop::{embedded_asset, EMBEDDED_ASSETS};
use std::collections::BTreeSet;
use std::fs;
use std::path::{Path, PathBuf};

fn crate_root() -> &'static Path {
    Path::new(env!("CARGO_MANIFEST_DIR"))
}

fn files_under(root: &Path) -> Vec<PathBuf> {
    let mut files = Vec::new();
    for entry in fs::read_dir(root).expect("source directory is readable") {
        let path = entry.expect("directory entry is readable").path();
        if path.is_dir() {
            files.extend(files_under(&path));
        } else {
            files.push(path);
        }
    }
    files.sort();
    files
}

fn add_reference(reference: &str, paths: &mut BTreeSet<String>) {
    if reference == "assets/" {
        // The lookup's optional prefix is not a request for a file.
        return;
    }
    if reference.contains('{') {
        assert!(
            reference.starts_with("assets/ranks/{") && reference.ends_with("}.svg"),
            "unhandled dynamic asset reference: {reference}"
        );
        for file in files_under(&crate_root().join("assets/ranks")) {
            let relative = file
                .strip_prefix(crate_root())
                .expect("rank asset belongs to this crate")
                .to_str()
                .expect("rank asset path is UTF-8")
                .replace('\\', "/");
            paths.insert(relative);
        }
    } else {
        paths.insert(reference.to_owned());
    }
}

#[test]
fn every_rust_and_css_asset_url_resolves_without_filesystem_serving() {
    let mut paths = BTreeSet::new();
    for file in files_under(&crate_root().join("src")) {
        if file.extension().is_none_or(|extension| extension != "rs") {
            continue;
        }
        let source = fs::read_to_string(&file).expect("Rust source is readable");
        for part in source.split("\"assets/").skip(1) {
            let end = part.find('"').expect("asset reference string is closed");
            add_reference(&format!("assets/{}", &part[..end]), &mut paths);
        }
    }
    for entry in fs::read_dir(crate_root().join("assets")).expect("assets are readable") {
        let file = entry.expect("asset entry is readable").path();
        if file.extension().is_none_or(|extension| extension != "css") {
            continue;
        }
        let css = fs::read_to_string(&file).expect("CSS is readable");
        for part in css.split("url(").skip(1) {
            let end = part.find(')').expect("CSS URL is closed");
            let reference = part[..end].trim().trim_matches(['\'', '"']);
            add_reference(reference, &mut paths);
        }
    }
    assert!(
        !paths.is_empty(),
        "the URL scan must discover the shell assets"
    );
    // Read the builder's inventory so a newly supported tier cannot escape coverage.
    let ranks = include_str!("../../companion-core/src/profile_overview/ranks.rs");
    let tiers = ranks
        .split_once("const RANK_EMBLEM_TIERS:")
        .expect("rank emblem inventory exists")
        .1
        .split_once("= [")
        .expect("rank emblem inventory is an array")
        .1
        .split_once("];")
        .expect("rank emblem inventory is closed")
        .0;
    for tier in tiers.split('"').skip(1).step_by(2) {
        let path = companion_core::profile_overview::ranks::rank_tier_icon_url(tier)
            .expect("every emblem tier produces an asset URL");
        paths.insert(path);
    }
    for path in paths {
        assert!(embedded_asset(&path).is_some(), "unembedded URL: {path}");
    }
}

#[test]
fn embedded_table_preserves_every_asset_byte_and_its_mime_type() {
    let mut names = BTreeSet::new();
    for &(path, mime, bytes) in EMBEDDED_ASSETS {
        assert!(names.insert(path), "duplicate embedded path: {path}");
        let disk = fs::read(crate_root().join("assets").join(path))
            .expect("embedded asset exists on disk");
        assert_eq!(bytes, disk.as_slice(), "asset bytes differ: {path}");
        match Path::new(path).extension().and_then(|ext| ext.to_str()) {
            Some("svg") => {
                assert_eq!(mime, "image/svg+xml", "{path}");
                assert!(
                    std::str::from_utf8(bytes)
                        .expect("SVG is UTF-8")
                        .contains("<svg"),
                    "{path} is not an SVG"
                );
            }
            Some("ttf") => {
                assert_eq!(mime, "font/ttf", "{path}");
                assert!(bytes.starts_with(&[0, 1, 0, 0]), "{path} is not TrueType");
            }
            other => panic!("unrecognised embedded asset type: {path} ({other:?})"),
        }
        assert_eq!(embedded_asset(path), Some((mime, bytes)));
    }
}

#[test]
fn lookup_accepts_raw_uri_paths_and_cache_queries() {
    for &(path, mime, bytes) in EMBEDDED_ASSETS {
        for request in [
            format!("/{path}"),
            format!("assets/{path}"),
            format!("/assets/{path}?v=42"),
            format!("/assets/{path}#preview"),
        ] {
            assert_eq!(embedded_asset(&request), Some((mime, bytes)), "{request}");
        }
    }
    let brand = embedded_asset("brand-mark.svg");
    assert_eq!(embedded_asset("/assets/brand%2Dmark.svg?cache=1"), brand);
    assert_eq!(embedded_asset("/assets/%62rand-mark.svg"), brand);
    assert_eq!(
        embedded_asset("/assets/fonts%2FJetBrainsMono-Regular.ttf"),
        embedded_asset("fonts/JetBrainsMono-Regular.ttf")
    );
}

#[test]
fn lookup_rejects_traversal_unknown_files_and_invalid_encoding() {
    for path in [
        "",
        "/",
        "/assets/",
        "missing.svg",
        "/assets/missing.svg",
        "/assets/fonts/JetBrainsMono-OFL.txt",
        "/assets/../brand-mark.svg",
        "/assets/ranks/../brand-mark.svg",
        "/assets/./brand-mark.svg",
        "/assets/%2e%2e/brand-mark.svg",
        "/assets/%252e%252e/brand-mark.svg",
        "/assets/..%2fbrand-mark.svg",
        "/assets/..\\brand-mark.svg",
        "/assets/%5cbrand-mark.svg",
        "/assets/brand-mark.svg/extra",
        "/assets/brand-mark.svg%00",
        "/assets/brand-mark.svg%3fignored",
        "/assets/brand%mark.svg",
        "/assets/brand-mark.svg%",
        "/assets/brand-mark.svg%2",
        "/assets/%ff.svg",
        "/assets/Brand-mark.svg",
        "C:/assets/brand-mark.svg",
    ] {
        assert!(embedded_asset(path).is_none(), "unexpected asset: {path}");
    }
}
