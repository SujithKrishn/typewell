# TypeWell (Rust)

Select text in any app, press a hotkey, and it is fixed or rephrased in place by a small local LLM (Qwen2.5 1.5B). Nothing leaves your machine.

| Hotkey | Action |
|---|---|
| Ctrl+Alt+F | Fix spelling and grammar |
| Ctrl+Alt+R | Rephrase |
| Ctrl+Alt+S | Shorter |
| Ctrl+Alt+P | More formal |
| Ctrl+Alt+C | More casual |

The same actions are in the tray / menu bar menu. Ctrl+Z in the target app undoes a change.

## Windows build

1. Install [Rust](https://rustup.rs), the Visual Studio C++ Build Tools ("Desktop development with C++"), and [CMake](https://cmake.org/download/).
2. Download the model (about 1.1 GB) into a `models` folder next to the project (or next to the built exe):
   `qwen2.5-1.5b-instruct-q4_k_m.gguf` from https://huggingface.co/Qwen/Qwen2.5-1.5B-Instruct-GGUF
3. Build and run:
   ```
   cargo build --release
   target\release\typewell.exe
   ```
4. Quick test without hotkeys: `target\release\typewell.exe --try fix "hey sarah, i dont think hes coming tomorow"`

The model is searched in `$TYPEWELL_MODEL`, next to the exe, `models\`, and `%USERPROFILE%\.typewell`.

Full Windows guide: [WINDOWS.md](WINDOWS.md). Windows is untested so far. If Ctrl+Alt+letter clashes with AltGr on your keyboard layout, the hotkeys in `src/main.rs` can be changed.

## macOS build

`./build_app.sh` builds `TypeWell Rust.app` (model bundled). Grant it Accessibility permission on first run.
