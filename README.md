# GitPush Studio

**A minimalist, fast, frosted-glass desktop GitHub workflow manager — built entirely with Rust.**

GitPush Studio is a cross-platform desktop application built with **100% Rust**, using `eframe` and `egui`. It runs as a native, GPU-accelerated application on **Windows, Linux, and macOS**, without JavaScript or Electron.

## ✨ Features at a Glance

- **Pure Rust:** Fast startup, low memory usage (approximately 20–30 MB), and a lightweight `egui` interface.
- **Secure GitHub Authentication:** Stores GitHub tokens in the operating system's credential store, such as Windows Credential Manager, macOS Keychain, or Linux `libsecret`.
- **IDE-Style Project Explorer:** Load local folders, individual files, multiple files, or `.zip` archives. Smart root-folder flattening keeps archive contents easy to navigate.
- **Secret and Large-File Scanner:** Checks files before pushing and flags `.env` files, private keys, API-token patterns, and files larger than 100 MB.
- **Flexible Push and Repository Controls:** Supports direct pushes, new branches with pull requests, advanced Git operations, tags, releases, and repository creation.
- **Dry Runs and Live CLI Logs:** Inspect Git command output in real time from the bottom drawer.

## 📁 Repository Layout

| Folder | Contents |
|---|---|
| `common/` | Shared Rust source for the desktop app |
| `win/` | Windows build script |
| `linux/` | Linux build script and system dependencies |
| `mac/` | macOS build script |
| `android/` | Android app (Kotlin) |

## 🛠️ Getting Started

### 1. Prerequisites

Make sure the following tools are installed:

- [Rust](https://www.rust-lang.org/tools/install) (`rustup` with the stable toolchain)
- [Git](https://git-scm.com/) (available in your system `PATH`)

### 2. Linux System Dependencies

On **Ubuntu or Debian**, install the required system libraries:

```bash
sudo apt-get install -y \
  libxcb-render0-dev \
  libxcb-shape0-dev \
  libxcb-xfixes0-dev \
  libxkbcommon-dev \
  libgtk-3-dev \
  libsecret-1-dev \
  libwayland-dev
```

### 3. Run or Build

Run the application in development mode:

```bash
cd common
cargo run
```

Build an optimized production binary:

```bash
cargo build --release
```

### 4. Automated Cross-Platform Builds

The repository includes a GitHub Actions workflow at `.github/workflows/release.yml`.

Push to `main` or push a version tag to trigger the release workflow. GitHub Actions builds release and debug packages for:

- **Windows** (32-bit and 64-bit)
- **Linux** (32-bit and 64-bit)
- **macOS** (Intel and Apple Silicon)
- **Android** (arm32, arm64, universal APK)

## 🧩 Patch and Diff Workflows

GitPush Studio supports importing, applying, and exporting Git patches.

### Patch File Support

- Load `.patch` and `.diff` files by dragging and dropping them into the application or using the **Patch** toolbar button.
- Import a single patch, multiple patch files, or `git format-patch` mbox files.
- Apply patches to either the currently loaded local project or a GitHub repository through a temporary shallow clone.

### Patch Application Options

Choose the patch workflow that best fits your needs:

- **`git apply` + commit** — apply the patch and create a commit.
- **`git am`** — apply patches while preserving their original commit metadata.
- **Strip level:** Select `-p0` through `-p3`.
- **Three-way fallback:** Enable `--3way` when a patch cannot be applied directly.
- **Whitespace handling:** Ignore whitespace differences when applying patches.
- **Reverse application:** Apply a patch in reverse with `-R`.
- **Check / dry run:** Validate whether a patch can be applied without changing files.

### Diff Export

Use the **Diff** tab to export uncommitted changes from the local repository as `.patch` files.

## ⚡ Productivity Features

The workflow UI includes tools designed to make everyday Git operations faster:

- **Searchable Repository Picker** for quickly finding repositories.
- **File Filter Pills:** `All`, `Changed`, `Selected`, and `Warnings`.
- **Conventional Commit Prefixes:** Quick-select chips for `feat`, `fix`, `chore`, `refactor`, and `docs`.
- **Smart Commit Message Suggestions** based on the current changes.
- **Color-Coded Unified Diff Viewer** for reviewing changes.
- **Clipboard Copy Buttons** for convenient copying.
- **Readiness Checklist** to review the push before executing it.
- **Keyboard Shortcuts** for a faster workflow: `Ctrl+Enter`, `Ctrl+O`, `Ctrl+Shift+P`, `Ctrl+R`, `Ctrl+L`, and `Ctrl+Shift+D`.

## 💻 Built-in IDE Features

### Code Editor

A built-in editor for working with local and remote project files:

- Multi-tab editing.
- Line numbers.
- Find support with `Ctrl+F`.
- Unsaved-change indicators.
- Save local or remote files directly.
- Save and push with `Ctrl+S` or `Ctrl+Shift+S`.

### Local and Remote Explorers

- **Local Explorer:** Browse the local project tree and open files.
- **Remote Explorer:** Browse the file tree of GitHub repositories.
- Copy file paths and quickly search for files in either explorer.

### Repo Control Center

Manage repository operations from a centralized interface:

- Create, view, and manage branches.
- View and update repository settings, including description, homepage, visibility, and topics.
- View GitHub Actions workflow run statuses.

### Integrated Git Terminal

Run Git commands directly inside GitPush Studio:

- Execute Git commands from the bottom drawer.
- Browse command history.
- View live command output.
- Copy terminal output to the clipboard.

### Command Palette

Open the keyboard-driven command palette with **`Ctrl+K`** to:

- Switch between application tabs.
- Search for and run actions.
- Find repository commands quickly.

### Theme Toggle

Switch between **dark** and **light** themes with a single click.

## 🔧 Advanced Git Operations

GitPush Studio provides configurable controls for advanced Git workflows, including:

- **Direct Push**
- **New Branch + Pull Request**
- **`--force-with-lease`**
- **`--force`**
- **`--amend`**
- Tag creation
- Release creation
- New GitHub repository creation

> **Note:** Force-pushing can overwrite remote history. Review the target branch and your changes carefully before using `--force` or `--force-with-lease`.
