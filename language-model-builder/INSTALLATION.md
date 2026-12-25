# Installation and setup

## Supported environments

The project is a native Rust desktop application. The repository installer supports Linux and macOS. The current code and installer do not claim Windows support.

| OS | Required setup | Installer behavior |
|---|---|---|
| Ubuntu/Debian Linux | Rust stable/Cargo, compiler toolchain, `pkg-config`, X11/Wayland/GTK development libraries, and a graphical session | `./install.sh --install-deps` can install common build dependencies with apt; then Cargo builds and installs for the current user |
| Other Linux distributions | Rust stable/Cargo, compiler toolchain, `pkg-config`, distro-specific X11/Wayland/GTK development libraries, and a graphical session | Run `./install.sh` after installing dependencies manually |
| macOS | Rust stable/Cargo and Xcode Command Line Tools | `./install.sh` builds and installs for the current user; `--install-deps` checks/starts Xcode CLT setup |

Rust edition 2024 requires Rust 1.85 or newer. The first Cargo build downloads dependencies. Current application workflows do not require network access after build.

## Linux setup

1. Install Rust stable using [rustup](https://rustup.rs/) if Cargo is missing.
2. Extract the release ZIP and enter its project directory.
3. On Ubuntu/Debian, run `./install.sh --install-deps` to install common dependencies, or install equivalent packages for your distribution.
4. Run `./install.sh` to compile release mode and install the binary.
5. Ensure `$HOME/.local/bin` is on `PATH`, then launch `language-model-builder` from a terminal or application menu.

The installer writes the executable to `~/.local/bin`, the model-builder, cache, and Workbench starter knowledge-base JSON files under `$XDG_DATA_HOME/language-model-builder` or `~/.local/share/language-model-builder`, and a desktop entry under the user's applications directory.

## macOS setup

1. Install Rust stable with rustup.
2. Install Xcode Command Line Tools with `xcode-select --install` if they are absent.
3. Extract the ZIP, enter the project directory, and run `./install.sh`.
4. Launch `~/.local/bin/language-model-builder` from Terminal or Finder after confirming the directory is available.

## Run without installation

```bash
cargo run --release
```

## Data and configuration paths

The application stores `builder.sqlite3`, `builder.log`, and model artifacts under `$XDG_DATA_HOME/language-model-builder` when `XDG_DATA_HOME` is set. Otherwise it uses `~/.local/share/language-model-builder`. The log rotates to `builder.log.1` when it exceeds 5 MiB. Imported source files are referenced in place rather than copied.

## First-run steps

1. Start the desktop app in a graphical session.
2. Open **Data catalog**, set rights/purpose labels, and import a small UTF-8 file.
3. Choose the dataset in **Training** and start the educational bigram trainer.
4. Select the resulting entry in **Model registry**, then try **Evaluation & chat**.
5. Use **Operations** to create a SQLite metadata backup. Test restoration on a separate copy before relying on it.
6. Start **Cache server** only when needed. It binds to `127.0.0.1`; do not expose or forward the port.
7. Open **Skills & KPI Workbench** to create deterministic skills, import/export JSON knowledge entries, preview prompt templates, and inspect observed KPIs. Cost is estimated only when you enter an hourly price assumption.

## Troubleshooting

- **Cargo is missing:** Install Rust stable with rustup and reopen the terminal.
- **Linux linker or display error:** Install the distribution's compiler, `pkg-config`, GTK, EGL/OpenGL, X11, and Wayland development packages. Log in to an X11 or Wayland session.
- **Cache will not start:** Check whether port 6380 is already in use and enter another local port in the Cache page. Do not change the server to a public interface.
- **Dataset import fails:** Use a UTF-8 `.txt`, `.md`, `.csv`, `.json`, or `.jsonl` file within the documented 512 MiB size limit. Inspect format-specific validation messages.
- **Logs:** Inspect `builder.log` and `builder.log.1` in the application data folder. Log write failures fall back to stderr.
- **Uninstall:** Run `./install.sh --uninstall`. This removes the executable and desktop entry but preserves application data.

## Limits and safety

The trainer is a character-bigram demonstration. The cache is a limited, ephemeral RESP2 subset without persistence, authentication, TLS, ACL, replication, clustering, or full Redis compatibility. SQLite database backups exclude source datasets and model artifacts. Local files are not automatically encrypted. See [README](README.md), [architecture ADRs](ARCHITECTURE.md), and [test report](TEST_REPORT.md).
