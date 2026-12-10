# Changelog

All notable changes to Webbouw. Versions follow [Semantic Versioning](https://semver.org/).

## 0.2.0 — 2026-12-10

Editing interactions for moving content around a page, especially inside rows and columns.

### Added
- **Drop into columns**: over a Bootstrap row or a horizontal flex/grid container, a drop goes
  before, after or into the column under the pointer, empty columns included.
- **Alt** while dropping makes a copy; **Esc** cancels a drag.
- **Selection toolbar** above the selected element: drag handle, select parent, move up/down,
  duplicate, delete.
- **Column width grips** on Bootstrap columns and Tailwind `grid-cols-12` children: drag to
  1–12 columns, or click for a span picker. A second, white grip sets a width for the current
  screen size only when the width comes from a smaller one.
- **Column spans overlay** (View menu, or **Cols** in the toolbar).
- **Quick classes palette** (Shift twice): common framework classes for the selection, or a
  paint mode that adds a class to each element you click.
- **Multiple selection**: Ctrl+click on the canvas and in the tree, Shift+click for a range in
  the tree. Move, delete and duplicate act on all selected elements.
- **Repeat count**: type a number before Ctrl+D or a library insert for that many copies.
- Context menu: **Change tag to**, **Split parent here**, **Move selected into this**,
  **Hide on canvas**.

### Fixed
- Canvas drags pick up the element under the press point, not the one under the pointer once
  the drag starts.
- Esc in an open menu or picker closes only that, without also selecting the parent.

## 0.1.0

First version: the visual canvas with its own layout engine, devices and breakpoints, DOM tree,
library and templates, element and style panels, code editor, Bootstrap and Tailwind tools,
cyberpunk and retro presets (88×31 buttons, text effects, CRT, glow and glitch on the canvas),
the optional bring-your-own AI assistant, the MCP server, Nietje, live preview, and publishing
over FTP/SFTP. Installers for Linux, macOS and Windows.
