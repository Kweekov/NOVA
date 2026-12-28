fn main() {
    println!("cargo:rerun-if-changed=assets/nova.ico");
    winres::WindowsResource::new()
        .set_icon("assets/nova.ico")
        .set("ProductName", "NOVA")
        .set("FileDescription", "NOVA · Игры и звук")
        .compile()
        .unwrap();
}
