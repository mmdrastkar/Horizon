use std::{env, path::PathBuf, process::Command};

fn main() {
    println!("cargo:rerun-if-changed=assets/horizon.ico");
    println!("cargo:rerun-if-changed=assets/horizon.rc");
    if env::var("TARGET").unwrap() == "x86_64-pc-windows-gnu" {
        let object = PathBuf::from(env::var_os("OUT_DIR").unwrap()).join("horizon.o");
        let status = Command::new("windres")
            .args(["-i", "assets/horizon.rc", "-O", "coff", "-o"])
            .arg(&object)
            .status()
            .expect("Install MinGW windres to build the Windows icon");
        assert!(status.success(), "Could not compile Horizon resources");
        println!("cargo:rustc-link-arg={}", object.display());
    }
}
