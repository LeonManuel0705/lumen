use std::path::{Path, PathBuf};
use std::process::Command;

const MEMORY_BYTES: u64 = 4 * 1024 * 1024;

fn main() {
    let workspace_root = workspace_root();

    let kernel_target_dir = workspace_root.join("target").join("kernel");

    println!("\x1b[35m[lumen]\x1b[0m building kernel (release)...");
    let status = Command::new("cargo")
        .current_dir(&workspace_root)
        .env("CARGO_TARGET_DIR", &kernel_target_dir)
        .env("LUMEN_KEYBOARD", keyboard_layout())
        .args([
            "build",
            "-p",
            "lumen-kernel",
            "--release",
            "--target",
            "x86_64-unknown-none",
            "-Z",
            "build-std=core,compiler_builtins,alloc",
            "-Z",
            "build-std-features=compiler-builtins-mem",
        ])
        .status()
        .expect("failed to run cargo build for kernel");
    assert!(status.success(), "kernel build failed");

    let kernel_elf = kernel_target_dir
        .join("x86_64-unknown-none")
        .join("release")
        .join("lumen-kernel");

    let out_dir = workspace_root.join("target").join("lumen");
    std::fs::create_dir_all(&out_dir).unwrap();
    let bios_image = out_dir.join("lumen-bios.img");

    println!("\x1b[35m[lumen]\x1b[0m assembling BIOS disk image...");
    let mut boot_config = bootloader::BootConfig::default();
    boot_config.frame_buffer_logging = false;
    boot_config.frame_buffer.minimum_framebuffer_width = Some(1280);
    boot_config.frame_buffer.minimum_framebuffer_height = Some(720);
    bootloader::BiosBoot::new(&kernel_elf)
        .set_boot_config(&boot_config)
        .create_disk_image(&bios_image)
        .expect("failed to create disk image");

    if std::env::var_os("LUMEN_BUILD_ONLY").is_some() {
        println!("\x1b[35m[lumen]\x1b[0m wrote {}", bios_image.display());
        return;
    }

    println!("\x1b[35m[lumen]\x1b[0m booting in QEMU...");
    let display = std::env::var("LUMEN_DISPLAY").unwrap_or_else(|_| "default,show-cursor=on".into());
    let clock = std::env::var("LUMEN_CLOCK").unwrap_or_else(|_| "localtime".into());
    let extra = std::env::var("LUMEN_QEMU_ARGS").unwrap_or_default();
    let mut qemu = Command::new("qemu-system-x86_64");
    qemu.args([
        "-drive",
        &format!("format=raw,file={}", bios_image.display()),
        "-m",
        "512M",
        "-serial",
        "stdio",
        "-display",
        &display,
        "-rtc",
        &format!("base={clock}"),
        "-no-reboot",
        "-nic",
        "none",
    ]);
    let audio = std::env::var("LUMEN_AUDIO").unwrap_or_else(|_| default_audio().into());
    if let Some(memory) = memory_disk(&workspace_root) {
        qemu.args(["-drive", &format!("if=none,id=memory,format=raw,file={}", memory.display())]);
        qemu.args(["-device", "ide-hd,drive=memory,bus=ide.0,unit=1,serial=LUMEN-MEMORY,werror=report"]);
    }
    qemu.args(["-audiodev", &format!("{audio},id=speaker"), "-device", "AC97,audiodev=speaker"]);
    qemu.args(extra.split_whitespace());
    let status = qemu
        .status()
        .expect("failed to launch qemu-system-x86_64");

    if !status.success() {
        eprintln!("qemu exited with status: {status}");
        std::process::exit(status.code().unwrap_or(1));
    }
}

fn memory_disk(workspace_root: &Path) -> Option<PathBuf> {
    let path = match std::env::var("LUMEN_MEMORY") {
        Ok(chosen) if chosen == "none" => return None,
        Ok(chosen) => PathBuf::from(chosen),
        Err(_) => workspace_root.join("memory.img"),
    };
    if !path.exists() {
        let blank = std::fs::File::create(&path).and_then(|file| file.set_len(MEMORY_BYTES));
        blank.expect("failed to create the memory disk");
    }
    Some(path)
}

fn keyboard_layout() -> String {
    if let Ok(chosen) = std::env::var("LUMEN_KEYBOARD") {
        return chosen;
    }
    let source = Command::new("defaults")
        .args(["read", "com.apple.HIToolbox", "AppleCurrentKeyboardLayoutInputSourceID"])
        .output()
        .map(|found| String::from_utf8_lossy(&found.stdout).into_owned())
        .unwrap_or_default();
    let is_german = ["German", "Austrian", "QWERTZ"].iter().any(|name| source.contains(name));
    if is_german { "de" } else { "us" }.into()
}

fn default_audio() -> &'static str {
    if cfg!(target_os = "macos") { "coreaudio" } else { "none" }
}

fn workspace_root() -> PathBuf {
    let manifest = Path::new(env!("CARGO_MANIFEST_DIR"));
    manifest.parent().unwrap().to_path_buf()
}
