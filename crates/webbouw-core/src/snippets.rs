//! CSS for the style presets and the Cyberpunk / Retro library blocks.
//!
//! They are macros (expanding to string literals) so the page templates can `concat!` the
//! same CSS that the blocks insert. Blocks read the preset variables with a fallback, so they
//! look right on a page without a preset as well.

/// The CRT screen over the whole page: scanlines (1px dark per 3px) and a vignette (dark
/// corners like a curved tube). `--wc-scanlines` and `--wc-vignette` set their strength;
/// 0 turns a layer off.
macro_rules! wc_cyber_crt {
    () => {
        r#"body::before {
  content: "";
  position: fixed;
  inset: 0;
  pointer-events: none;
  z-index: 1000;
  background: radial-gradient(ellipse at center, transparent 55%, rgba(0, 0, 0, var(--wc-vignette, 0.65))), repeating-linear-gradient(0deg, rgba(0, 0, 0, var(--wc-scanlines, 0.18)) 0px, rgba(0, 0, 0, var(--wc-scanlines, 0.18)) 1px, transparent 1px, transparent 3px);
  mix-blend-mode: multiply;
}
"#
    };
}

macro_rules! wc_cyber_base {
    () => {
        concat!(
        r#"html {
  background-color: var(--wc-bg);
}
body {
  margin: 0;
  background-color: var(--wc-bg);
  color: var(--wc-fg);
  font-family: var(--wc-font);
  line-height: 1.6;
}
"#,
        wc_cyber_crt!(),
        r#"body::after {
  content: "";
  position: fixed;
  inset: 0;
  pointer-events: none;
  z-index: -1;
  background-image: linear-gradient(var(--wc-line) 1px, transparent 1px), linear-gradient(90deg, var(--wc-line) 1px, transparent 1px);
  background-size: 48px 48px;
}
h1, h2, h3 {
  font-family: var(--wc-display);
  text-transform: uppercase;
  letter-spacing: 0.08em;
  line-height: 1.15;
}
h1 {
  color: var(--wc-accent);
  text-shadow: 0 0 6px var(--wc-accent), 0 0 22px var(--wc-accent);
}
h2 {
  color: var(--wc-accent2);
  text-shadow: 0 0 6px var(--wc-accent2);
}
h3 {
  color: var(--wc-fg);
}
a {
  color: var(--wc-accent);
  text-decoration: none;
  border-bottom: 1px dashed var(--wc-accent);
}
a:hover {
  color: var(--wc-bg);
  background-color: var(--wc-accent);
}
::selection {
  background-color: var(--wc-accent2);
  color: var(--wc-bg);
}
code, pre, kbd {
  font-family: var(--wc-font);
  color: var(--wc-accent);
}
pre {
  background-color: var(--wc-panel);
  border-left: 3px solid var(--wc-accent);
  padding: 12px 16px;
}
hr {
  border: 0;
  height: 1px;
  background: linear-gradient(90deg, transparent, var(--wc-accent), transparent);
}
button, input, textarea, select {
  font-family: var(--wc-font);
  background-color: var(--wc-panel);
  color: var(--wc-fg);
  border: 1px solid var(--wc-accent);
  border-radius: 0;
  padding: 8px 12px;
}
img {
  max-width: 100%;
}
"#
        )
    };
}

macro_rules! wc_retro_base {
    () => {
        r#"html {
  background-color: var(--wc-bg);
}
body {
  margin: 0;
  padding: 8px;
  background-color: var(--wc-bg);
  color: var(--wc-fg);
  font-family: var(--wc-font);
  line-height: 1.4;
}
h1, h2, h3 {
  font-family: var(--wc-display);
  line-height: 1.2;
  letter-spacing: 0;
  text-transform: none;
}
h1 {
  color: var(--wc-accent);
}
h2 {
  color: var(--wc-accent2);
}
h3 {
  color: var(--wc-fg);
}
a {
  color: var(--wc-link);
  text-decoration: underline;
}
a:visited {
  color: var(--wc-visited);
}
a:hover {
  color: var(--wc-accent2);
}
::selection {
  background-color: var(--wc-link);
  color: var(--wc-bg);
}
hr {
  border: 0;
  border-top: 2px solid var(--wc-lo);
  border-bottom: 2px solid var(--wc-hi);
}
button, input, textarea, select {
  font-family: var(--wc-font);
  background-color: var(--wc-panel);
  color: var(--wc-fg);
  border: 2px outset var(--wc-hi);
  border-radius: 0;
  padding: 3px 8px;
}
img {
  image-rendering: pixelated;
}
"#
    };
}

macro_rules! wc_neon_night_vars {
    () => {
        r#":root {
  --wc-bg: #07070d;
  --wc-fg: #d7e3ff;
  --wc-muted: #7a86a8;
  --wc-panel: #0e0f1a;
  --wc-line: rgba(0, 240, 255, 0.07);
  --wc-accent: #00f0ff;
  --wc-accent2: #ff2bd6;
  --wc-font: "Share Tech Mono", "Courier New", monospace;
  --wc-display: "Orbitron", "Share Tech Mono", monospace;
  --wc-scanlines: 0.18;
  --wc-vignette: 0.65;
}"#
    };
}

macro_rules! wc_homestead_vars {
    () => {
        r#":root {
  --wc-bg: #000033;
  --wc-fg: #ffffff;
  --wc-muted: #9999cc;
  --wc-panel: #000066;
  --wc-line: #3333aa;
  --wc-accent: #ffff00;
  --wc-accent2: #ff00ff;
  --wc-link: #00ff00;
  --wc-visited: #00cccc;
  --wc-hi: #6666ff;
  --wc-lo: #000011;
  --wc-font: "Times New Roman", Times, serif;
  --wc-display: "Comic Sans MS", "Comic Neue", cursive, sans-serif;
}"#
    };
}

// ----------------------------------------------------------------------------- cyberpunk blocks

macro_rules! wc_cy_btn_css {
    () => {
        r#".cy-btn {
  display: inline-block;
  margin: 4px;
  padding: 12px 28px;
  border: 1px solid var(--wc-accent, #00f0ff);
  color: var(--wc-accent, #00f0ff);
  background-color: transparent;
  font-family: var(--wc-display, monospace);
  text-transform: uppercase;
  text-decoration: none;
  letter-spacing: 0.15em;
  box-shadow: 0 0 12px rgba(0, 240, 255, 0.35);
  clip-path: polygon(0 0, 100% 0, 100% 70%, 90% 100%, 0 100%);
}
.cy-btn:hover {
  color: var(--wc-bg, #07070d);
  background-color: var(--wc-accent, #00f0ff);
}
.cy-btn-alt {
  border-color: var(--wc-accent2, #ff2bd6);
  color: var(--wc-accent2, #ff2bd6);
  box-shadow: 0 0 12px rgba(255, 43, 214, 0.35);
}
.cy-btn-alt:hover {
  color: var(--wc-bg, #07070d);
  background-color: var(--wc-accent2, #ff2bd6);
}
"#
    };
}

macro_rules! wc_cy_glitch_css {
    () => {
        r#".cy-glitch {
  position: relative;
  display: inline-block;
  margin: 0;
  font-size: 56px;
  color: var(--wc-fg, #d7e3ff);
  text-shadow: 2px 0 var(--wc-accent2, #ff2bd6), -2px 0 var(--wc-accent, #00f0ff);
}
.cy-glitch::before, .cy-glitch::after {
  content: attr(data-text);
  position: absolute;
  top: 0;
  left: 0;
  width: 100%;
  overflow: hidden;
  background-color: var(--wc-bg, #07070d);
}
.cy-glitch::before {
  left: 2px;
  text-shadow: -2px 0 var(--wc-accent2, #ff2bd6);
  animation: cy-glitch 2.5s infinite linear alternate-reverse;
}
.cy-glitch::after {
  left: -2px;
  text-shadow: 2px 0 var(--wc-accent, #00f0ff);
  animation: cy-glitch 3.1s infinite linear alternate-reverse;
}
@keyframes cy-glitch {
  0% { clip-path: inset(12% 0 78% 0); }
  20% { clip-path: inset(62% 0 18% 0); }
  40% { clip-path: inset(38% 0 44% 0); }
  60% { clip-path: inset(84% 0 4% 0); }
  80% { clip-path: inset(4% 0 88% 0); }
  100% { clip-path: inset(50% 0 30% 0); }
}
"#
    };
}

/// A heading that now and then flickers into cyan and magenta copies: the top half shifts
/// left, the bottom half right, for a moment every few seconds.
macro_rules! wc_cy_glitch_flash_css {
    () => {
        r#".cy-glitch-flash {
  position: relative;
  display: inline-block;
  margin: 0;
  color: var(--wc-fg, #d7e3ff);
}
.cy-glitch-flash::before, .cy-glitch-flash::after {
  content: attr(data-text);
  position: absolute;
  inset: 0;
  opacity: 0;
  pointer-events: none;
}
.cy-glitch-flash::before {
  color: var(--wc-accent, #00f0ff);
  transform: translate(-3px, 0);
  clip-path: inset(0 0 55% 0);
  animation: cy-glitch-flash 4s steps(1) infinite;
}
.cy-glitch-flash::after {
  color: var(--wc-accent2, #ff2bd6);
  transform: translate(3px, 0);
  clip-path: inset(55% 0 0 0);
  animation: cy-glitch-flash 5.3s steps(1) infinite;
}
@keyframes cy-glitch-flash {
  0% { opacity: 0; }
  90% { opacity: 1; }
  92% { opacity: 0; }
  95% { opacity: 1; }
  97% { opacity: 0; }
}
@media (prefers-reduced-motion: reduce) {
  .cy-glitch-flash::before, .cy-glitch-flash::after {
    animation: none;
  }
}
"#
    };
}

macro_rules! wc_cy_blink_css {
    () => {
        "@keyframes cy-blink {\n  50% { opacity: 0; }\n}\n"
    };
}

macro_rules! wc_cy_hero_css {
    () => {
        concat!(
            r#".cy-hero {
  padding: 96px 24px;
  text-align: center;
  border-bottom: 1px solid var(--wc-accent, #00f0ff);
  background: linear-gradient(180deg, var(--wc-panel, #0e0f1a), var(--wc-bg, #07070d));
}
.cy-kicker {
  margin: 0 0 12px;
  color: var(--wc-accent2, #ff2bd6);
  font-size: 13px;
  letter-spacing: 0.3em;
  text-transform: uppercase;
}
.cy-lead {
  max-width: 640px;
  margin: 20px auto 32px;
  color: var(--wc-muted, #7a86a8);
  font-size: 18px;
}
"#,
            wc_cy_glitch_css!(),
            wc_cy_btn_css!()
        )
    };
}

macro_rules! wc_cy_nav_css {
    () => {
        concat!(
            r#".cy-nav {
  position: sticky;
  top: 0;
  z-index: 10;
  display: flex;
  align-items: center;
  justify-content: space-between;
  gap: 24px;
  padding: 14px 24px;
  border-bottom: 1px solid var(--wc-accent, #00f0ff);
  background-color: rgba(0, 0, 0, 0.7);
}
.cy-logo {
  border: 0;
  color: var(--wc-accent, #00f0ff);
  font-family: var(--wc-display, monospace);
  font-size: 20px;
  font-weight: 800;
  letter-spacing: 0.1em;
  text-decoration: none;
}
.cy-nav nav {
  display: flex;
  gap: 20px;
}
.cy-nav nav a {
  border: 0;
  color: var(--wc-fg, #d7e3ff);
  font-size: 13px;
  letter-spacing: 0.15em;
  text-decoration: none;
  text-transform: uppercase;
}
.cy-nav nav a:hover {
  color: var(--wc-accent, #00f0ff);
  background-color: transparent;
}
.cy-status {
  color: var(--wc-accent2, #ff2bd6);
  font-size: 12px;
  letter-spacing: 0.2em;
  animation: cy-blink 2s steps(1) infinite;
}
"#,
            wc_cy_blink_css!()
        )
    };
}

macro_rules! wc_cy_term_css {
    () => {
        concat!(
            r#".cy-term {
  max-width: 640px;
  margin: 24px auto;
  border: 1px solid var(--wc-accent, #00f0ff);
  background-color: var(--wc-panel, #0e0f1a);
  box-shadow: 0 0 18px rgba(0, 240, 255, 0.25);
}
.cy-term-bar {
  display: flex;
  align-items: center;
  gap: 6px;
  padding: 6px 10px;
  background-color: var(--wc-accent, #00f0ff);
  color: var(--wc-bg, #07070d);
  font-size: 12px;
}
.cy-term-bar span {
  display: block;
  width: 10px;
  height: 10px;
  border-radius: 50%;
  background-color: var(--wc-bg, #07070d);
}
.cy-term-bar b {
  margin-left: 8px;
  letter-spacing: 0.1em;
}
.cy-term-body {
  margin: 0;
  padding: 16px;
  border: 0;
  background-color: transparent;
  color: var(--wc-accent, #00f0ff);
  font-family: var(--wc-font, monospace);
  white-space: pre-wrap;
}
.cy-cursor {
  animation: cy-blink 1s steps(1) infinite;
}
"#,
            wc_cy_blink_css!()
        )
    };
}

macro_rules! wc_cy_hud_css {
    () => {
        r#".cy-hud {
  max-width: 420px;
  padding: 16px 20px;
  border: 1px solid var(--wc-accent, #00f0ff);
  background-color: var(--wc-panel, #0e0f1a);
  clip-path: polygon(0 0, calc(100% - 18px) 0, 100% 18px, 100% 100%, 18px 100%, 0 calc(100% - 18px));
}
.cy-hud-head {
  display: flex;
  justify-content: space-between;
  margin-bottom: 12px;
  color: var(--wc-accent2, #ff2bd6);
  font-size: 12px;
  letter-spacing: 0.2em;
}
.cy-meter {
  display: grid;
  grid-template-columns: 90px 1fr;
  align-items: center;
  gap: 12px;
  margin: 8px 0;
  font-size: 13px;
  text-transform: uppercase;
}
.cy-bar {
  height: 8px;
  border: 1px solid rgba(255, 255, 255, 0.15);
  background-color: rgba(255, 255, 255, 0.06);
}
.cy-bar i {
  display: block;
  height: 8px;
  background-color: var(--wc-accent, #00f0ff);
  box-shadow: 0 0 8px var(--wc-accent, #00f0ff);
}
.cy-bar-alt i {
  background-color: var(--wc-accent2, #ff2bd6);
  box-shadow: 0 0 8px var(--wc-accent2, #ff2bd6);
}
"#
    };
}

macro_rules! wc_cy_cards_css {
    () => {
        r#".cy-cards {
  display: grid;
  grid-template-columns: repeat(3, 1fr);
  gap: 20px;
  padding: 24px 0;
}
.cy-card {
  position: relative;
  padding: 24px;
  border: 1px solid rgba(255, 255, 255, 0.1);
  border-top: 2px solid var(--wc-accent, #00f0ff);
  background-color: var(--wc-panel, #0e0f1a);
}
.cy-card:hover {
  border-color: var(--wc-accent2, #ff2bd6);
  box-shadow: 0 0 18px rgba(255, 43, 214, 0.25);
}
.cy-card-no {
  color: var(--wc-accent2, #ff2bd6);
  font-family: var(--wc-display, monospace);
  font-size: 28px;
}
.cy-card h3 {
  margin: 8px 0;
}
.cy-card p {
  margin: 0;
  color: var(--wc-muted, #7a86a8);
}
@media (max-width: 700px) {
  .cy-cards {
    grid-template-columns: 1fr;
  }
}
"#
    };
}

macro_rules! wc_cy_ticker_css {
    () => {
        r#".cy-ticker {
  overflow: hidden;
  padding: 6px 0;
  border-top: 1px solid var(--wc-accent2, #ff2bd6);
  border-bottom: 1px solid var(--wc-accent2, #ff2bd6);
  background-color: var(--wc-panel, #0e0f1a);
  color: var(--wc-accent2, #ff2bd6);
  font-size: 14px;
  letter-spacing: 0.1em;
  white-space: nowrap;
}
.cy-ticker-track {
  display: inline-block;
  animation: cy-ticker 20s linear infinite;
}
@keyframes cy-ticker {
  from { transform: translateX(100vw); }
  to { transform: translateX(-100%); }
}
"#
    };
}

macro_rules! wc_cy_divider_css {
    () => {
        r#".cy-divider {
  display: flex;
  align-items: center;
  gap: 16px;
  margin: 40px 0;
  color: var(--wc-accent, #00f0ff);
  font-size: 12px;
  letter-spacing: 0.3em;
  white-space: nowrap;
}
.cy-divider i {
  display: block;
  flex: 1;
  height: 1px;
  background-color: var(--wc-accent, #00f0ff);
  box-shadow: 0 0 6px var(--wc-accent, #00f0ff);
}
"#
    };
}

macro_rules! wc_cy_panel_css {
    () => {
        r#".cy-panel {
  position: relative;
  max-width: 760px;
  margin: 40px auto;
  padding: 32px;
  border-left: 3px solid var(--wc-accent2, #ff2bd6);
  background-color: var(--wc-panel, #0e0f1a);
  box-shadow: 0 0 0 1px rgba(255, 255, 255, 0.06);
}
.cy-panel::before {
  content: "[ DATA ]";
  position: absolute;
  top: -10px;
  right: 16px;
  padding: 0 8px;
  background-color: var(--wc-bg, #07070d);
  color: var(--wc-accent2, #ff2bd6);
  font-size: 11px;
  letter-spacing: 0.3em;
}
"#
    };
}

macro_rules! wc_cy_page_css {
    () => {
        r#".cy-wrap {
  max-width: 1100px;
  margin: 0 auto;
  padding: 0 24px;
}
.cy-split {
  display: grid;
  grid-template-columns: 1fr 1fr;
  gap: 32px;
  align-items: start;
}
.cy-footer {
  margin-top: 48px;
  padding: 24px;
  border-top: 1px solid var(--wc-accent, #00f0ff);
  color: var(--wc-muted, #7a86a8);
  font-size: 12px;
  letter-spacing: 0.2em;
  text-align: center;
}
@media (max-width: 700px) {
  .cy-split {
    grid-template-columns: 1fr;
  }
}
"#
    };
}

// --------------------------------------------------------------------------------- retro blocks

macro_rules! wc_buttons_css {
    () => {
        r#".rt-buttons {
  display: flex;
  flex-wrap: wrap;
  align-items: center;
  gap: 4px;
  margin: 12px 0;
  padding: 0;
  list-style: none;
}
.rt-buttons a {
  border: 0;
}
.rt-buttons img {
  display: block;
  width: 88px;
  height: 31px;
  image-rendering: pixelated;
}
.rt-b88 {
  display: flex;
  align-items: center;
  justify-content: center;
  box-sizing: border-box;
  width: 88px;
  height: 31px;
  overflow: hidden;
  font-family: Verdana, Arial, sans-serif;
  font-size: 10px;
  font-weight: 700;
  line-height: 1;
  text-align: center;
  text-decoration: none;
  white-space: nowrap;
}
.rt-buttons .rt-b88-classic {
  border: 2px outset #ffffff;
  background-color: #c0c0c0;
  color: #000080;
}
.rt-buttons .rt-b88-neon {
  border: 1px solid #ff2bd6;
  background-color: #000000;
  color: #00f0ff;
  text-shadow: 0 0 4px #00f0ff;
  text-transform: uppercase;
}
.rt-buttons .rt-b88-night {
  border: 1px solid #6666ff;
  background: linear-gradient(180deg, #1a237e, #000033);
  color: #ffff66;
}
.rt-buttons .rt-b88-candy {
  border: 1px solid #660066;
  background: linear-gradient(180deg, #ff99cc, #cc33ff);
  color: #ffffff;
}
.rt-buttons-list {
  flex-direction: column;
  align-items: flex-start;
  gap: 8px;
}
.rt-buttons-list li {
  display: flex;
  align-items: center;
  gap: 10px;
}
.rt-buttons-list .rt-b88-name {
  font-weight: 700;
}
"#
    };
}

macro_rules! wc_rt_blink_css {
    () => {
        "@keyframes rt-blink {\n  50% { visibility: hidden; }\n}\n"
    };
}

macro_rules! wc_rt_marquee_css {
    () => {
        r#".rt-marquee {
  overflow: hidden;
  margin: 8px 0;
  padding: 4px 0;
  border: 2px inset #808080;
  background-color: #000000;
  color: #ffff00;
  font-family: "Courier New", monospace;
  font-weight: 700;
  white-space: nowrap;
}
.rt-marquee span {
  display: inline-block;
  animation: rt-marquee 16s linear infinite;
}
@keyframes rt-marquee {
  from { transform: translateX(100vw); }
  to { transform: translateX(-100%); }
}
"#
    };
}

macro_rules! wc_rt_construction_css {
    () => {
        concat!(
            r#".rt-construction {
  max-width: 440px;
  margin: 16px auto;
  padding: 10px;
  background-color: #111111;
  background-image: repeating-linear-gradient(45deg, #ffcc00 0, #ffcc00 14px, #111111 14px, #111111 28px);
}
.rt-construction div {
  padding: 12px;
  background-color: #ffcc00;
  color: #000000;
  font-family: Verdana, Arial, sans-serif;
  text-align: center;
}
.rt-construction strong {
  display: block;
  font-size: 20px;
  letter-spacing: 0.1em;
  animation: rt-blink 1s steps(1) infinite;
}
.rt-construction p {
  margin: 4px 0 0;
}
"#,
            wc_rt_blink_css!()
        )
    };
}

macro_rules! wc_rt_counter_css {
    () => {
        r#".rt-counter {
  font-size: 13px;
  text-align: center;
}
.rt-digits {
  display: inline-block;
  padding: 2px 6px;
  border: 2px inset #808080;
  background-color: #000000;
  color: #33ff33;
  font-family: "Courier New", monospace;
  font-size: 18px;
  letter-spacing: 0.25em;
}
"#
    };
}

macro_rules! wc_rt_webring_css {
    () => {
        r#".rt-webring {
  max-width: 460px;
  margin: 16px auto;
  padding: 8px 12px;
  border: 3px ridge var(--wc-hi, #ffffff);
  background-color: var(--wc-panel, #c0c0c0);
  color: var(--wc-fg, #000000);
  font-size: 14px;
  text-align: center;
}
.rt-webring p {
  margin: 4px 0;
}
"#
    };
}

macro_rules! wc_rt_guestbook_css {
    () => {
        r#".rt-guestbook {
  max-width: 560px;
  margin: 24px auto;
}
.rt-gb-form {
  display: flex;
  flex-direction: column;
  gap: 8px;
  padding: 12px;
  border: 2px outset var(--wc-hi, #ffffff);
  background-color: var(--wc-panel, #c0c0c0);
}
.rt-gb-form label {
  display: flex;
  flex-direction: column;
  gap: 2px;
  font-size: 13px;
}
.rt-gb-form button {
  align-self: flex-start;
}
.rt-gb-entry {
  margin-top: 10px;
  padding: 8px 12px;
  border: 1px dashed var(--wc-muted, #808080);
}
.rt-gb-entry p {
  margin: 2px 0;
}
.rt-gb-meta {
  color: var(--wc-muted, #808080);
  font-size: 12px;
}
"#
    };
}

macro_rules! wc_rt_window_css {
    () => {
        r#".rt-window {
  max-width: 480px;
  margin: 16px auto;
  border: 2px outset #dfdfdf;
  background-color: #c0c0c0;
  color: #000000;
  box-shadow: 1px 1px 0 #000000;
  font-family: Tahoma, Arial, sans-serif;
  font-size: 13px;
}
.rt-window-title {
  display: flex;
  align-items: center;
  justify-content: space-between;
  padding: 3px 4px 3px 6px;
  background: linear-gradient(90deg, #000080, #1084d0);
  color: #ffffff;
  font-weight: 700;
}
.rt-window-btns {
  display: flex;
  gap: 2px;
}
.rt-window-btns b {
  display: flex;
  align-items: center;
  justify-content: center;
  width: 16px;
  height: 14px;
  border: 1px outset #ffffff;
  background-color: #c0c0c0;
  color: #000000;
  font-size: 10px;
  line-height: 1;
}
.rt-window-body {
  padding: 12px;
}
.rt-window-body p {
  margin: 0 0 8px;
}
"#
    };
}

macro_rules! wc_rt_blinkies_css {
    () => {
        r#".rt-blinkies {
  display: flex;
  flex-wrap: wrap;
  gap: 4px;
  margin: 12px 0;
}
.rt-blinkie {
  display: flex;
  align-items: center;
  justify-content: center;
  box-sizing: border-box;
  width: 150px;
  height: 20px;
  overflow: hidden;
  border: 1px solid #ff66cc;
  background-color: #330033;
  color: #ff66cc;
  font-family: "Courier New", monospace;
  font-size: 11px;
  font-weight: 700;
  white-space: nowrap;
  animation: rt-blinkie 0.8s steps(1) infinite;
}
.rt-blinkie-alt {
  border-color: #66ffff;
  background-color: #003333;
  color: #66ffff;
}
@keyframes rt-blinkie {
  50% { filter: invert(1); }
}
"#
    };
}

macro_rules! wc_rt_layout_css {
    () => {
        r#".rt-layout {
  display: grid;
  grid-template-columns: 180px 1fr;
  gap: 12px;
  max-width: 860px;
  margin: 0 auto;
}
.rt-sidebar {
  padding: 8px;
  border: 2px outset var(--wc-hi, #ffffff);
  background-color: var(--wc-panel, #c0c0c0);
}
.rt-sidebar h3 {
  margin: 0 0 6px;
  font-size: 14px;
}
.rt-sidebar ul {
  margin: 0;
  padding-left: 18px;
  list-style: square;
}
.rt-main {
  padding: 8px 12px;
  border: 2px inset var(--wc-hi, #ffffff);
  background-color: var(--wc-panel, #c0c0c0);
}
@media (max-width: 640px) {
  .rt-layout {
    grid-template-columns: 1fr;
  }
}
"#
    };
}

macro_rules! wc_rt_news_css {
    () => {
        r#".rt-news {
  max-width: 480px;
  padding: 8px 12px;
  border: 1px solid var(--wc-line, #808080);
}
.rt-news h3 {
  margin: 0 0 6px;
}
.rt-news ul {
  margin: 0;
  padding-left: 0;
  list-style: none;
  font-size: 13px;
}
.rt-news li {
  padding: 3px 0;
  border-bottom: 1px dotted var(--wc-line, #808080);
}
.rt-news b {
  margin-right: 6px;
  color: var(--wc-accent2, #800000);
}
"#
    };
}

macro_rules! wc_rt_footer_css {
    () => {
        r#".rt-footer {
  margin-top: 24px;
  padding: 12px;
  border-top: 2px groove var(--wc-hi, #ffffff);
  color: var(--wc-muted, #404040);
  font-size: 12px;
  text-align: center;
}
.rt-footer p {
  margin: 4px 0;
}
"#
    };
}

macro_rules! wc_rt_linkme_css {
    () => {
        r#".rt-linkme {
  max-width: 420px;
  margin: 12px 0;
}
.rt-linkme textarea {
  box-sizing: border-box;
  width: 100%;
  height: 64px;
  font-family: "Courier New", monospace;
  font-size: 11px;
}
"#
    };
}
