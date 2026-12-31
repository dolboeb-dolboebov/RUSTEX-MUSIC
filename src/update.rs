use eframe::egui;
use std::{process::Command, time::Duration};

const API: &str = "https://github.com/dolboeb-dolboebov/RUSTEX-MUSIC/releases/latest";
const DOWNLOAD: &str = "https://github.com/dolboeb-dolboebov/RUSTEX-MUSIC/releases/latest/download/RUSTEX-MUSIC-Installer.zip";

fn version(tag: &str) -> Option<[u32; 3]> {
    let mut parts = tag.strip_prefix('v').unwrap_or(tag).split('.');
    let values = [
        parts.next()?.parse().ok()?,
        parts.next()?.parse().ok()?,
        parts.next()?.parse().ok()?,
    ];
    parts.next().is_none().then_some(values)
}

async fn available() -> Option<bool> {
    let response = reqwest::Client::builder()
        .user_agent("RUSTEX-MUSIC")
        .timeout(Duration::from_secs(8))
        .redirect(reqwest::redirect::Policy::none())
        .build()
        .ok()?
        .head(API)
        .send()
        .await
        .ok()?;
    let location = response
        .headers()
        .get(reqwest::header::LOCATION)?
        .to_str()
        .ok()?;
    let tag =
        location.strip_prefix("https://github.com/dolboeb-dolboebov/RUSTEX-MUSIC/releases/tag/")?;
    Some(version(tag)? > version(env!("CARGO_PKG_VERSION"))?)
}

#[test]
#[ignore = "checks public GitHub release"]
fn public_version() {
    let rt = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .unwrap();
    assert!(rt.block_on(available()).is_some());
}
pub fn check(worker: &crate::worker::Worker, ctx: egui::Context) {
    worker.spawn(move || async move {
        if available().await != Some(true) {
            return;
        }
        let _ = tokio::task::spawn_blocking(move || {
            let Ok(exe) = std::env::current_exe() else {
                return;
            };
            let status = Command::new(exe).arg("--update-prompt").status();
            if status.is_ok_and(|s| s.code() == Some(10)) {
                std::thread::sleep(Duration::from_millis(450));
                ctx.send_viewport_cmd(egui::ViewportCommand::Focus);
                ctx.request_repaint();
            }
        })
        .await;
    });
}

#[link(name = "kernel32")]
unsafe extern "system" {
    fn AllocConsole() -> i32;
    fn SetConsoleTitleW(title: *const u16) -> i32;
}
#[link(name = "shell32")]
unsafe extern "system" {
    fn ShellExecuteW(
        hwnd: isize,
        action: *const u16,
        file: *const u16,
        args: *const u16,
        dir: *const u16,
        show: i32,
    ) -> isize;
}
#[link(name = "msvcrt")]
unsafe extern "C" {
    fn _getwch() -> u16;
}

pub fn prompt() {
    use std::ptr::null;
    let wide = |s: &str| s.encode_utf16().chain([0]).collect::<Vec<_>>();
    // The console belongs only to the helper so closing it cannot close the player.
    if unsafe { AllocConsole() } == 0 {
        return;
    }
    unsafe {
        SetConsoleTitleW(wide("RUSTEX MUSIC").as_ptr());
    }
    println!(
        "Доступна новая версия RUSTEX MUSIC. Скачать обновление?\nY — скачать   Любая другая клавиша — пропустить"
    );
    if unsafe { _getwch() } == u16::from(b'Y') {
        // SW_SHOWNOACTIVATE asks the browser to stay behind the player.
        let result =
            unsafe { ShellExecuteW(0, null(), wide(DOWNLOAD).as_ptr(), null(), null(), 4) };
        if result > 32 {
            std::process::exit(10)
        }
        println!("Не удалось открыть браузер. Ссылка для скачивания:\n{DOWNLOAD}");
        unsafe {
            _getwch();
        }
    }
}

#[test]
fn release_order() {
    assert!(version("v0.10.0") > version("0.3.0"));
    assert_eq!(version("v0.3.0"), version("0.3.0"));
    assert_eq!(version("v1.0.0-beta"), None);
}
