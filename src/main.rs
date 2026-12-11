//! TypeWell (Rust): select text anywhere, press Ctrl+Alt+<letter>, and a small local LLM
//! fixes / rephrases it in place. No network, no API key. Works on macOS and Windows.

mod capture;
mod keys;
mod llm;
mod prompts;

use anyhow::{anyhow, bail, Result};
use global_hotkey::hotkey::{Code, HotKey, Modifiers};
use global_hotkey::{GlobalHotKeyEvent, GlobalHotKeyManager, HotKeyState};
use prompts::Action;
use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::mpsc::{self, Receiver, Sender};
use std::sync::Arc;
use std::time::Duration;
use tao::event::{Event, StartCause};
use tao::event_loop::{ControlFlow, EventLoopBuilder, EventLoopProxy};
#[cfg(target_os = "macos")]
use tao::platform::macos::{ActivationPolicy, EventLoopExtMacOS};
use tray_icon::menu::{Menu, MenuEvent, MenuId, MenuItem, PredefinedMenuItem};
use tray_icon::{Icon, TrayIcon, TrayIconBuilder};

#[derive(Debug)]
enum UserEvent {
    Status { text: String, generation: u64 },
    Clear { generation: u64 },
}

/// Thread-safe handle for showing short status messages (tray title/tooltip).
#[derive(Clone)]
struct Ui {
    proxy: EventLoopProxy<UserEvent>,
    generation: Arc<AtomicU64>,
}

impl Ui {
    fn status(&self, text: impl Into<String>) {
        let generation = self.generation.fetch_add(1, Ordering::SeqCst) + 1;
        let _ = self.proxy.send_event(UserEvent::Status { text: text.into(), generation });
        let proxy = self.proxy.clone();
        std::thread::spawn(move || {
            std::thread::sleep(Duration::from_secs(4));
            let _ = proxy.send_event(UserEvent::Clear { generation });
        });
    }
}

fn letter_code(letter: char) -> Code {
    match letter {
        'F' => Code::KeyF,
        'R' => Code::KeyR,
        'S' => Code::KeyS,
        'P' => Code::KeyP,
        _ => Code::KeyC,
    }
}

/// Draws a simple 44x44 icon (blue rounded square with text lines) without any image files.
fn tray_icon_image() -> Icon {
    const N: u32 = 44;
    let mut rgba = vec![0u8; (N * N * 4) as usize];
    let radius = 10.0f32;
    for y in 0..N {
        for x in 0..N {
            let (fx, fy) = (x as f32 + 0.5, y as f32 + 0.5);
            let (cx, cy) = (fx.clamp(radius, N as f32 - radius), fy.clamp(radius, N as f32 - radius));
            let inside = ((fx - cx).powi(2) + (fy - cy).powi(2)).sqrt() <= radius;
            if !inside {
                continue;
            }
            let bar = |y0: u32, x0: u32, x1: u32| y >= y0 && y < y0 + 4 && x >= x0 && x < x1;
            let white = bar(12, 9, 35) || bar(20, 9, 35) || bar(28, 9, 26);
            let i = ((y * N + x) * 4) as usize;
            let c = if white { [255, 255, 255, 255] } else { [52, 104, 235, 255] };
            rgba[i..i + 4].copy_from_slice(&c);
        }
    }
    Icon::from_rgba(rgba, N, N).expect("valid icon")
}

fn run_action(llm: &llm::Llm, action: Action, ui: &Ui) -> Result<String> {
    if !keys::is_trusted() {
        keys::request_trust();
        bail!("Grant TypeWell permission to control your computer, then try again");
    }
    let Some(original) = capture::read_selection()? else {
        bail!("Select some text first");
    };
    let n = original.chars().count();
    if n > 5000 {
        bail!("Selection too long (max 5000 characters) — select less");
    }

    ui.status(format!("{}…", action.title()));
    let max_tokens = std::cmp::max(256, n / 2 + 128);
    let raw = llm.generate(&action.system_prompt(), &action.user_prompt(&original), action.temperature(), max_tokens)?;
    let result = prompts::sanitize(&raw, &original, action).map_err(|e| anyhow!(e))?;

    if result.trim() == original.trim() {
        return Ok("Looks good already ✓".into());
    }
    // Keep the original's leading/trailing whitespace (indentation, trailing newline).
    let lead: String = original.chars().take_while(|c| c.is_whitespace()).collect();
    let trail: String = original.chars().rev().take_while(|c| c.is_whitespace()).collect::<Vec<_>>().into_iter().rev().collect();
    capture::replace_selection(&format!("{lead}{result}{trail}"))?;
    Ok("Done ✓  (undo with ⌘Z / Ctrl+Z)".into())
}

fn worker(rx: Receiver<Action>, ui: Ui, busy: Arc<AtomicBool>) {
    let llm = match llm::find_model() {
        Some(path) => {
            ui.status("Loading model…");
            match llm::Llm::load(&path) {
                Ok(l) => {
                    ui.status("TypeWell ready");
                    Some(l)
                }
                Err(e) => {
                    ui.status(format!("Model failed to load: {e}"));
                    None
                }
            }
        }
        None => {
            ui.status("Model file not found — see README");
            None
        }
    };

    for action in rx {
        let outcome = match &llm {
            Some(l) => run_action(l, action, &ui),
            None => Err(anyhow!("No model loaded — put qwen2.5-1.5b-instruct-q4_k_m.gguf next to the app")),
        };
        match outcome {
            Ok(msg) => ui.status(msg),
            Err(e) => ui.status(format!("{e}")),
        }
        busy.store(false, Ordering::SeqCst);
    }
}

/// `typewell --try <fix|rephrase|shorter|formal|casual> "text"` — runs the model without any UI.
fn try_cli(args: &[String]) -> Result<()> {
    let action = match args.get(0).map(|s| s.as_str()) {
        Some("fix") => Action::Fix,
        Some("rephrase") => Action::Rephrase,
        Some("shorter") => Action::Shorter,
        Some("formal") => Action::Formal,
        Some("casual") => Action::Casual,
        _ => bail!("usage: typewell --try <fix|rephrase|shorter|formal|casual> \"text\""),
    };
    let text = args.get(1).cloned().ok_or_else(|| anyhow!("missing text"))?;
    let path = llm::find_model().ok_or_else(|| anyhow!("model file not found"))?;
    let llm = llm::Llm::load(&path)?;
    let start = std::time::Instant::now();
    let raw = llm.generate(&action.system_prompt(), &action.user_prompt(&text), action.temperature(), std::cmp::max(256, text.chars().count() / 2 + 128))?;
    let out = prompts::sanitize(&raw, &text, action).map_err(|e| anyhow!(e));
    println!("[{}] {:.1}s\n{}", action.title(), start.elapsed().as_secs_f32(), match out { Ok(t) => t, Err(e) => format!("REJECTED ({e}); raw: {raw}") });
    Ok(())
}

fn main() -> Result<()> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    if args.first().map(|s| s.as_str()) == Some("--try") {
        return try_cli(&args[1..]);
    }
    #[allow(unused_mut)]
    let mut event_loop = EventLoopBuilder::<UserEvent>::with_user_event().build();
    #[cfg(target_os = "macos")]
    event_loop.set_activation_policy(ActivationPolicy::Accessory); // menu bar only, no Dock icon

    let ui = Ui { proxy: event_loop.create_proxy(), generation: Arc::new(AtomicU64::new(0)) };
    let busy = Arc::new(AtomicBool::new(false));
    let (tx, rx): (Sender<Action>, Receiver<Action>) = mpsc::channel();

    // Hotkeys: Ctrl+Alt+<letter>.
    let manager = GlobalHotKeyManager::new().map_err(|e| anyhow!("hotkeys: {e}"))?;
    let mut hotkeys: HashMap<u32, Action> = HashMap::new();
    let mut failed = Vec::new();
    for action in Action::ALL {
        let hk = HotKey::new(Some(Modifiers::CONTROL | Modifiers::ALT), letter_code(action.letter()));
        match manager.register(hk) {
            Ok(()) => { hotkeys.insert(hk.id(), action); }
            Err(_) => failed.push(format!("Ctrl+Alt+{}", action.letter())),
        }
    }

    // Tray menu.
    let menu = Menu::new();
    let mut menu_actions: HashMap<MenuId, Action> = HashMap::new();
    for action in Action::ALL {
        let item = MenuItem::new(format!("{}   Ctrl+Alt+{}", action.title(), action.letter()), true, None);
        menu_actions.insert(item.id().clone(), action);
        menu.append(&item)?;
    }
    menu.append(&PredefinedMenuItem::separator())?;
    let quit = MenuItem::new("Quit TypeWell", true, None);
    let quit_id = quit.id().clone();
    menu.append(&quit)?;

    let trigger = {
        let (tx, busy, ui) = (tx.clone(), busy.clone(), ui.clone());
        move |action: Action| {
            if busy.swap(true, Ordering::SeqCst) {
                ui.status("Still working on the last request…");
            } else {
                let _ = tx.send(action);
            }
        }
    };
    {
        let trigger = trigger.clone();
        GlobalHotKeyEvent::set_event_handler(Some(move |e: GlobalHotKeyEvent| {
            if e.state == HotKeyState::Pressed {
                if let Some(action) = hotkeys.get(&e.id) {
                    trigger(*action);
                }
            }
        }));
    }
    MenuEvent::set_event_handler(Some(move |e: MenuEvent| {
        if e.id == quit_id {
            std::process::exit(0);
        }
        if let Some(action) = menu_actions.get(&e.id) {
            // The menu steals focus; give the previous app a moment to get it back.
            let trigger = trigger.clone();
            let action = *action;
            std::thread::spawn(move || {
                std::thread::sleep(Duration::from_millis(350));
                trigger(action);
            });
        }
    }));

    {
        let (ui, busy) = (ui.clone(), busy.clone());
        std::thread::spawn(move || worker(rx, ui, busy));
    }
    if !failed.is_empty() {
        ui.status(format!("{} already used by another app", failed.join(", ")));
    }

    let mut tray: Option<TrayIcon> = None;
    let latest = ui.generation.clone();
    event_loop.run(move |event, _, control_flow| {
        *control_flow = ControlFlow::Wait;
        match event {
            Event::NewEvents(StartCause::Init) => {
                tray = TrayIconBuilder::new()
                    .with_menu(Box::new(menu.clone()))
                    .with_tooltip("TypeWell")
                    .with_icon(tray_icon_image())
                    .build()
                    .ok();
                let _ = &manager; // keep hotkeys registered for the life of the loop
            }
            Event::UserEvent(UserEvent::Status { text, generation }) => {
                if let Some(t) = &tray {
                    let _ = t.set_tooltip(Some(format!("TypeWell — {text}")));
                    #[cfg(target_os = "macos")]
                    t.set_title(Some(text));
                    let _ = generation;
                }
            }
            Event::UserEvent(UserEvent::Clear { generation }) => {
                if generation == latest.load(Ordering::SeqCst) {
                    if let Some(t) = &tray {
                        let _ = t.set_tooltip(Some("TypeWell"));
                        #[cfg(target_os = "macos")]
                        t.set_title(None::<String>);
                    }
                }
            }
            _ => {}
        }
    });
}
