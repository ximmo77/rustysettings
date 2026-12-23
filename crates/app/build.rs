fn main() {
    println!("cargo:rerun-if-changed=app.rc");
    println!("cargo:rerun-if-changed=res/app.ico");
    println!("cargo:rerun-if-changed=layout.json");
    embed_resource::compile("app.rc", embed_resource::NONE).manifest_optional().expect("the icon and version of the program");
}
