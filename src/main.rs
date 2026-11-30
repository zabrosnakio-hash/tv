#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use eframe::egui;
use image::ImageReader;
use serde::Deserialize;
use std::{
    fs,
    path::PathBuf,
    sync::mpsc::{self, Receiver, Sender},
    thread,
    time::{Duration, Instant},
};
use winreg::{enums::HKEY_CURRENT_USER, RegKey};

const APP_NAME: &str = "UmaWallpaper";
const INTERVAL: Duration = Duration::from_secs(60);
const API: &str = "https://danbooru.donmai.us/posts.json";
const RUN_KEY: &str = r"Software\Microsoft\Windows\CurrentVersion\Run";

#[derive(Deserialize)]
struct Post {
    id: u64,
    file_url: Option<String>,
    file_ext: Option<String>,
    rating: Option<String>,
    tag_string_character: Option<String>,
    tag_string: Option<String>,
}

enum WorkerMessage {
    Finished(Result<(String, String), String>),
}

struct UmaApp {
    status: String,
    current_art: String,
    source: String,
    running: bool,
    busy: bool,
    next_at: Option<Instant>,
    tx: Sender<WorkerMessage>,
    rx: Receiver<WorkerMessage>,
    autostart: bool,
    background_start: bool,
}

impl UmaApp {
    fn new(background_start: bool) -> Self {
        let (tx, rx) = mpsc::channel();
        let autostart = startup_enabled();
        let mut app = Self {
            status: "Ожидание приказа тренера…".into(),
            current_art: "Текущий арт: пока никого нет :(".into(),
            source: String::new(),
            running: false,
            busy: false,
            next_at: None,
            tx,
            rx,
            autostart,
            background_start,
        };
        if background_start {
            app.start();
        } else if autostart {
            app.status = "Автозапуск включён. Умамусуме готовы к гонке!".into();
        }
        app
    }

    fn start(&mut self) {
        if self.running { return; }
        self.running = true;
        self.status = "🏇 Умамусуме вышли на старт. Ищем первый арт…".into();
        self.fetch_next();
    }

    fn stop(&mut self) {
        self.running = false;
        self.next_at = None;
        self.status = "⏸ Гонка остановлена. Лошади отдыхают.".into();
    }

    fn fetch_next(&mut self) {
        if self.busy {
            self.status = "Подожди, тренер, загрузка ещё идёт…".into();
            return;
        }
        self.busy = true;
        self.status = "🔎 Ищем свежие арты…".into();
        let tx = self.tx.clone();
        thread::spawn(move || {
            let result = download_and_set_wallpaper();
            let _ = tx.send(WorkerMessage::Finished(result));
        });
    }

    fn toggle_autostart(&mut self) {
        let enabled = !self.autostart;
        match set_startup(enabled) {
            Ok(()) => {
                self.autostart = enabled;
                self.status = if enabled {
                    "Автозапуск включён. Тренировка начнётся вместе с Windows!".into()
                } else {
                    "Автозапуск выключен. Умамусуме больше не будят ПК.".into()
                };
            }
            Err(e) => self.status = format!("Не удалось изменить автозапуск: {e}"),
        }
    }

    fn poll_worker(&mut self) {
        while let Ok(message) = self.rx.try_recv() {
            self.busy = false;
            match message {
                WorkerMessage::Finished(Ok((name, url))) => {
                    self.current_art = format!("Текущий арт: {name}");
                    self.source = url;
                    self.status = "💜 Обои заменены. Рабочий стол стал на 100% быстрее.".into();
                }
                WorkerMessage::Finished(Err(e)) => {
                    self.status = format!("⚠ Не получилось сменить обои: {e}");
                }
            }
            if self.running {
                self.next_at = Some(Instant::now() + INTERVAL);
            }
        }
    }
}

impl eframe::App for UmaApp {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        self.poll_worker();
        if self.running && !self.busy {
            if let Some(deadline) = self.next_at {
                if Instant::now() >= deadline {
                    self.next_at = None;
                    self.fetch_next();
                }
            }
        }
        ctx.request_repaint_after(Duration::from_millis(250));

        egui::CentralPanel::default()
            .frame(egui::Frame::default().fill(egui::Color32::from_rgb(23, 16, 32)).inner_margin(egui::Margin::same(22)))
            .show(ctx, |ui| {
                ui.vertical_centered(|ui| {
                    ui.add_space(8.0);
                    ui.heading(egui::RichText::new("UMA WALLPAPER").size(28.0).strong().color(egui::Color32::from_rgb(255, 139, 212)));
                    ui.label(egui::RichText::new("ТВОЙ РАБОЧИЙ СТОЛ БОЛЬШЕ НЕ ПРИНАДЛЕЖИТ ТЕБЕ").size(10.0).strong().color(egui::Color32::from_rgb(203, 183, 232)));
                    ui.add_space(18.0);
                    egui::Frame::default()
                        .fill(egui::Color32::from_rgb(36, 24, 50))
                        .rounding(egui::Rounding::same(10))
                        .inner_margin(egui::Margin::same(16))
                        .show(ui, |ui| {
                            ui.set_min_width(430.0);
                            ui.label(egui::RichText::new(&self.status).size(14.0).color(egui::Color32::WHITE));
                        });
                    ui.add_space(16.0);
                    ui.label(egui::RichText::new(&self.current_art).color(egui::Color32::from_rgb(255, 181, 223)));
                    if !self.source.is_empty() {
                        ui.hyperlink_to("Открыть источник арта", &self.source);
                    }
                    ui.add_space(20.0);
                    ui.horizontal(|ui| {
                        if ui.add_enabled(!self.running, egui::Button::new("▶ СТАРТ")).clicked() {
                            self.start();
                        }
                        if ui.add_enabled(self.running, egui::Button::new("■ СТОП")).clicked() {
                            self.stop();
                        }
                    });
                    ui.add_space(8.0);
                    if ui.add_enabled(!self.busy, egui::Button::new("🎲 СЛЕДУЮЩИЙ АРТ")).clicked() {
                        self.fetch_next();
                    }
                    ui.add_space(12.0);
                    let label = if self.autostart { "Автозапуск: ВКЛЮЧЁН ✓" } else { "Автозапуск: ВЫКЛЮЧЕН" };
                    if ui.button(label).clicked() {
                        self.toggle_autostart();
                    }
                    ui.add_space(22.0);
                    ui.label(egui::RichText::new("Интервал: 60 секунд  •  Источник: Danbooru (только Safe)").size(10.0).color(egui::Color32::from_rgb(128, 107, 145)));
                });
            });
    }
}

fn app_dir() -> Result<PathBuf, String> {
    let root = std::env::var_os("LOCALAPPDATA")
        .map(PathBuf::from)
        .or_else(|| std::env::var_os("USERPROFILE").map(PathBuf::from))
        .ok_or("Не удалось определить папку профиля Windows")?;
    let dir = root.join(APP_NAME);
    fs::create_dir_all(dir.join("cache")).map_err(|e| e.to_string())?;
    fs::create_dir_all(dir.join("wallpapers")).map_err(|e| e.to_string())?;
    Ok(dir)
}

fn download_and_set_wallpaper() -> Result<(String, String), String> {
    let client = reqwest::blocking::Client::builder()
        .user_agent("UmaWallpaper/1.0 (personal desktop wallpaper app)")
        .timeout(Duration::from_secs(35))
        .build().map_err(|e| e.to_string())?;

    let posts: Vec<Post> = client.get(API)
        .query(&[("tags", "umamusume rating:safe -animated"), ("limit", "100"), ("random", "true")])
        .send().map_err(|e| format!("Ошибка соединения: {e}"))?
        .error_for_status().map_err(|e| format!("Danbooru ответил ошибкой: {e}"))?
        .json().map_err(|e| format!("Не удалось прочитать ответ: {e}"))?;

    let candidates: Vec<&Post> = posts.iter().filter(|p| {
        p.rating.as_deref() == Some("s")
            && p.file_url.is_some()
            && matches!(p.file_ext.as_deref(), Some("jpg" | "jpeg" | "png" | "webp"))
    }).collect();

    if candidates.is_empty() {
        return Err("Danbooru не вернул Safe-изображений. Попробуй позже.".into());
    }

    // Random selection without an extra RNG dependency.
    let index = (std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap_or_default().as_nanos() as usize) % candidates.len();
    let post = candidates[index];
    let file_url = post.file_url.as_ref().unwrap();
    let ext = post.file_ext.as_deref().unwrap_or("jpg");
    let dir = app_dir()?;
    let image_path = dir.join("cache").join(format!("{}.{}", post.id, ext));
    let bmp_path = dir.join("wallpapers").join("current_wallpaper.bmp");

    if !image_path.exists() {
        let bytes = client.get(file_url).send().map_err(|e| format!("Не удалось скачать арт: {e}"))?
            .error_for_status().map_err(|e| e.to_string())?
            .bytes().map_err(|e| e.to_string())?;
        if bytes.len() > 25 * 1024 * 1024 {
            return Err("Изображение больше 25 МБ.".into());
        }
        fs::write(&image_path, &bytes).map_err(|e| e.to_string())?;
    }

    let image = ImageReader::open(&image_path).map_err(|e| e.to_string())?
        .decode().map_err(|e| e.to_string())?;
    image.to_rgb8().save(&bmp_path).map_err(|e| e.to_string())?;

    let wide: Vec<u16> = bmp_path.as_os_str().encode_wide().chain(std::iter::once(0)).collect();
    let ok = unsafe {
        windows_sys::Win32::UI::WindowsAndMessaging::SystemParametersInfoW(
            windows_sys::Win32::UI::WindowsAndMessaging::SPI_SETDESKWALLPAPER,
            0,
            wide.as_ptr() as *mut _,
            windows_sys::Win32::UI::WindowsAndMessaging::SPIF_UPDATEINIFILE
                | windows_sys::Win32::UI::WindowsAndMessaging::SPIF_SENDCHANGE,
        )
    };
    if ok == 0 {
        return Err("Windows не смогла установить обои.".into());
    }

    let tags = post.tag_string_character.as_deref()
        .filter(|s| !s.is_empty())
        .or(post.tag_string.as_deref())
        .unwrap_or("таинственная участница");
    let name = tags.split_whitespace().take(5).collect::<Vec<_>>().join(", ").replace('_', " ");
    Ok((if name.is_empty() { "таинственная участница".into() } else { name },
        format!("https://danbooru.donmai.us/posts/{}", post.id)))
}

#[cfg(windows)]
use std::os::windows::ffi::OsStrExt;

fn startup_enabled() -> bool {
    let hkcu = RegKey::predef(HKEY_CURRENT_USER);
    hkcu.open_subkey(RUN_KEY).ok()
        .and_then(|key| key.get_value::<String, _>(APP_NAME).ok())
        .is_some()
}

fn set_startup(enabled: bool) -> Result<(), String> {
    let hkcu = RegKey::predef(HKEY_CURRENT_USER);
    let (key, _) = hkcu.create_subkey(RUN_KEY).map_err(|e| e.to_string())?;
    if enabled {
        let exe = std::env::current_exe().map_err(|e| e.to_string())?;
        let command = format!("\"{}\" --background", exe.display());
        key.set_value(APP_NAME, &command).map_err(|e| e.to_string())?;
    } else {
        match key.delete_value(APP_NAME) {
            Ok(()) => {},
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {},
            Err(e) => return Err(e.to_string()),
        }
    }
    Ok(())
}

fn main() -> eframe::Result<()> {
    let background = std::env::args().any(|a| a == "--background");
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_inner_size([570.0, 430.0])
            .with_min_inner_size([520.0, 390.0])
            .with_title("UmaWallpaper — Desktop Derby"),
        ..Default::default()
    };
    eframe::run_native(
        "UmaWallpaper",
        options,
        Box::new(move |_cc| Ok(Box::new(UmaApp::new(background)))),
    )
}
