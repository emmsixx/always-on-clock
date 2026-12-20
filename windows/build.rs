fn main() {
    #[cfg(windows)]
    {
        println!("cargo:rerun-if-changed=../src-tauri/icons/icon.ico");
        println!("cargo:rerun-if-changed=app.manifest");
        winresource::WindowsResource::new()
            .set_icon("../src-tauri/icons/icon.ico")
            .set_manifest_file("app.manifest")
            .set("ProductName", "Always On Clock")
            .set("FileDescription", "Always On Clock")
            .compile()
            .expect("Could not embed Windows icon and DPI manifest");
    }
}
