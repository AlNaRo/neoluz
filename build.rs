//! Mete el icono y los datos de versión en el .exe. Si no se puede, se compila igual sin ellos.
fn main() {
    println!("cargo:rerun-if-changed=recursos/icono.ico");
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("windows") {
        let mut r = winresource::WindowsResource::new();
        r.set_icon("recursos/icono.ico").set("ProductName", "NeoLuz").set("FileDescription", "NeoLuz");
        if let Err(e) = r.compile() {
            println!("cargo:warning=sin icono en el .exe: {e}");
        }
    }
}
