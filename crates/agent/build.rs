//! Gives the programs the icon and the name of the launcher.

fn main() {
    println!("cargo:rerun-if-changed=../../assets/icon.ico");
    winresource::WindowsResource::new()
        .set_icon("../../assets/icon.ico")
        .set("ProductName", "TV Launcher")
        .set("FileDescription", "TV Launcher")
        .compile()
        .expect("the resources compile");
}
