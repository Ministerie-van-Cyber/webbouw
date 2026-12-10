# Webbouw

*A tool of the Ministerie van Cyber.* Webbouw was previously called WebCraft; settings from
WebCraft are moved over automatically on the first start.

Webbouw is a visual HTML & CSS editor written entirely in Rust (egui/eframe). Start it like any
other app, pick a template or open a page or site folder, click elements on the canvas or in the
DOM tree and edit structure, content and CSS visually, with a live preview in your browser.
Works with **Bootstrap 5** and **Tailwind CSS**. Optionally an **AI assistant** works side by
side with you (bring your own model: Claude, ChatGPT, Gemini, … or a local LLM), AI tools can
connect over **MCP**, and **Nietje** keeps you company.

**Install:** see [INSTALL.md](INSTALL.md). In short: `./install.sh` on macOS/Linux,
`install.ps1` on Windows. Both give you a Webbouw app in your app menu.

## Features

- **Start screen**: new page, new project (a site folder from a template), open page, open
  folder, recent files, and a template gallery with live previews. Drop files or folders on the
  window to open them.
- **Visual canvas** with its own layout engine: block flow with margin collapsing, inline text
  with line breaking, flexbox, grid, positioning (relative/absolute/fixed), lists, images, form
  controls, gradients, shadows, rounded corners and overflow clipping.
- **Devices**: Desktop, Laptop, Tablet, Mobile and Custom; media queries follow. Zoom and Fit.
  Drag the handle on the page's edge to try any width. The **breakpoint bar** lists the widths
  the page's media queries (and Bootstrap/Tailwind) use; click one to jump there. **Side view**
  shows the page at a second width (e.g. phone next to desktop); click there to select.
- **Layout guides**: selecting a grid shows its columns and rows, a Bootstrap `.row` its 12
  columns, and a flex container its items.
- **Select & edit**: click, hover badges, box-model view, double-click to edit text in place,
  context menus, drag and drop on the canvas and in the tree.
- **Drag and drop**: an orange line shows where an element lands. Over a row, the drop goes
  before, after or into the column under the pointer (empty columns too). Hold **Alt** to drop
  a copy instead of moving, press **Esc** to cancel.
- **Selection toolbar** above the selected element: drag handle, select parent, move up/down,
  duplicate and delete.
- **Column width**: a selected Bootstrap column (or a Tailwind `grid-cols-12` child) has a grip
  on its right edge. Drag it to snap to 1–12 columns; it edits the class that sets the width at
  the current page width (e.g. `col-md-3` → `col-md-5`). When that width comes from a smaller
  screen size (say `col-sm-3` on a desktop-sized page), a second, white grip sets a width for
  the current size only (`col-xl-5`) and leaves small screens alone. Click a grip to pick a span.
- **Column spans** (View menu, or **Cols** in the toolbar): every column on the page gets a
  light overlay with the span that applies at this width (`md-4`, `xl-3`, …).
- **Quick classes palette** (press **Shift** twice, or View → Quick classes palette): a small
  floating panel with common Bootstrap/Tailwind classes — text colour, fill, size, weight,
  alignment, padding, margin, border, corners and shadow. In **Set** mode a choice changes the
  selected element(s). In **Paint** mode you pick a class and then click elements on the page to
  give each one that class; Esc stops painting.
- **Several elements at once**: Ctrl+click on the canvas or in the tree adds to the selection,
  Shift+click in the tree selects a range. Dragging, deleting and duplicating then act on all
  of them; "Move selected into this" puts them inside the element you right-click.
- **Repeat count**: type a number before Ctrl+D or an insert from the library to make that many
  copies (e.g. `3` then Ctrl+D).
- **DOM tree**: move, duplicate, wrap/unwrap, cut/copy/paste, change tag, split the parent at
  an element, and hide an element on the canvas while you work around it (the file keeps it).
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
  browser selects the element in Webbouw.
- Multiple pages in tabs, undo/redo with a **History** panel (click a step to go back to it),
  project panel.
- **Components**: right-click an element → *Component → Create component*. Copies are kept in
  step: change one and choose *Update all copies* to update it on every page of the site.
  *Editable areas* inside a component keep their own content per copy.
- **Master pages**: mark areas of a page as editable and it becomes a master page. *New page*
  can start from it; after you save the master, Webbouw offers to update the pages made from it
  (their editable areas, title and description stay). See *Tools → Components & master pages*.
  Components live in `_components/` of the site; pages only get `data-wc-…` attributes.
- **My blocks**: save any element (with its CSS) as a block and reuse it in every project.
- **Assets** panel: images, fonts and media of the site with thumbnails and which are unused.
  Click to insert (or to replace the selected image), drag onto the page, add files to the site;
  clicking a font adds its `@font-face`.
- **Find & replace** (Ctrl+F) in text and attributes; **Check page** (Tools) finds broken links
  and images, missing alt texts and labels, heading order, duplicate ids and missing meta tags.
- Pages changed by another program reload automatically (or Webbouw asks, if you have unsaved
  edits).
- **Export & publish** (File menu): export the site to a folder or ZIP, or upload it to your
  web host over FTPS, SFTP or plain FTP, only sending what changed. Webbouw's `data-wc-…`
  markers are removed on export unless you keep them.
  - **SFTP** logs in with a password or a private key file; the password then unlocks an
    encrypted key. The first connection shows the server's key fingerprint for you to confirm,
    as `ssh` does. Keys in `~/.ssh/known_hosts` are accepted. A server whose key changed is
    refused.
  - Each file is uploaded under a temporary name and then renamed, so visitors never get half a
    file.
  - **Dropped connections**: Webbouw reconnects (after 2, 5, 10 and 20 seconds) and carries on
    where it stopped.
  - If the server stays unreachable, the files that were not uploaded are saved in a local
    **upload queue** in Webbouw's data folder. The *Unfinished uploads* window offers to push
    them now, and again every time Webbouw starts, until you push or discard them.
  - Publishing the site normally later also replaces the queued copy.
- **Bootstrap & Tailwind**: see below.
- **Cyberpunk and retro web**: style presets, blocks, templates and an 88×31 button placer, see
  below.
- **AI assistant** (optional, bring your own model), see below.
- **MCP server** (optional) for AI assistants, see below.
- **Nietje** (optional), see below.

## Bootstrap and Tailwind CSS

Start from the **Bootstrap starter** or **Tailwind starter** template, insert a block from the
*Bootstrap* or *Tailwind* library categories (the framework is linked into the page
automatically), or use **Tools → Frameworks** / **CSS rules → + Framework** on any page. Pages
stay standard HTML that links the framework from the jsDelivr CDN, so they work anywhere.

- **Bootstrap 5.3** CSS is bundled in Webbouw, so the canvas renders Bootstrap pages exactly
  offline. The Bootstrap stylesheet shows up read-only in the CSS panel; override it with your
  own rules.
- **Tailwind CSS**: Webbouw generates the utilities your page uses (spacing, sizing, flex, grid,
  colours with `/opacity`, gradients, typography, borders, radius, shadows, rings, arbitrary
  values like `w-[37rem]`, variants such as `md:`, `lg:`, `hover:`, `dark:`, `!`) and shows them as
  a read-only *Tailwind (generated)* stylesheet. The class field in the Element panel
  autocompletes Tailwind classes. The page itself uses the Tailwind Play CDN script.
- **Visual class controls**: the Element panel shows Bootstrap or Tailwind controls for the
  selection: display, width, spacing, text, colours (with the Tailwind palette), borders,
  shadows, flex, grid, Bootstrap rows/columns and buttons, per breakpoint (all, sm, md, lg, …).

Framework JavaScript (dropdowns, modals, …) doesn't run on the canvas; check it in the live
preview.

## Cyberpunk and retro web

- **Style presets** (*Tools → Style presets*) give a page a whole look in one click: colours,
  fonts and base styles for body, headings, links, forms and rules.
  - *Cyberpunk*: **Neon Night** (cyan/magenta on black), **Toxic Terminal** (green phosphor),
    **Blade Amber** (amber and red). They add a grid background and a **CRT effect**: scanlines
    (1px dark per 3px) and a vignette (dark corners like a curved tube) over the whole page.
    With a Cyberpunk preset on the page, the *Style presets* menu has a *CRT effect* switch and
    sliders for the strength, which set `--wc-scanlines` (default 0.18) and `--wc-vignette`
    (default 0.65); 0 turns a layer off.
  - *Retro*: **Homestead '98** (dark blue, lime links), **Desktop 95** (teal and grey bevels),
    **Plain Paper '96** (browser grey, blue/purple links) and **Arcade Pixel** (pixel font).
  - A preset is a set of CSS variables (`--wc-bg`, `--wc-fg`, `--wc-accent`, `--wc-accent2`,
    `--wc-panel`, `--wc-font`, `--wc-display`, …) in the page stylesheet. Switching presets
    replaces the previous one and keeps your own rules and declarations. Web fonts (Orbitron,
    Share Tech Mono, VT323, Press Start 2P, Comic Neue) load from Google Fonts, with local
    fallbacks.
- **Library blocks** follow the preset colours.
  - *Cyberpunk*: neon hero with glitch heading, a glitch heading that now and then flickers
    into cyan and magenta copies, status-bar nav, neon buttons, terminal window,
    HUD panel with meters, data cards, news ticker, neon divider and data panel.
  - *Retro*: 88×31 button wall and list, scrolling text, under construction, hit counter,
    webring, guestbook, retro window, blinkies, sidebar layout, "what's new", "link to me"
    and a "best viewed in 800×600" footer.
- **Templates**: *Cyberpunk* and *Retro homepage*.
- **88×31 buttons** (*Tools → 88×31 buttons…*, or *Edit buttons…* in the Element panel when a
  button wall is selected):
  - Each button has an image or a drawn text button (classic grey, neon, night blue, candy), a
    link and a site name for the tooltip.
  - Lay buttons out as a **wall**, or as a **list** with the site name and your own text after
    each button.
  - Images you pick are copied into `img/buttons/`. Reorder or remove buttons and update the
    wall at any time.

- **Text effects**: double-click a text element, **select words** in the text editor and click
  an effect. The words are wrapped in a `<span>` with that effect. With nothing selected, the
  effect goes on the whole element. The editor shows the effects that fit the page's preset.
  - *Cyberpunk*: neon glow (two colours), flicker, glitch, highlight (two colours), RGB split,
    redacted (shows on hover), outline, terminal caret, scan line and pulse.
  - *Retro*: rainbow, blink, marker, drop shadow and wavy underline.
  - The Element panel's **Text effects** section switches effects on and off for the selected
    element; effects can be stacked. *Remove effect span* takes an effect span away again.

Glitch headings copy their text into `data-text`; editing the heading updates it.
The canvas shows these effects too, from a preset or from the page's own CSS:
- **CRT effect**: scanlines and a vignette that a page draws with fixed `body::before` /
  `body::after` layers (`repeating-linear-gradient` and `radial-gradient`). They stay put while
  you scroll, like in a browser, and clicks go through to the page.
- **Text glow**: `text-shadow`, including several layers and blur (approximated).
- **Glitch headings**: `::before` / `::after` copies of the text (`content: attr(data-text)`),
  moved with `left`/`top`/`transform: translate()`, cut with `clip-path: inset()` and
  animated with `@keyframes` (`opacity`, `clip-path`, `transform`; `steps()` or linear).

Turn them off with *View → Effects (CRT, glow, glitch)* for precise work. Other animations
(blinking, scrolling text, flicker) only show in the live preview.

## AI assistant (optional, bring your own model)

Turn it on with **Tools → AI assistant** (or on the start screen) and pick a provider in
**AI settings**. A chat panel opens next to the canvas; describe a change and the assistant edits
the open page with the same tools the MCP server offers. Every change is a normal undo step.
**Saved prompts** (*Prompts ▾* in the panel, editable in AI settings) run common requests in one
click, and right-clicking an element offers *Ask AI* with the same prompts for just that element.
*Check page* can hand its findings to the assistant to fix.

| Provider | What you need |
|---|---|
| Claude (Anthropic) | an API key from console.anthropic.com (or `ANTHROPIC_API_KEY`); default model `claude-opus-5-5`, effort setting, server-side model fallbacks on |
| ChatGPT (OpenAI) | an API key (or `OPENAI_API_KEY`) |
| Gemini, Mistral, OpenRouter | an API key (or `GEMINI_API_KEY`, `MISTRAL_API_KEY`, `OPENROUTER_API_KEY`) |
| Ollama, LM Studio, llama.cpp server | the app running locally – nothing leaves your computer |
| Other OpenAI-compatible | a base URL (key optional) |

**Local models.** Pick Ollama, LM Studio or llama.cpp and the settings show **models
recommended for your computer**: Webbouw checks RAM, GPU/VRAM (NVIDIA, AMD, Apple Silicon) and
ranks a curated list of models that call tools reliably and write good HTML/CSS, preferring
models with vision. Each shows its size and whether it runs fast, ok or slowly here.

| Your computer | Typical best pick |
|---|---|
| 8–16 GB RAM, no GPU | Qwen3-VL 8B (vision), Qwen3 8B / 4B |
| GPU with 8–12 GB | Qwen3-VL 8B |
| GPU with 16 GB | Mistral Small 3.2 24B / gpt-oss 20B |
| GPU with 24 GB, Mac with 32–36 GB | Gemma 4 26B A4B (vision) or Qwen3-Coder 30B |
| GPU with 32 GB+, Mac with 48 GB+ | Gemma 4 31B (vision); gpt-oss 120B with 80 GB+ |

With Ollama, **Download** pulls the model with a progress bar and selects it. For LM Studio the
list shows what to search for; for llama.cpp start `llama-server --jinja -c 32768 -m model.gguf`.
Give local servers a context of 32k tokens or more (Ollama: `OLLAMA_CONTEXT_LENGTH=32768`).

**Fetch** lists the provider's models and tests the connection. With *vision* on, the model can
take screenshots of the canvas to check its work (needs a multimodal model). Local models should
support tool calling (e.g. Qwen 3, Llama 3.1+, Mistral Small). Keys are kept in memory unless you
tick *Remember API keys*, which stores them in `ai-keys.json` in Webbouw's data folder (readable
only by your user). Webbouw never sends anything until you send a message.

## MCP: let AI assistants edit your pages

Switch it on under **Tools → MCP server for AI assistants** (or on the start screen, or start
with `webbouw --mcp`). Webbouw then listens on `http://127.0.0.1:7879/mcp` (Streamable HTTP).
It only listens on your own computer and refuses requests coming from websites.

**Tools → MCP setup…** shows the exact snippets with copy buttons.

Claude Code:

```bash
claude mcp add --transport http webbouw http://127.0.0.1:7879/mcp
```

Claude Desktop and other clients that start a command (stdio): add this to the config file and
keep Webbouw running with MCP switched on.

```json
{ "mcpServers": { "webbouw": { "command": "/absolute/path/to/webbouw",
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
| `apply_style_preset`, `set_crt_effect`, `insert_88x31_buttons`, `apply_text_effect` | cyberpunk/retro style presets, the CRT effect, 88×31 button walls, text effects |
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
webbouw [options] [page.html | site-folder]…

  --mcp                  start the MCP server (remembered)
  --no-mcp               don't start the MCP server (remembered)
  --mcp-bridge [url]     stdio MCP server forwarding to a running Webbouw; no window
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
| Ctrl+F | Find & replace |
| Ctrl+C / Ctrl+X / Ctrl+V | Copy / cut / paste element |
| Ctrl+D | Duplicate (type a number first for several copies) |
| Delete | Delete element(s) |
| Ctrl+click / Shift+click | Add to the selection / select a range in the tree |
| Alt while dropping | Drop a copy |
| Esc while dragging | Cancel the drag |
| Shift, Shift | Quick classes palette at the pointer |
| Esc while painting | Stop painting with the palette |
| Alt+↑ / Alt+↓ | Move element up / down |
| ↑ ↓ ← → | Navigate the tree (parent / child / sibling) |
| Enter / F2 | Edit text in place |
| Ctrl+P | Open the live preview |
| Ctrl + / Ctrl − / Ctrl 0 | Zoom |

On macOS, Ctrl is Cmd.

## Building from source

```bash
cargo run --release -p webbouw -- examples/demo-site
cargo test
```

## Architecture

```
crates/
  webbouw-core/   no GUI dependencies
    dom.rs         arena DOM with tree operations
    html.rs        forgiving HTML parser and tidy serializer
    css.rs         stylesheet model, selectors, specificity, media queries
    style.rs       cascade and computed styles (var(), calc(), shorthands, …)
    page.rs        page + external stylesheets, undo/redo, insert/place
    check.rs       page check, find & replace
    components.rs  components, editable areas and master pages
    export.rs      collecting a site for export, ZIP writer
    library.rs     building blocks and templates
    presets.rs     style presets, CSS merging, 88×31 buttons
    snippets.rs    CSS shared by the cyberpunk/retro blocks, templates and presets
    text_fx.rs     text effects and wrapping a text selection in a span
    frameworks.rs  Bootstrap (bundled CSS) and Tailwind integration
    tailwind.rs    Tailwind utility generator and class suggestions
  webbouw/        the desktop app (egui/eframe)
    welcome.rs     start screen
    layout.rs      layout engine → paint items and hit boxes
    paint.rs       painting the layout
    preview.rs     live-preview web server
    mcp.rs         MCP endpoint (HTTP) and stdio bridge
    mcp_tools.rs   the MCP tools, run on the UI thread
    ai.rs          the AI assistant panel (Anthropic and OpenAI-compatible APIs)
    ai/local.rs    hardware detection, local model recommendations, Ollama downloads
    tools.rs       history, find & replace, page check, reload from disk, my blocks
    components_ui.rs  components and master pages in the editor
    ui_framework.rs   Bootstrap/Tailwind class controls
    assets.rs      the Assets panel
    buttons88.rs   style presets menu and the 88×31 button dialog
    text_fx_ui.rs  text effects in the inline editor and Element panel
    publish.rs     export to folder/ZIP, FTP(S) client, reconnecting uploads, upload queue
    sftp.rs        SFTP publishing (SSH, host key checks)
    nietje.rs      Nietje
    icon.rs        the app icon, drawn in code
    app.rs, ui_*.rs  panels and interaction
assets/fonts/      Liberation fonts (SIL Open Font License)
assets/frameworks/ Bootstrap CSS (MIT)
examples/demo-site sample project
install.sh, install.ps1  installers
```

## Limitations

The layout engine approximates a browser: no `z-index`, no SVG rendering, no transforms or
animations, remote (http) images are shown as placeholders, and JavaScript doesn't run. Tailwind
utilities are generated by Webbouw (the common v3/v4 utility set with the classic colour
palette), so colours can differ slightly from Tailwind 4's. Use the live preview for an exact
rendering.

## Licences

Webbouw is MIT licensed (see `LICENSE.md`). The bundled Liberation fonts are under the SIL Open Font License 1.1
(see `assets/fonts/LICENSE-Liberation.txt`). Bootstrap's CSS (MIT, `assets/frameworks/`) is
bundled; Tailwind's colour palette and class names come from Tailwind CSS (MIT, see
`assets/frameworks/LICENSE-tailwindcss.txt`).
