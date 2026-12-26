fn main() {
    println!("cargo:rerun-if-changed=../../packaging/icon/xtstack.ico");
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() != Ok("windows") {
        return;
    }
    winresource::WindowsResource::new()
        .set_icon("../../packaging/icon/xtstack.ico")
        .set("ProductName", "XTStack")
        .set("FileDescription", "XTStack")
        .set("OriginalFilename", "xtstack.exe")
        .compile()
        .expect("cannot add the icon and the version to the exe");
}
