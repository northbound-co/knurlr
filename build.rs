fn main() {
    #[cfg(windows)]
    {
        println!("cargo:rerun-if-changed=assets/knurlr.ico");
        winresource::WindowsResource::new()
            .set_icon("assets/knurlr.ico")
            .compile()
            .expect("the icon should embed");
    }
}
