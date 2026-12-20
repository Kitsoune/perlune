fn main() {
    println!("cargo:rerun-if-changed=assets/icon.ico");
    let builds_with_msvc = std::env::var("CARGO_CFG_TARGET_ENV").is_ok_and(|env| env == "msvc");
    if builds_with_msvc {
        winresource::WindowsResource::new()
            .set_icon("assets/icon.ico")
            .compile()
            .expect("the icon is embedded in the executable");
    }
}
