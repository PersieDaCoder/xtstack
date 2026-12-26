fn main() {
    println!("cargo:rerun-if-changed=../../packaging/icon/ado-hub.ico");
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() != Ok("windows") {
        return;
    }
    winresource::WindowsResource::new()
        .set_icon("../../packaging/icon/ado-hub.ico")
        .set("ProductName", "ADO Hub")
        .set("FileDescription", "ADO Hub")
        .set("OriginalFilename", "ado-hub.exe")
        .compile()
        .expect("cannot add the icon and the version to the exe");
}
