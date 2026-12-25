//! Icon, version and manifest, which only a Windows program has.
fn main() {
    println!("cargo:rerun-if-changed=build.rs");
    #[cfg(windows)]
    windows();
}

#[cfg(windows)]
fn windows() {
    println!("cargo:rerun-if-changed=assets/app.ico");
    println!("cargo:rerun-if-changed=app.manifest");
    let var = |name: &str| std::env::var(name).unwrap();
    let (folder, version) = (var("CARGO_MANIFEST_DIR"), var("CARGO_PKG_VERSION"));
    let numbers = format!("{},0", version.split('-').next().unwrap().replace('.', ","));
    // Task Manager and the list of startup apps show the description.
    let about = format!(
        r#"1 ICON "{icon}"
1 VERSIONINFO
FILEVERSION {numbers}
PRODUCTVERSION {numbers}
{{
  BLOCK "StringFileInfo"
  {{
    BLOCK "040904B0"
    {{
      VALUE "FileDescription", "Skylight Control"
      VALUE "ProductName", "Skylight Control"
      VALUE "FileVersion", "{version}"
      VALUE "ProductVersion", "{version}"
      VALUE "LegalCopyright", "Skylight Control contributors, GPL-3.0-only"
      VALUE "OriginalFilename", "skylight-control.exe"
    }}
  }}
  BLOCK "VarFileInfo" {{ VALUE "Translation", 0x409, 1200 }}
}}
"#,
        icon = format!("{folder}/assets/app.ico").replace('\\', "/"),
    );
    let file = std::path::Path::new(&var("OUT_DIR")).join("app.rc");
    std::fs::write(&file, about).unwrap();
    embed_resource::compile(&file, embed_resource::NONE).manifest_optional().unwrap();
    println!("cargo:rustc-link-arg-bins=/MANIFEST:EMBED");
    println!("cargo:rustc-link-arg-bins=/MANIFESTINPUT:{folder}\\app.manifest");
}
