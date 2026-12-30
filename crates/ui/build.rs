fn main() {
    slint_build::compile("ui/main.slint").expect("the interface compiles");
    println!("cargo:rerun-if-changed=../../assets/icon.ico");
    winresource::WindowsResource::new()
        .set_icon("../../assets/icon.ico")
        .set("ProductName", "TV Launcher")
        .set("FileDescription", "TV Launcher")
        .compile()
        .expect("the resources compile");
}
