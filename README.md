# LumaPDF

A lightweight, minimalist native **Rust** PDF reader for Windows built as a **vibecoding** project by **naelta**.

Designed around a calm, uncluttered reading experience inspired by Apple Preview and native desktop simplicity—no ads, no cloud sync, no unnecessary panels.

## About `lumapdf.exe`

`lumapdf.exe` is a standalone Windows desktop executable featuring a customized application icon, built for viewing PDF documents quickly and cleanly.

### Key Highlights
- **Minimalist Reading View** — single `44px` top toolbar, generous margins, and a scrollable, collapsible outline sidebar.
- **Continuous & Single-Page Modes** — switch smoothly between continuous scrolling and single-page reading views.
- **Three Reading Themes** — switch anytime between **Light**, **Sepia**, and **Dark** from the `•••` menu.
- **Persistent Settings** — automatically remembers your preferred theme and view mode via local configuration.
- **Native Drag-and-Drop** — clean empty launch state with drag-and-drop file loading and quick access to recent files.
- **Fluid Navigation & Zoom** — page jump input, stepper buttons, built-in `Search` bar, smooth `Ctrl + Scroll` zoom, and trackpad **pinch-to-zoom** with render debouncing.
- **Portable & Lightweight** — native Rust Windows UI with no Electron or WebView2 overhead.

## Keyboard Shortcuts

| Shortcut | Action |
| --- | --- |
| `Ctrl + O` | Open a PDF file |
| `Ctrl + F` | Toggle search bar |
| `Ctrl + B` | Toggle outline sidebar |
| `Ctrl + Scroll` / Pinch | Zoom in / out smoothly |
| `Ctrl + =` / `Ctrl + -` | Zoom in / out by step |
| `Ctrl + 0` | Reset zoom to `100%` |
| `←` / `→` or `PgUp` / `PgDn` | Previous / next page |
| `Esc` | Close search or dismiss notice |

## Build & Workflows

All source files and automated Windows build workflows are hosted in this GitHub repository.

## Status

> This repository is an experimental **vibecoding** project focused on performance and simplicity for daily reading on Windows.

## Publisher

**naelta** — Copyright (c) 2026 naelta
