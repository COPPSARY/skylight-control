//! Icon and version, which Windows shows when it asks for permission.
fn main() {
    println!("cargo:rerun-if-changed=build.rs");
    #[cfg(windows)]
    windows();
}

#[cfg(windows)]
fn windows() {
    let var = |name: &str| std::env::var(name).unwrap();
    let icon = format!("{}/../app/assets/app.ico", var("CARGO_MANIFEST_DIR")).replace('\\', "/");
    println!("cargo:rerun-if-changed={icon}");
    let version = var("CARGO_PKG_VERSION");
    let numbers = format!("{},0", version.split('-').next().unwrap().replace('.', ","));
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
      VALUE "FileDescription", "Skylight Control helper"
      VALUE "ProductName", "Skylight Control"
      VALUE "FileVersion", "{version}"
      VALUE "ProductVersion", "{version}"
      VALUE "LegalCopyright", "Skylight Control contributors, GPL-3.0-only"
      VALUE "OriginalFilename", "skylight-control-helper.exe"
    }}
  }}
  BLOCK "VarFileInfo" {{ VALUE "Translation", 0x409, 1200 }}
}}
"#
    );
    let file = std::path::Path::new(&var("OUT_DIR")).join("helper.rc");
    std::fs::write(&file, about).unwrap();
    embed_resource::compile(&file, embed_resource::NONE).manifest_optional().unwrap();
    // It is started with rights from a folder the user can write to. So Windows may only take its
    // own libraries from its own folder, and none that somebody put next to it.
    println!("cargo:rustc-link-arg-bins=/DEPENDENTLOADFLAG:0x800");
}
