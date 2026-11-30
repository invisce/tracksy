#![cfg_attr(
    all(not(debug_assertions), target_os = "windows"),
    windows_subsystem = "windows"
)]

fn main() {
    let original = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |panic| {
        // GUI launches have no stderr surface; preserve startup failures locally for diagnosis.
        if let Some(root) = std::env::var_os("APPDATA") {
            use std::io::Write;
            let root = std::path::PathBuf::from(root).join("com.tracksy.app");
            if std::fs::create_dir_all(&root).is_ok() {
                if let Ok(mut log) = std::fs::OpenOptions::new()
                    .create(true)
                    .append(true)
                    .open(root.join("startup.log"))
                {
                    let _ = writeln!(
                        log,
                        "{}: {panic}",
                        std::thread::current().name().unwrap_or("unnamed")
                    );
                }
            }
        }
        original(panic);
    }));
    tracksy_lib::run();
}
