//! Gives the programs the icon and the name of the launcher.

fn main() {
    println!("cargo:rerun-if-changed=../../assets/icon.ico");
    let mut resource = winresource::WindowsResource::new();
    resource
        .set_icon("../../assets/icon.ico")
        .set("ProductName", "TV Launcher")
        .set("FileDescription", "TV Launcher");
    // Not the examples, as the fake game would then have the name of the launcher.
    for program in ["tv-agent", "tv-launcher"] {
        resource
            .compile_for(program)
            .expect("the resources compile");
    }
}
