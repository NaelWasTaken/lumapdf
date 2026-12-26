#[cfg(windows)]
fn main() {
    let mut res = winres::WindowsResource::new();
    res.set_icon("assets/icon.ico");
    res.set("CompanyName", "naelta");
    res.set("ProductName", "LumaPDF");
    res.set("FileDescription", "LumaPDF - Lightweight PDF Reader");
    res.set("LegalCopyright", "Copyright (c) 2026 naelta");
    res.set("OriginalFilename", "lumapdf.exe");
    res.set("InternalName", "lumapdf");
    if let Err(err) = res.compile() {
        eprintln!("warning: failed to embed Windows resource metadata: {err}");
    }
}

#[cfg(not(windows))]
fn main() {}
