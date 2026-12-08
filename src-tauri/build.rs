fn main() {
    // RC.EXE riceve male i percorsi con apostrofo (bug di escape in tauri-winres) e il
    // profilo utente ne contiene uno. Si copia l'icona in OUT_DIR, che sta fuori dal
    // profilo grazie a .cargo/config.toml, e si passa quel percorso.
    let out = std::path::PathBuf::from(std::env::var("OUT_DIR").unwrap()).join("icon.ico");
    std::fs::copy("icons/icon.ico", &out).expect("copia dell'icona");
    println!("cargo:rerun-if-changed=icons/icon.ico");
    // whisper.cpp usa Vulkan (voce sul PC): vulkan-1.dll si carica solo al primo uso, così l'app
    // parte anche su un PC senza Vulkan; lì `voce::vulkan_presente()` impedisce di usarlo e il
    // telefono riconosce da solo (Vosk)
    if std::env::var("CARGO_CFG_TARGET_ENV").as_deref() == Ok("msvc") {
        println!("cargo:rustc-link-arg=/DELAYLOAD:vulkan-1.dll");
        println!("cargo:rustc-link-arg=delayimp.lib");
    }
    let windows = tauri_build::WindowsAttributes::new().window_icon_path(&out);
    tauri_build::try_build(tauri_build::Attributes::new().windows_attributes(windows))
        .expect("errore in tauri-build");
}
