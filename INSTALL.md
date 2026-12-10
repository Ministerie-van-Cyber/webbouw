# Installing Webbouw

Webbouw is built from source with one script. Afterwards it is a normal app: start it from your
app menu, Launchpad or Start menu, and it opens with a start screen.

## 1. Download

The repository is private, so you need to be logged in to GitHub:

1. Go to <https://github.com/Ministerie-van-Cyber/webbouw>
2. Green **Code** button → **Download ZIP**
3. Unpack the zip, for example in your Downloads folder. You get a folder `webbouw-main`.

Or in a terminal (with the [GitHub CLI](https://cli.github.com), logged in):

```sh
gh repo clone Ministerie-van-Cyber/webbouw
```

## 2. Install

### macOS and Linux

Open a terminal in the unpacked folder and run the script:

```sh
cd ~/Downloads/webbouw-main
chmod +x install.sh      # unpacking a zip loses the executable bit
./install.sh
```

The script:

- checks what is missing and asks before installing it:
  - **macOS**: the Xcode command line tools
  - **Linux**: a C compiler, `libxkbcommon-x11`, OpenGL and `xdg-desktop-portal` (for the file
    dialogs), through apt, dnf or pacman, with sudo
- installs Rust through rustup if you don't have it yet
- builds Webbouw and puts it in `~/.cargo/bin/webbouw` (the first build takes a few minutes)
- creates an app launcher with the Webbouw icon, so you never need the terminal again:
  - **macOS**: `~/Applications/Webbouw.app` (Spotlight, Launchpad, drag it to the Dock)
  - **Linux**: a Webbouw entry in your app menu; it also shows up under *Open with* for `.html`
    files

Options: `./install.sh -y` says yes to everything, `--no-launcher` skips the app launcher.

### Windows

1. Install the *Desktop development with C++* workload of
   [Visual Studio Build Tools](https://visualstudio.microsoft.com/visual-cpp-build-tools/)
2. Install Rust from <https://rustup.rs> (or `winget install Rustlang.Rustup`) and open a new
   PowerShell window
3. In the unpacked folder:

```powershell
powershell -ExecutionPolicy Bypass -File .\install.ps1
```

This builds Webbouw and adds a Webbouw shortcut to the Start menu and the desktop.
(The Windows script is not tested as thoroughly as the macOS/Linux one.)

## 3. Start

Open **Webbouw** from your apps. The start screen lets you:

- start a **new page** (empty, or from one of the template previews)
- create a **new project**: a site folder with an `index.html` from a template
- **open a page** (`.html`) or **open a folder** (a whole site, with its files in the Project panel)
- reopen something from the **recent** list

You can also drop an `.html` file or a folder on the window. Closing the last page
(File → Close page, Ctrl+W) brings you back to the start screen.

From a terminal works too: `webbouw`, `webbouw page.html` or `webbouw my-site/`. Is `webbouw`
not found right away? Open a new terminal, so `~/.cargo/bin` is in your PATH.

## Updating

Download the new zip, unpack it and run the install script again. Your settings stay.

## Uninstalling

```sh
./install.sh --uninstall                                          # macOS / Linux
```

```powershell
powershell -ExecutionPolicy Bypass -File .\install.ps1 -Uninstall  # Windows
```

Settings (recent files, theme, MCP, Nietje and AI choices; and `ai-keys.json` if you let
Webbouw remember AI API keys) live in `~/.local/share/webbouw`
(Linux), `~/Library/Application Support/Webbouw` (macOS) or `%APPDATA%\Webbouw` (Windows).
The uninstaller leaves them in place; delete that folder to remove them too.

The build needs only Rust and a C compiler that your platform already uses for Rust (no CMake):
HTTPS for the optional AI assistant uses rustls with *ring* and the system's certificate store.
