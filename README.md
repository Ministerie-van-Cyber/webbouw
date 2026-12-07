# WebCraft

WebCraft is een visuele HTML/CSS-editor, volledig geschreven in Rust (egui/eframe).
Open een HTML-pagina of een projectmap, klik elementen aan op het canvas of in de
DOM-boom, en bewerk structuur, inhoud en stijlen visueel – met een live preview in je browser.

*WebCraft is a visual HTML/CSS editor written entirely in Rust. Open a page or a project
folder, select elements on the canvas or in the DOM tree and edit structure, content and
CSS visually, with live browser preview.*

## Functies

- **Visueel canvas** met eigen layout-engine: block-flow met margin-collapsing, inline tekst
  met regelafbreking, flexbox, grid, positionering (relative/absolute/fixed), lijsten,
  afbeeldingen, formulier-elementen, gradients, schaduwen, afgeronde hoeken en overflow-clipping.
- **Apparaten**: Desktop, Laptop, Tablet, Mobile en Custom – media queries worden toegepast.
  Zoom en “Fit”.
- **Selectie & bewerking**: klik, hover-badges, box-model-weergave, dubbelklik voor inline
  tekstbewerking, contextmenu, drag-and-drop op het canvas en in de boom.
- **DOM-boom**: verplaatsen, dupliceren, wrappen/unwrappen, knippen/kopiëren/plakken.
- **Bibliotheek** met bouwblokken (tekst, layout, formulieren, media, secties) en
  paginasjablonen (Landing, Article, Portfolio). Benodigde CSS wordt automatisch toegevoegd.
- **Element-paneel**: tag, id, classes, attributen, links, afbeeldingen, inner-HTML.
- **Style-paneel**: kies een doel (inline of een van de matchende CSS-regels, met
  specificiteit en media-status), box-model-editor, eigenschappen per groep, kleurkiezer,
  pijltjestoetsen om waarden te verhogen/verlagen.
- **CSS-regels**: alle stylesheets (`<style>` en externe bestanden), regels toevoegen,
  hernoemen en verwijderen, nieuwe CSS-bestanden aanmaken en koppelen.
- **Code-editor** met syntax highlighting voor pagina-HTML, het geselecteerde element en
  elke stylesheet (Ctrl+Enter om toe te passen).
- **Live preview** via een ingebouwde HTTP-server: automatisch herladen en klik-om-te-selecteren
  vanuit de browser.
- Meerdere pagina's in tabs, undo/redo, recente bestanden, projectpaneel.

## Bouwen en starten

```bash
cargo run --release -p webcraft -- examples/demo-site
```

Zonder argument start WebCraft met een lege pagina; je kunt ook een `.html`-bestand meegeven.
Op Linux zijn de gebruikelijke X11/Wayland-bibliotheken nodig (o.a. `libxkbcommon-x11`).

```bash
cargo test
```

## Sneltoetsen

| Toets | Actie |
|---|---|
| Ctrl+N / Ctrl+O / Ctrl+S | Nieuw / Openen / Opslaan |
| Ctrl+Z / Ctrl+Y | Ongedaan maken / Opnieuw |
| Ctrl+C / Ctrl+X / Ctrl+V | Kopiëren / Knippen / Plakken (element) |
| Ctrl+D | Dupliceren |
| Delete | Element verwijderen |
| Alt+↑ / Alt+↓ | Element omhoog/omlaag verplaatsen |
| ↑ ↓ ← → | Navigeren door de boom (ouder/kind/broer) |
| Enter / F2 | Tekst inline bewerken |
| Ctrl+P | Live preview openen |
| Ctrl + / Ctrl − / Ctrl 0 | Zoomen |

## Architectuur

```
crates/
  webcraft-core/   geen GUI-afhankelijkheden
    dom.rs         arena-DOM met boomoperaties
    html.rs        vergevingsgezinde HTML-parser en nette serializer
    css.rs         stylesheet-model, selectors, specificiteit, media queries
    style.rs       cascade en computed styles (var(), calc(), shorthands, …)
    page.rs        pagina + externe stylesheets, undo/redo, invoegen/plaatsen
    library.rs     bouwblokken en sjablonen
  webcraft/        de desktop-app (egui/eframe)
    layout.rs      layout-engine → paint-items en hit-boxes
    paint.rs       tekenen van de layout
    preview.rs     live-preview HTTP-server
    app.rs, ui_*.rs  panelen en interactie
assets/fonts/      Liberation-fonts (SIL Open Font License)
examples/demo-site voorbeeldproject
```

## Beperkingen

De layout-engine is een benadering van een browser: geen `z-index`, geen SVG-rendering,
geen transforms/animaties, externe (http) afbeeldingen worden als placeholder getoond.
Gebruik de live preview voor een pixel-exacte weergave.

## Licenties

De meegeleverde Liberation-fonts vallen onder de SIL Open Font License 1.1
(zie `assets/fonts/LICENSE-Liberation.txt`).
