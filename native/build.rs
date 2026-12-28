fn main() {
    println!("cargo:rerun-if-changed=../build/icon.ico");
    println!("cargo:rerun-if-changed=shell.rc");
    embed_resource::compile("shell.rc", embed_resource::NONE)
        .manifest_required()
        .unwrap();
}
