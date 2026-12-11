# TypeWell on Windows: setup guide

TypeWell runs a small local LLM (Qwen2.5 1.5B). Nothing is sent over the network after setup.

> Status: the Windows build has not been compiled or tested yet. Expect a few first-build fixes; open an issue or send the compiler output.

## 1. Install the tools (PowerShell)

```powershell
winget install Rustlang.Rustup
winget install Microsoft.VisualStudio.2022.BuildTools --override "--wait --passive --add Microsoft.VisualStudio.Workload.VCTools --includeRecommended"
winget install Kitware.CMake
winget install LLVM.LLVM
```

- Visual Studio Build Tools provide the MSVC C++ compiler.
- CMake builds llama.cpp.
- LLVM provides `libclang`, which the llama.cpp Rust bindings need. If the build says it can't find libclang, set `LIBCLANG_PATH` to `C:\Program Files\LLVM\bin`.

Open a **new** PowerShell window afterwards so the tools are on `PATH`.

## 2. Get the code and the model

```powershell
git clone https://github.com/SujithKrishn/typewell.git
cd typewell
mkdir models
curl.exe -L -o models\qwen2.5-1.5b-instruct-q4_k_m.gguf https://huggingface.co/Qwen/Qwen2.5-1.5B-Instruct-GGUF/resolve/main/qwen2.5-1.5b-instruct-q4_k_m.gguf
```

The model is about 1.1 GB and is not stored in the repo.

## 3. Build and run

```powershell
cargo build --release
.\target\release\typewell.exe
```

The first build compiles llama.cpp and takes several minutes. TypeWell appears as a tray icon (check the hidden icons arrow).

Test the model without hotkeys:

```powershell
.\target\release\typewell.exe --try fix "hey sarah, i dont think hes coming tomorow"
```

## 4. Use it

Select text in any app, then press:

| Hotkey | Action |
|---|---|
| Ctrl+Alt+F | Fix spelling and grammar |
| Ctrl+Alt+R | Rephrase |
| Ctrl+Alt+S | Shorter |
| Ctrl+Alt+P | More formal |
| Ctrl+Alt+C | More casual |

The selection is replaced in place. Ctrl+Z in the app undoes it. The same actions are in the tray menu.

## Where the model is searched

In order: `%TYPEWELL_MODEL%`, next to `typewell.exe`, `models\` (relative to the exe and to the current folder), `%USERPROFILE%\.typewell\`. File name: `qwen2.5-1.5b-instruct-q4_k_m.gguf`.

## Run at sign-in

Press Win+R, type `shell:startup`, and put a shortcut to `typewell.exe` in that folder.

## Troubleshooting

| Problem | Fix |
|---|---|
| `link.exe` or `cl.exe` not found | Run from "x64 Native Tools Command Prompt" or reinstall the C++ workload |
| libclang not found | Set `LIBCLANG_PATH` to `C:\Program Files\LLVM\bin` |
| CMake not found | Reopen PowerShell after installing CMake |
| Tray says model not found | Check the model file name and location (see above) |
| Hotkey does nothing | Another app may own Ctrl+Alt+letter, or the layout maps it to AltGr; change the keys in `src/main.rs` |
| Nothing happens in an admin window | Run `typewell.exe` as administrator too |
| Slow responses | CPU-only inference; keep selections short |
