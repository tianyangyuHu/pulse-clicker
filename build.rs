fn main() {
    println!("cargo:rerun-if-changed=assets/app.ico");
    println!("cargo:rerun-if-changed=assets/app_icon_64.rgba");

    #[cfg(windows)]
    {
        let mut res = winresource::WindowsResource::new();
        res.set_icon("assets/app.ico");
        res.set("ProductName", "PulseClicker");
        res.set(
            "FileDescription",
            "PulseClicker - Native Windows Auto Clicker",
        );
        res.set("OriginalFilename", "pulse-clicker.exe");
        res.set("LegalCopyright", "MIT License");
        if let Err(err) = res.compile() {
            panic!("failed to compile Windows resources: {err}");
        }
    }
}
