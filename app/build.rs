use std::{env, fs, path::PathBuf};

fn main() {
    println!("cargo:rerun-if-changed=assets/proxmox-desktop.ico");
    if env::var("CARGO_CFG_TARGET_OS").as_deref() != Ok("windows")
        || env::var("CARGO_CFG_TARGET_ENV").as_deref() != Ok("msvc")
    {
        return;
    }
    let out = PathBuf::from(env::var_os("OUT_DIR").expect("OUT_DIR"));
    let icon = PathBuf::from(env::var_os("CARGO_MANIFEST_DIR").expect("manifest"))
        .join("assets/proxmox-desktop.ico");
    let script = out.join("proxmox-desktop.rc");
    let resource = out.join("proxmox-desktop.res");
    let escaped = icon.to_string_lossy().replace('\\', "\\\\");
    fs::write(&script, format!("1 ICON \"{escaped}\"\n")).expect("write icon resource");
    let target = env::var("TARGET").expect("TARGET");
    let mut compiler = find_msvc_tools::find(&target, "rc.exe").expect("Windows SDK resource compiler");
    let status = compiler.arg("/fo").arg(&resource).arg(&script).status().expect("compile icon resource");
    assert!(status.success(), "Windows icon resource compilation failed");
    println!("cargo:rustc-link-arg-bin=proxmox-desktop={}", resource.display());
}
