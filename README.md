# Cosmic Translate Applet

A DeepL translation applet for the COSMIC desktop environment.

## Features

- Translate between English and Simplified Chinese using the DeepL API.
- Automatically switch translation direction when Chinese text is detected.
- Translate selected text with `Ctrl+Shift+T`.
- Open an empty translation window with `Ctrl+Shift+E`.
- Configure the DeepL API key through a user-selected text file.

## Requirements

- COSMIC desktop environment
- DeepL API key
- `wl-clipboard` for selected-text translation
- Rust toolchain and `just` for building

## Build and install

Run `just install` to build the release binary and install the app under `~/.local`.
