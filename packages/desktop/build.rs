fn main() {
    #[cfg(windows)]
    {
        let mut resource = winresource::WindowsResource::new();
        resource.set_icon("assets/YaMusic.ico");
        resource.set("ProductName", "YaMusic");
        resource.set("FileDescription", "YaMusic");
        resource
            .compile()
            .expect("the Windows resource with the app icon compiles");
    }
    println!("cargo:rerun-if-changed=assets/YaMusic.ico");
}
