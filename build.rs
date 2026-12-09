fn main() {
    println!("cargo:rerun-if-changed=assets/nova.ico");
    #[cfg(windows)]
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("windows") {
        let mut res = winresource::WindowsResource::new();
        res.set_icon("assets/nova.ico").set("FileDescription", "Nova").set("ProductName", "Nova");
        res.compile().expect("embed assets/nova.ico");
    }
}
