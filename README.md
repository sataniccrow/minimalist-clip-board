# Minimalist Clip Board

A small clipboard history manager for Windows, written in Rust. One executable, no network features.

*[Leggi in italiano](README.it.md)*

> [!NOTE]
> **This project is completely vibe coded.** The code, tests and documentation were written by an AI assistant (Claude, by Anthropic). I described what I wanted, made the product decisions and tried the program on my own PC. Read the code with that in mind before you rely on it.

It is my own minimalist take on a clipboard manager. There are many other, more complete alternatives.

## How it was made

I wanted a replacement for [Ditto](https://github.com/sabrogden/Ditto) that did less: no network sharing, dependable pasting, a single file to run. I built it by talking to Claude, in Italian. The first version was entirely in Italian; the interface, comments and notes were then translated into English.

- **My part:** deciding what the tool should do and how it should behave, choosing between the options Claude proposed, and testing on a real PC. For example, I picked the [egui](https://github.com/emilk/egui) interface library because it leaves the door open to a macOS version.
- **Claude's part:** writing everything from scratch. No code was taken from Ditto.
- **Testing:** the history, limits, settings and keyboard logic have automated tests, and so does reading and writing the Windows clipboard. Opening, choosing and pasting were also exercised in many repeated cycles under Wine, checking the text that actually arrived. I then confirmed opening, closing and pasting on my PC with text editors, Word, a browser and File Explorer.
- **Review:** a separate review pass found three important problems, all fixed.

The hardest part was giving the focus back to the right window and pasting reliably. What was learned is in [docs/technical-notes.md](docs/technical-notes.md).

## Features

- **History of text, images and files.** Text keeps its HTML and RTF formatting. For files, only the path is saved.
- **Quick menu** at the mouse pointer with a global shortcut, `Shift+Alt+V` by default.
- **Paste straight into the app you were using**, with a number key, Enter or a click.
- **Paste as plain text**, without the formatting.
- **Search as you type**, in texts and file names.
- **Pinned items**, which automatic limits never remove.
- **Automatic cleanup** by number of items, age and disk space. The defaults are 500 items, 30 days and 500 MB in total, with at most 50 MB per item.
- **No duplicates:** copying or choosing something again moves it to the top.
- **Start with Windows**, on by default and optional.
- **English or Italian interface.** English is the default; choose the language in the Settings, under General.

### Privacy

- The program has no network features. Everything stays on your PC.
- Content that other programs mark as confidential, as some password managers do, is not saved.
- You can list programs to ignore, for example `keepass.exe`.
- The log records only events and errors, never the copied text, file names or window titles.
- **The history is not encrypted.**

## Installation

Download the latest zip from the [Releases page](https://github.com/sataniccrow/minimalist-clip-board/releases) and extract it, or [build it yourself](#building). The executable is not signed, so Windows may show a warning the first time you run it.

Put `minimalist-clip-board.exe` in a permanent folder and run it: starting with Windows points to that location. If you use another clipboard manager, close it or change its shortcut.

## Keyboard shortcuts

| Key | Effect |
|---|---|
| `Shift+Alt+V` | Open or close the menu (configurable) |
| `1`-`9`, Enter, click | Paste the item |
| `Shift+Enter` (configurable), `Shift+1`-`9` | Paste as plain text |
| `Ctrl+1`-`9` | Choose an item while searching |
| `Ctrl+P` | Pin or unpin |
| Bin icon on the row, `Del` | Delete (`Ctrl+Del` while searching) |
| `Esc` | Close |

Settings open from the menu or by right-clicking the icon near the clock. There, "Clear all" deletes the whole history, pinned items included, and empties the Windows clipboard. "Clear history", in the icon's menu, keeps pinned items.

## Where data is stored

In `%LOCALAPPDATA%\GestoreAppunti`, the program's earlier name: `cronologia.db` (history), `impostazioni.toml` (settings) and `registro.txt` (log).

To uninstall, untick "Start with Windows" and save, choose "Exit" from the icon, then delete the program and that folder.

## Known limitations

- Windows only for now.
- It cannot paste automatically into programs running as administrator. The item stays on the clipboard, so you can press `Ctrl+V` yourself.
- Excel cells pasted from the history can lose their formulas.
- A few programs do not declare which window made the copy, so they cannot be ignored.
- The built-in Windows clipboard history (`Win+V`) is separate and is not touched.

## Building

You need [Rust](https://rustup.rs). On Windows, with the Visual Studio C++ tools:

```
cargo test -p minimalist-clip-board-core
cargo build --release -p minimalist-clip-board
```

The result is `target/release/minimalist-clip-board.exe`.

From Linux, with `gcc-mingw-w64-x86-64`:

```
rustup target add x86_64-pc-windows-gnu
cargo build --release -p minimalist-clip-board --target x86_64-pc-windows-gnu
```

The code is split into `core/` (history, limits, search, settings, keyboard decisions; independent of the operating system) and `app/` (window, background work and, in `app/src/win/`, everything specific to Windows).

## License

[GPL-3.0](LICENSE). Third-party components and their licenses are listed in [THIRD-PARTY.md](THIRD-PARTY.md).
