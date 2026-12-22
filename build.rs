//! Compile la fenêtre de réglages, et pose dans l'exécutable les icônes et la
//! description visible dans Propriétés > Détails.

use std::path::Path;

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let style = slint_build::CompilerConfiguration::new().with_style("fluent".into());
    slint_build::compile_with_config("ui/reglages.slint", style)?;

    let logos = Path::new(env!("CARGO_MANIFEST_DIR")).join("assets/logo");
    let version = env!("CARGO_PKG_VERSION");
    let mut nombres: Vec<u16> = version.split(['.', '-', '+']).take(3).map(|n| n.parse().unwrap_or(0)).collect();
    nombres.resize(3, 0);
    let virgules = format!("{},{},{},0", nombres[0], nombres[1], nombres[2]);
    let mut rc = String::from("#pragma code_page(65001)\n");
    // Numéros repris dans src/appli.rs (`icone_pour`).
    for (numero, nom) in [(1, "nostos.ico"), (2, "nostos-attente.ico"), (3, "nostos-force.ico")] {
        let chemin = logos.join(nom);
        println!("cargo:rerun-if-changed={}", chemin.display());
        rc += &format!("{numero} ICON \"{}\"\n", chemin.display().to_string().replace('\\', "\\\\"));
    }
    println!("cargo:rerun-if-changed=build.rs");
    rc += &format!(
        r#"1 VERSIONINFO
FILEVERSION {virgules}
PRODUCTVERSION {virgules}
FILEFLAGSMASK 0x3fL
FILEFLAGS 0x0L
FILEOS 0x40004L
FILETYPE 0x1L
FILESUBTYPE 0x0L
BEGIN
    BLOCK "StringFileInfo"
    BEGIN
        BLOCK "040C04B0"
        BEGIN
            VALUE "CompanyName", "Venacity"
            VALUE "FileDescription", "Nostos"
            VALUE "FileVersion", "{version}"
            VALUE "InternalName", "nostos"
            VALUE "OriginalFilename", "nostos.exe"
            VALUE "ProductName", "Nostos"
            VALUE "ProductVersion", "{version}"
        END
    END
    BLOCK "VarFileInfo"
    BEGIN
        VALUE "Translation", 0x40C, 1200
    END
END
"#
    );
    let sortie = Path::new(&std::env::var("OUT_DIR")?).join("nostos.rc");
    std::fs::write(&sortie, rc)?;
    embed_resource::compile(&sortie, embed_resource::NONE).manifest_optional()?;
    Ok(())
}
