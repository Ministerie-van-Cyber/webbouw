# WebCraft

WebCraft is a visual HTML & CSS editor written entirely in Rust (egui/eframe). Start it like any
other app, pick a template or open a page or site folder, click elements on the canvas or in the
DOM tree and edit structure, content and CSS visually, with a live preview in your browser.
Optionally, AI assistants can work on your pages over **MCP**, and **Nietje** keeps you company.

**Install:** see [INSTALL.md](INSTALL.md). In short: `./install.sh` on macOS/Linux,
`install.ps1` on Windows. Both give you a WebCraft app in your app menu.

## Features

- **Start screen**: new page, new project (a site folder from a template), open page, open
  folder, recent files, and a template gallery with live previews. Drop files or folders on the
  window to open them.
- **Visual canvas** with its own layout engine: block flow with margin collapsing, inline text
  with line breaking, flexbox, grid, positioning (relative/absolute/fixed), lists, images, form
  controls, gradients, shadows, rounded corners and overflow clipping.
- **Devices**: Desktop, Laptop, Tablet, Mobile and Custom; media queries follow. Zoom and Fit.
- **Select & edit**: click, hover badges, box-model view, double-click to edit text in place,
  context menus, drag and drop on the canvas and in the tree.
- **DOM tree**: move, duplicate, wrap/unwrap, cut/copy/paste.
- **Library** of building blocks (text, layout, forms, media, sections) and page templates
  (Landing, Article, Portfolio). The CSS a block needs is added automatically.
- **Element panel**: tag, id, classes, attributes, links, images, inner HTML.
- **Style panel**: choose a target (inline, or one of the matching CSS rules with specificity and
  media state), box-model editor, grouped properties, colour picker, arrow keys to nudge values.
- **CSS rules**: all stylesheets (`<style>` and linked files); add, rename and delete rules,
  create and link new CSS files.
- **Code editor** with syntax highlighting for the page, the selected element and every
  stylesheet (Ctrl+Enter applies).
- **Live preview** through a built-in web server: reloads automatically, and clicking in the
  browser selects the element in WebCraft.
- Multiple pages in tabs, undo/redo, project panel.
- **MCP server** (optional) for AI assistants, see below.
- **Nietje** (optional), see below.

## MCP: let AI assistants edit your pages

Switch it on under **Tools → MCP server for AI assistants** (or on the start screen, or start
with `webcraft --mcp`). WebCraft then listens on `http://127.0.0.1:7879/mcp` (Streamable HTTP).
It only listens on your own computer and refuses requests coming from websites.

**Tools → MCP setup…** shows the exact snippets with copy buttons.

Claude Code:

```bash
claude mcp add --transport http webcraft http://127.0.0.1:7879/mcp
```

Claude Desktop and other clients that start a command (stdio): add this to the config file and
keep WebCraft running with MCP switched on.

```json
{ "mcpServers": { "webcraft": { "command": "/absolute/path/to/webcraft",
    "args": ["--mcp-bridge", "http://127.0.0.1:7879/mcp"] } } }
```

The tools work on the pages open in the editor, so you see every change happen and can undo it
with Ctrl+Z:

| Tool | What it does |
|---|---|
| `get_status`, `list_library` | open pages, project, device, selection; templates and blocks |
| `new_page`, `open`, `switch_page`, `save_page`, `close_page` | page and file handling |
| `get_outline`, `query`, `get_html`, `get_css` | read the element tree (with ids), selectors, HTML, stylesheets |
| `set_page_html`, `replace_element`, `set_inner_html`, `set_text` | change content |
| `insert_html`, `insert_block`, `move_element`, `remove_element` | change structure |
| `set_attributes`, `set_inline_style` | attributes, classes, inline styles |
| `set_css_rule`, `remove_css_rule`, `set_stylesheet` | CSS rules (also inside media queries) |
| `select`, `set_device`, `undo`, `redo` | drive the editor |
| `get_screenshot` | a PNG of the canvas, so the assistant can see the result |

Elements are addressed by `id` (the numbers in `get_outline` and `query`) or by a CSS `selector`.

## Nietje

Nietje (Dutch for staple; not a paperclip) is an optional assistant that sits in the corner of
the window. Choose a mode on the start screen or under **View → Nietje (assistant)**:

- **Helpful**: tips that fit your page: a missing viewport meta tag (one click adds it), images
  without alt text, a missing `<title>` or `<h1>`, lots of inline styles, checking the mobile
  view, the live preview, unsaved work. Plus the occasional bad joke.
- **CHAOS**: works against you. Nudges elements, recolours headings, shuffles sections, changes
  fonts, sometimes refuses deletions, and hears "yes" when you say "no". Every bit of chaos is a
  normal edit, so Ctrl+Z undoes it.
- **Off**.

Click Nietje for wisdom; *zzz* keeps it quiet for 10 minutes.

## Command line

```
webcraft [options] [page.html | site-folder]…

  --mcp                  start the MCP server (remembered)
  --no-mcp               don't start the MCP server (remembered)
  --mcp-bridge [url]     stdio MCP server forwarding to a running WebCraft; no window
  --write-icon <file>    write the app icon (.png or .ico) and exit
  -h, --help / -V, --version
```

## Keyboard shortcuts

| Keys | Action |
|---|---|
| Ctrl+N / Ctrl+O / Ctrl+Shift+O | New page / open page / open folder |
| Ctrl+S / Ctrl+Shift+S | Save / save as |
| Ctrl+W | Close page (closing the last one shows the start screen) |
| Ctrl+Z / Ctrl+Y | Undo / redo |
| Ctrl+C / Ctrl+X / Ctrl+V | Copy / cut / paste element |
| Ctrl+D | Duplicate |
| Delete | Delete element |
| Alt+↑ / Alt+↓ | Move element up / down |
| ↑ ↓ ← → | Navigate the tree (parent / child / sibling) |
| Enter / F2 | Edit text in place |
| Ctrl+P | Open the live preview |
| Ctrl + / Ctrl − / Ctrl 0 | Zoom |

On macOS, Ctrl is Cmd.

## Building from source

```bash
cargo run --release -p webcraft -- examples/demo-site
cargo test
```

## Architecture

```
crates/
  webcraft-core/   no GUI dependencies
    dom.rs         arena DOM with tree operations
    html.rs        forgiving HTML parser and tidy serializer
    css.rs         stylesheet model, selectors, specificity, media queries
    style.rs       cascade and computed styles (var(), calc(), shorthands, …)
    page.rs        page + external stylesheets, undo/redo, insert/place
    library.rs     building blocks and templates
  webcraft/        the desktop app (egui/eframe)
    welcome.rs     start screen
    layout.rs      layout engine → paint items and hit boxes
    paint.rs       painting the layout
    preview.rs     live-preview web server
    mcp.rs         MCP endpoint (HTTP) and stdio bridge
    mcp_tools.rs   the MCP tools, run on the UI thread
    nietje.rs      Nietje
    icon.rs        the app icon, drawn in code
    app.rs, ui_*.rs  panels and interaction
assets/fonts/      Liberation fonts (SIL Open Font License)
examples/demo-site sample project
install.sh, install.ps1  installers
```

## Limitations

The layout engine approximates a browser: no `z-index`, no SVG rendering, no transforms or
animations, remote (http) images are shown as placeholders. Use the live preview for an exact
rendering.

## Licences

WebCraft is MIT licensed. The bundled Liberation fonts are under the SIL Open Font License 1.1
(see `assets/fonts/LICENSE-Liberation.txt`).
