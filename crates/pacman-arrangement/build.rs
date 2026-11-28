//! Embed the application icon into Windows executables.

fn main() {
    println!("cargo:rerun-if-changed=assets/icon/pacman-arrangement.ico");
    #[cfg(windows)]
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("windows") {
        let mut resource = winresource::WindowsResource::new();
        resource.set_icon("assets/icon/pacman-arrangement.ico");
        if let Err(error) = resource.compile() {
            // A missing resource compiler only loses the Explorer icon; the
            // window still sets its icon at run time.
            println!("cargo:warning=executable icon not embedded: {error}");
        }
    }
}
