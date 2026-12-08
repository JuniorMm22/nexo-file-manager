//! Al compilar para Windows, mete el icono y los datos del programa (nombre, versión,
//! autor) dentro del .exe, para que se vean en el Explorador y en el Administrador de tareas.

fn main() {
    println!("cargo:rerun-if-changed=assets/icon.ico");
    #[cfg(windows)]
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("windows") {
        let mut res = winresource::WindowsResource::new();
        res.set_icon("assets/icon.ico")
            .set("ProductName", "Nexo")
            .set("FileDescription", "Nexo — Explorador de archivos")
            .set("CompanyName", "JuniorMm22")
            .set("LegalCopyright", "© 2026 JuniorMm22 · GPL-3.0-or-later")
            .set("OriginalFilename", "nexo.exe");
        if let Err(e) = res.compile() {
            panic!("No se pudo agregar el icono al .exe: {e}");
        }
    }
}
