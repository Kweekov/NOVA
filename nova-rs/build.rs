fn main() {
    println!("cargo:rerun-if-changed=native/dx.cpp");
    cc::Build::new()
        .cpp(true)
        .std("c++17")
        .flag("/EHsc")
        .file("native/dx.cpp")
        .compile("nova_dx");
    println!("cargo:rerun-if-changed=assets/nova.ico");
    winres::WindowsResource::new()
        .set_icon("assets/nova.ico")
        .set("ProductName", "NOVA")
        .set("FileDescription", "NOVA · Игры и звук")
        .compile()
        .unwrap();
}
