fn main() {
    println!("cargo:rerun-if-changed=assets/framebird.ico");
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() != Ok("windows") {
        return;
    }
    let out = std::path::PathBuf::from(std::env::var_os("OUT_DIR").unwrap());
    for (bin, file, description) in [
        ("framebird", "Framebird.exe", "Framebird image browser"),
        (
            "framebird-cli",
            "framebird-cli.exe",
            "Framebird command-line search and downloader",
        ),
    ] {
        let dir = out.join(bin);
        std::fs::create_dir_all(&dir).unwrap();
        winresource::WindowsResource::new()
            .set_output_directory(dir.to_str().unwrap())
            .set_icon("assets/framebird.ico")
            .set("ProductName", "Framebird")
            .set("InternalName", bin)
            .set("OriginalFilename", file)
            .set("FileDescription", description)
            .compile_for(bin)
            .expect("Windows SDK resource compiler required");
    }
}
