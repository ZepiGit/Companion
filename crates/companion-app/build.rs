fn main() -> std::io::Result<()> {
    println!("cargo:rerun-if-changed=Cargo.toml");
    println!("cargo:rerun-if-changed=icons/icon.ico");

    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("windows") {
        let mut resource = winresource::WindowsResource::new();
        if std::env::var("CARGO_CFG_TARGET_ENV").as_deref() == Ok("gnu") {
            // windres re-quotes absolute include paths incorrectly when they contain spaces.
            std::env::set_var("CARGO_MANIFEST_DIR", ".");
            resource.set_toolkit_path(".");
        }
        resource
            .set_icon("icons/icon.ico")
            .set("ProductName", "LoL Companion")
            .set("FileDescription", "LoL Companion")
            .compile()?;
    }

    Ok(())
}
