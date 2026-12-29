fn main() {
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() != Ok("windows") {
        return;
    }
    let mut r = winresource::WindowsResource::new();
    if !cfg!(windows) {
        r.set_windres_path("x86_64-w64-mingw32-windres").set_ar_path("x86_64-w64-mingw32-ar");
    }
    r.set_icon("assets/icon.ico").set("ProductName", "Minimalist Clip Board").set("FileDescription", "Minimalist Clip Board");
    r.compile().expect("Windows resources");
}
