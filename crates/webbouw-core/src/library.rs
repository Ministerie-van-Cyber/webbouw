//! Built-in building blocks (insertable snippets) and starter page templates.

pub struct Block {
    pub name: &'static str,
    pub category: &'static str,
    pub html: &'static str,
    /// CSS rules that the block relies on; added to the page stylesheet on first insert.
    pub css: &'static str,
}

pub const CATEGORIES: &[&str] = &["Text", "Basic", "Layout", "Forms", "Media", "Sections", "Bootstrap", "Tailwind", "Cyberpunk", "Retro"];

impl Block {
    /// The CSS framework a block is written for; inserting it links the framework into the page.
    pub fn framework(&self) -> Option<crate::frameworks::Framework> {
        match self.category {
            "Bootstrap" => Some(crate::frameworks::Framework::Bootstrap),
            "Tailwind" => Some(crate::frameworks::Framework::Tailwind),
            _ => None,
        }
    }
}

pub const BLOCKS: &[Block] = &[
    // Text
    Block { name: "Heading 1", category: "Text", html: "<h1>Heading</h1>", css: "" },
    Block { name: "Heading 2", category: "Text", html: "<h2>Heading</h2>", css: "" },
    Block { name: "Heading 3", category: "Text", html: "<h3>Heading</h3>", css: "" },
    Block { name: "Paragraph", category: "Text", html: "<p>Write something interesting here. Double-click to edit this text.</p>", css: "" },
    Block { name: "Link", category: "Text", html: "<a href=\"#\">Link text</a>", css: "" },
    Block { name: "Bold", category: "Text", html: "<strong>bold text</strong>", css: "" },
    Block { name: "Span", category: "Text", html: "<span>text</span>", css: "" },
    Block { name: "Blockquote", category: "Text", html: "<blockquote>A short quote that is worth highlighting.</blockquote>", css: "" },
    Block { name: "Unordered list", category: "Text", html: "<ul>\n<li>First item</li>\n<li>Second item</li>\n<li>Third item</li>\n</ul>", css: "" },
    Block { name: "Ordered list", category: "Text", html: "<ol>\n<li>Step one</li>\n<li>Step two</li>\n<li>Step three</li>\n</ol>", css: "" },
    Block { name: "List item", category: "Text", html: "<li>List item</li>", css: "" },
    Block { name: "Code block", category: "Text", html: "<pre><code>fn main() {\n    println!(\"hello\");\n}</code></pre>", css: "" },
    // Basic
    Block { name: "Div", category: "Basic", html: "<div></div>", css: "" },
    Block { name: "Section", category: "Basic", html: "<section></section>", css: "" },
    Block { name: "Button", category: "Basic", html: "<a href=\"#\" class=\"btn\">Button</a>", css: ".btn {\n  display: inline-block;\n  padding: 10px 20px;\n  background-color: #3b5bdb;\n  color: #ffffff;\n  border-radius: 6px;\n  text-decoration: none;\n  font-weight: 600;\n}" },
    Block { name: "Horizontal rule", category: "Basic", html: "<hr>", css: "" },
    Block { name: "Line break", category: "Basic", html: "<br>", css: "" },
    Block { name: "Table", category: "Basic", html: "<table>\n<thead><tr><th>Name</th><th>Value</th></tr></thead>\n<tbody><tr><td>Alpha</td><td>1</td></tr><tr><td>Beta</td><td>2</td></tr></tbody>\n</table>", css: "" },
    // Layout
    Block { name: "Container", category: "Layout", html: "<div class=\"container\"></div>", css: ".container {\n  max-width: 1100px;\n  margin: 0 auto;\n  padding: 0 20px;\n}" },
    Block { name: "Row: 2 columns", category: "Layout", html: "<div class=\"row\">\n<div class=\"col\"><p>Column one</p></div>\n<div class=\"col\"><p>Column two</p></div>\n</div>", css: ".row {\n  display: flex;\n  flex-wrap: wrap;\n  gap: 24px;\n}\n.col {\n  flex: 1;\n  min-width: 220px;\n}" },
    Block { name: "Row: 3 columns", category: "Layout", html: "<div class=\"row\">\n<div class=\"col\"><p>Column one</p></div>\n<div class=\"col\"><p>Column two</p></div>\n<div class=\"col\"><p>Column three</p></div>\n</div>", css: ".row {\n  display: flex;\n  flex-wrap: wrap;\n  gap: 24px;\n}\n.col {\n  flex: 1;\n  min-width: 220px;\n}" },
    Block { name: "Column", category: "Layout", html: "<div class=\"col\"></div>", css: ".col {\n  flex: 1;\n  min-width: 220px;\n}" },
    Block { name: "Grid (3)", category: "Layout", html: "<div class=\"grid\">\n<div>One</div>\n<div>Two</div>\n<div>Three</div>\n</div>", css: ".grid {\n  display: grid;\n  grid-template-columns: repeat(3, 1fr);\n  gap: 20px;\n}" },
    Block { name: "Stack", category: "Layout", html: "<div class=\"stack\">\n<p>Item one</p>\n<p>Item two</p>\n</div>", css: ".stack {\n  display: flex;\n  flex-direction: column;\n  gap: 12px;\n}" },
    Block { name: "Spacer", category: "Layout", html: "<div class=\"spacer\"></div>", css: ".spacer {\n  height: 48px;\n}" },
    // Forms
    Block { name: "Form", category: "Forms", html: "<form class=\"form\">\n<label>Name <input type=\"text\" name=\"name\" placeholder=\"Your name\"></label>\n<label>Email <input type=\"email\" name=\"email\" placeholder=\"you@example.com\"></label>\n<label>Message <textarea name=\"message\"></textarea></label>\n<button type=\"submit\">Send</button>\n</form>", css: ".form {\n  display: flex;\n  flex-direction: column;\n  gap: 12px;\n  max-width: 420px;\n}\n.form label {\n  display: flex;\n  flex-direction: column;\n  gap: 4px;\n}" },
    Block { name: "Text input", category: "Forms", html: "<input type=\"text\" placeholder=\"Text\">", css: "" },
    Block { name: "Text area", category: "Forms", html: "<textarea></textarea>", css: "" },
    Block { name: "Checkbox", category: "Forms", html: "<label><input type=\"checkbox\"> Check me</label>", css: "" },
    Block { name: "Select", category: "Forms", html: "<select><option>Option one</option><option>Option two</option></select>", css: "" },
    Block { name: "Form button", category: "Forms", html: "<button type=\"button\">Button</button>", css: "" },
    // Media
    Block { name: "Image", category: "Media", html: "<img src=\"\" alt=\"Image\" width=\"320\" height=\"200\">", css: "" },
    Block { name: "Figure", category: "Media", html: "<figure>\n<img src=\"\" alt=\"Image\" width=\"320\" height=\"200\">\n<figcaption>Caption text</figcaption>\n</figure>", css: "" },
    Block { name: "Video", category: "Media", html: "<video controls width=\"480\" height=\"270\"></video>", css: "" },
    Block { name: "Embed (iframe)", category: "Media", html: "<iframe src=\"about:blank\" width=\"480\" height=\"270\"></iframe>", css: "" },
    // Sections
    Block {
        name: "Navigation bar",
        category: "Sections",
        html: "<nav class=\"navbar\">\n<a href=\"#\" class=\"brand\">Brand</a>\n<div class=\"nav-links\"><a href=\"#\">Home</a><a href=\"#\">Features</a><a href=\"#\">Pricing</a><a href=\"#\">Contact</a></div>\n</nav>",
        css: ".navbar {\n  display: flex;\n  align-items: center;\n  justify-content: space-between;\n  padding: 16px 32px;\n  background-color: #1f2430;\n}\n.navbar a {\n  color: #e9ecf2;\n  text-decoration: none;\n}\n.navbar .brand {\n  font-size: 20px;\n  font-weight: 700;\n}\n.nav-links {\n  display: flex;\n  gap: 24px;\n}",
    },
    Block {
        name: "Hero",
        category: "Sections",
        html: "<section class=\"hero\">\n<h1>Build something great</h1>\n<p>A short sentence that explains what this page is about and why it matters.</p>\n<a href=\"#\" class=\"btn\">Get started</a>\n</section>",
        css: ".hero {\n  padding: 96px 32px;\n  text-align: center;\n  background: linear-gradient(135deg, #3b5bdb, #7048e8);\n  color: #ffffff;\n}\n.hero h1 {\n  font-size: 48px;\n  margin: 0 0 16px;\n}\n.hero p {\n  font-size: 20px;\n  margin: 0 auto 32px;\n  max-width: 640px;\n}\n.btn {\n  display: inline-block;\n  padding: 10px 20px;\n  background-color: #3b5bdb;\n  color: #ffffff;\n  border-radius: 6px;\n  text-decoration: none;\n  font-weight: 600;\n}\n.hero .btn {\n  background-color: #ffffff;\n  color: #3b5bdb;\n}",
    },
    Block {
        name: "Feature cards",
        category: "Sections",
        html: "<section class=\"features\">\n<div class=\"card\"><h3>Fast</h3><p>Everything is designed to load quickly and feel responsive.</p></div>\n<div class=\"card\"><h3>Flexible</h3><p>Rearrange, restyle and extend each part as you like.</p></div>\n<div class=\"card\"><h3>Friendly</h3><p>Clear structure that is easy to read and maintain.</p></div>\n</section>",
        css: ".features {\n  display: flex;\n  flex-wrap: wrap;\n  gap: 24px;\n  padding: 64px 32px;\n}\n.card {\n  flex: 1;\n  min-width: 220px;\n  padding: 24px;\n  border: 1px solid #e3e6ee;\n  border-radius: 10px;\n  background-color: #ffffff;\n  box-shadow: 0 4px 14px rgba(0, 0, 0, 0.06);\n}",
    },
    Block {
        name: "Card",
        category: "Sections",
        html: "<div class=\"card\"><h3>Card title</h3><p>Some supporting text for this card.</p></div>",
        css: ".card {\n  flex: 1;\n  min-width: 220px;\n  padding: 24px;\n  border: 1px solid #e3e6ee;\n  border-radius: 10px;\n  background-color: #ffffff;\n  box-shadow: 0 4px 14px rgba(0, 0, 0, 0.06);\n}",
    },
    Block {
        name: "Call to action",
        category: "Sections",
        html: "<section class=\"cta\">\n<h2>Ready to begin?</h2>\n<p>Join today and start creating in minutes.</p>\n<a href=\"#\" class=\"btn\">Sign up</a>\n</section>",
        css: ".cta {\n  padding: 64px 32px;\n  text-align: center;\n  background-color: #f1f3f9;\n}\n.btn {\n  display: inline-block;\n  padding: 10px 20px;\n  background-color: #3b5bdb;\n  color: #ffffff;\n  border-radius: 6px;\n  text-decoration: none;\n  font-weight: 600;\n}",
    },
    Block {
        name: "Footer",
        category: "Sections",
        html: "<footer class=\"site-footer\">\n<p>&copy; 2026 Your Company. All rights reserved.</p>\n</footer>",
        css: ".site-footer {\n  padding: 32px;\n  text-align: center;\n  background-color: #1f2430;\n  color: #aab1c2;\n}",
    },

    // Bootstrap 5
    Block {
        name: "Bootstrap navbar",
        category: "Bootstrap",
        html: "<nav class=\"navbar navbar-expand-lg bg-body-tertiary\">\n<div class=\"container\">\n<a class=\"navbar-brand\" href=\"#\">Brand</a>\n<button class=\"navbar-toggler\" type=\"button\" data-bs-toggle=\"collapse\" data-bs-target=\"#mainNav\"><span class=\"navbar-toggler-icon\"></span></button>\n<div class=\"collapse navbar-collapse\" id=\"mainNav\">\n<ul class=\"navbar-nav ms-auto\">\n<li class=\"nav-item\"><a class=\"nav-link active\" href=\"#\">Home</a></li>\n<li class=\"nav-item\"><a class=\"nav-link\" href=\"#\">Features</a></li>\n<li class=\"nav-item\"><a class=\"nav-link\" href=\"#\">Pricing</a></li>\n<li class=\"nav-item\"><a class=\"nav-link\" href=\"#\">Contact</a></li>\n</ul>\n</div>\n</div>\n</nav>",
        css: "",
    },
    Block {
        name: "Bootstrap hero",
        category: "Bootstrap",
        html: "<section class=\"py-5 text-center bg-body-tertiary\">\n<div class=\"container py-5\">\n<h1 class=\"display-4 fw-bold\">Build something great</h1>\n<p class=\"lead mb-4\">A short sentence that explains what this page is about and why it matters.</p>\n<a href=\"#\" class=\"btn btn-primary btn-lg me-2\">Get started</a>\n<a href=\"#\" class=\"btn btn-outline-secondary btn-lg\">Learn more</a>\n</div>\n</section>",
        css: "",
    },
    Block {
        name: "Bootstrap cards",
        category: "Bootstrap",
        html: "<div class=\"container py-5\">\n<div class=\"row row-cols-1 row-cols-md-3 g-4\">\n<div class=\"col\"><div class=\"card h-100\"><div class=\"card-body\"><h5 class=\"card-title\">Fast</h5><p class=\"card-text\">Everything is designed to load quickly and feel responsive.</p><a href=\"#\" class=\"btn btn-primary\">Read more</a></div></div></div>\n<div class=\"col\"><div class=\"card h-100\"><div class=\"card-body\"><h5 class=\"card-title\">Flexible</h5><p class=\"card-text\">Rearrange, restyle and extend each part as you like.</p><a href=\"#\" class=\"btn btn-primary\">Read more</a></div></div></div>\n<div class=\"col\"><div class=\"card h-100\"><div class=\"card-body\"><h5 class=\"card-title\">Friendly</h5><p class=\"card-text\">Clear structure that is easy to read and maintain.</p><a href=\"#\" class=\"btn btn-primary\">Read more</a></div></div></div>\n</div>\n</div>",
        css: "",
    },
    Block {
        name: "Bootstrap card",
        category: "Bootstrap",
        html: "<div class=\"card\" style=\"width: 18rem;\">\n<div class=\"card-body\">\n<h5 class=\"card-title\">Card title</h5>\n<p class=\"card-text\">Some supporting text for this card.</p>\n<a href=\"#\" class=\"btn btn-primary\">Go somewhere</a>\n</div>\n</div>",
        css: "",
    },
    Block {
        name: "Bootstrap grid",
        category: "Bootstrap",
        html: "<div class=\"container\">\n<div class=\"row\">\n<div class=\"col-md-4\"><p>Column one</p></div>\n<div class=\"col-md-4\"><p>Column two</p></div>\n<div class=\"col-md-4\"><p>Column three</p></div>\n</div>\n</div>",
        css: "",
    },
    Block {
        name: "Bootstrap buttons",
        category: "Bootstrap",
        html: "<div class=\"d-flex flex-wrap gap-2\">\n<button type=\"button\" class=\"btn btn-primary\">Primary</button>\n<button type=\"button\" class=\"btn btn-secondary\">Secondary</button>\n<button type=\"button\" class=\"btn btn-success\">Success</button>\n<button type=\"button\" class=\"btn btn-outline-primary\">Outline</button>\n</div>",
        css: "",
    },
    Block {
        name: "Bootstrap alert",
        category: "Bootstrap",
        html: "<div class=\"alert alert-primary\" role=\"alert\">A simple primary alert – check it out!</div>",
        css: "",
    },
    Block {
        name: "Bootstrap form",
        category: "Bootstrap",
        html: "<form class=\"container py-4\" style=\"max-width: 480px;\">\n<div class=\"mb-3\"><label for=\"email\" class=\"form-label\">Email address</label><input type=\"email\" class=\"form-control\" id=\"email\" placeholder=\"name@example.com\"></div>\n<div class=\"mb-3\"><label for=\"message\" class=\"form-label\">Message</label><textarea class=\"form-control\" id=\"message\" rows=\"3\"></textarea></div>\n<div class=\"mb-3 form-check\"><input type=\"checkbox\" class=\"form-check-input\" id=\"agree\"><label class=\"form-check-label\" for=\"agree\">Keep me updated</label></div>\n<button type=\"submit\" class=\"btn btn-primary\">Send</button>\n</form>",
        css: "",
    },
    Block {
        name: "Bootstrap table",
        category: "Bootstrap",
        html: "<table class=\"table table-striped\">\n<thead><tr><th scope=\"col\">#</th><th scope=\"col\">Name</th><th scope=\"col\">Role</th></tr></thead>\n<tbody>\n<tr><th scope=\"row\">1</th><td>Ada</td><td>Engineer</td></tr>\n<tr><th scope=\"row\">2</th><td>Grace</td><td>Admiral</td></tr>\n<tr><th scope=\"row\">3</th><td>Linus</td><td>Maintainer</td></tr>\n</tbody>\n</table>",
        css: "",
    },
    Block {
        name: "Bootstrap footer",
        category: "Bootstrap",
        html: "<footer class=\"py-4 bg-dark text-white-50\">\n<div class=\"container d-flex flex-wrap justify-content-between align-items-center\">\n<p class=\"mb-0\">&copy; 2026 Your Company</p>\n<ul class=\"nav\"><li class=\"nav-item\"><a href=\"#\" class=\"nav-link px-2 text-white-50\">Privacy</a></li><li class=\"nav-item\"><a href=\"#\" class=\"nav-link px-2 text-white-50\">Terms</a></li></ul>\n</div>\n</footer>",
        css: "",
    },
    // Tailwind CSS
    Block {
        name: "Tailwind navbar",
        category: "Tailwind",
        html: "<nav class=\"flex items-center justify-between px-8 py-4 bg-slate-900 text-white\">\n<a href=\"#\" class=\"text-xl font-bold\">Brand</a>\n<div class=\"flex gap-6 text-slate-300\">\n<a href=\"#\" class=\"hover:text-white\">Home</a>\n<a href=\"#\" class=\"hover:text-white\">Features</a>\n<a href=\"#\" class=\"hover:text-white\">Pricing</a>\n<a href=\"#\" class=\"hover:text-white\">Contact</a>\n</div>\n</nav>",
        css: "",
    },
    Block {
        name: "Tailwind hero",
        category: "Tailwind",
        html: "<section class=\"bg-gradient-to-br from-indigo-600 to-violet-600 px-8 py-24 text-center text-white\">\n<h1 class=\"mb-4 text-5xl font-extrabold tracking-tight\">Build something great</h1>\n<p class=\"mx-auto mb-8 max-w-2xl text-xl text-indigo-100\">A short sentence that explains what this page is about and why it matters.</p>\n<a href=\"#\" class=\"inline-block rounded-lg bg-white px-6 py-3 font-semibold text-indigo-700 shadow hover:bg-indigo-50\">Get started</a>\n</section>",
        css: "",
    },
    Block {
        name: "Tailwind features",
        category: "Tailwind",
        html: "<section class=\"mx-auto grid max-w-6xl gap-6 px-8 py-16 md:grid-cols-3\">\n<div class=\"rounded-xl border border-slate-200 bg-white p-6 shadow-sm\"><h3 class=\"mb-2 text-lg font-semibold\">Fast</h3><p class=\"text-slate-600\">Everything is designed to load quickly and feel responsive.</p></div>\n<div class=\"rounded-xl border border-slate-200 bg-white p-6 shadow-sm\"><h3 class=\"mb-2 text-lg font-semibold\">Flexible</h3><p class=\"text-slate-600\">Rearrange, restyle and extend each part as you like.</p></div>\n<div class=\"rounded-xl border border-slate-200 bg-white p-6 shadow-sm\"><h3 class=\"mb-2 text-lg font-semibold\">Friendly</h3><p class=\"text-slate-600\">Clear structure that is easy to read and maintain.</p></div>\n</section>",
        css: "",
    },
    Block {
        name: "Tailwind card",
        category: "Tailwind",
        html: "<div class=\"max-w-sm rounded-xl border border-slate-200 bg-white p-6 shadow-md\">\n<h3 class=\"mb-2 text-lg font-semibold text-slate-900\">Card title</h3>\n<p class=\"mb-4 text-slate-600\">Some supporting text for this card.</p>\n<a href=\"#\" class=\"font-medium text-indigo-600 hover:underline\">Read more →</a>\n</div>",
        css: "",
    },
    Block {
        name: "Tailwind button",
        category: "Tailwind",
        html: "<a href=\"#\" class=\"inline-block rounded-lg bg-indigo-600 px-5 py-2.5 font-semibold text-white shadow hover:bg-indigo-500\">Button</a>",
        css: "",
    },
    Block {
        name: "Tailwind alert",
        category: "Tailwind",
        html: "<div class=\"rounded-lg border border-amber-300 bg-amber-50 px-4 py-3 text-amber-800\" role=\"alert\"><strong class=\"font-semibold\">Heads up!</strong> Something needs your attention.</div>",
        css: "",
    },
    Block {
        name: "Tailwind form",
        category: "Tailwind",
        html: "<form class=\"mx-auto flex max-w-md flex-col gap-4 p-6\">\n<label class=\"flex flex-col gap-1 text-sm font-medium text-slate-700\">Email<input type=\"email\" class=\"rounded-md border border-slate-300 px-3 py-2\" placeholder=\"you@example.com\"></label>\n<label class=\"flex flex-col gap-1 text-sm font-medium text-slate-700\">Message<textarea class=\"rounded-md border border-slate-300 px-3 py-2\" rows=\"3\"></textarea></label>\n<button type=\"submit\" class=\"rounded-lg bg-indigo-600 px-5 py-2.5 font-semibold text-white hover:bg-indigo-500\">Send</button>\n</form>",
        css: "",
    },
    Block {
        name: "Tailwind footer",
        category: "Tailwind",
        html: "<footer class=\"bg-slate-900 px-8 py-8 text-center text-sm text-slate-400\">\n<p>&copy; 2026 Your Company. All rights reserved.</p>\n</footer>",
        css: "",
    },
    // Cyberpunk (colours come from the style preset variables, with neon fallbacks)
    Block {
        name: "Neon hero",
        category: "Cyberpunk",
        html: "<section class=\"cy-hero\">\n<p class=\"cy-kicker\">// system online · sector 7</p>\n<h1 class=\"cy-glitch\" data-text=\"NEON//SIGNAL\">NEON//SIGNAL</h1>\n<p class=\"cy-lead\">Chrome, code and rain on the streets. Jack in and see what the city is broadcasting tonight.</p>\n<p><a href=\"#\" class=\"cy-btn\">Jack in</a> <a href=\"#\" class=\"cy-btn cy-btn-alt\">Read the logs</a></p>\n</section>",
        css: wc_cy_hero_css!(),
    },
    Block { name: "Status bar nav", category: "Cyberpunk", html: "<header class=\"cy-nav\">\n<a href=\"#\" class=\"cy-logo\">N//S</a>\n<nav><a href=\"#\">Home</a><a href=\"#\">Logs</a><a href=\"#\">Gear</a><a href=\"#\">Contact</a></nav>\n<span class=\"cy-status\">● ONLINE</span>\n</header>", css: wc_cy_nav_css!() },
    Block { name: "Glitch heading", category: "Cyberpunk", html: "<h1 class=\"cy-glitch\" data-text=\"SYSTEM FAILURE\">SYSTEM FAILURE</h1>", css: wc_cy_glitch_css!() },
    Block { name: "Glitch heading (flicker)", category: "Cyberpunk", html: "<h1 class=\"cy-glitch-flash\" data-text=\"SIGNAL LOST\">SIGNAL LOST</h1>", css: wc_cy_glitch_flash_css!() },
    Block { name: "Neon buttons", category: "Cyberpunk", html: "<p><a href=\"#\" class=\"cy-btn\">Connect</a> <a href=\"#\" class=\"cy-btn cy-btn-alt\">Override</a></p>", css: wc_cy_btn_css!() },
    Block {
        name: "Terminal window",
        category: "Cyberpunk",
        html: "<div class=\"cy-term\">\n<div class=\"cy-term-bar\"><span></span><span></span><span></span><b>root@grid:~</b></div>\n<pre class=\"cy-term-body\">&gt; connect --node sector7\n[ OK ] handshake complete\n[ OK ] 3 new transmissions\n&gt; cat manifesto.txt<span class=\"cy-cursor\">_</span></pre>\n</div>",
        css: wc_cy_term_css!(),
    },
    Block {
        name: "HUD panel",
        category: "Cyberpunk",
        html: "<div class=\"cy-hud\">\n<div class=\"cy-hud-head\"><span>STATUS</span><span>v4.1</span></div>\n<div class=\"cy-meter\"><span>Signal</span><div class=\"cy-bar\"><i style=\"width: 82%\"></i></div></div>\n<div class=\"cy-meter\"><span>Firewall</span><div class=\"cy-bar\"><i style=\"width: 64%\"></i></div></div>\n<div class=\"cy-meter\"><span>Heat</span><div class=\"cy-bar cy-bar-alt\"><i style=\"width: 37%\"></i></div></div>\n</div>",
        css: wc_cy_hud_css!(),
    },
    Block {
        name: "Data cards",
        category: "Cyberpunk",
        html: "<div class=\"cy-cards\">\n<article class=\"cy-card\"><span class=\"cy-card-no\">01</span><h3>Netrunning</h3><p>Slip through the grid without leaving a trace.</p></article>\n<article class=\"cy-card\"><span class=\"cy-card-no\">02</span><h3>Chrome</h3><p>Upgrades, implants and gear from the night market.</p></article>\n<article class=\"cy-card\"><span class=\"cy-card-no\">03</span><h3>Street intel</h3><p>Rumours, leaks and maps nobody else has.</p></article>\n</div>",
        css: wc_cy_cards_css!(),
    },
    Block { name: "News ticker", category: "Cyberpunk", html: "<div class=\"cy-ticker\"><span class=\"cy-ticker-track\">+++ grid outage in sector 4 +++ new chrome shipment at the docks +++ curfew lifted at 03:00 +++ stay off the main channels +++</span></div>", css: wc_cy_ticker_css!() },
    Block { name: "Neon divider", category: "Cyberpunk", html: "<div class=\"cy-divider\"><i></i><span>// END OF TRANSMISSION //</span><i></i></div>", css: wc_cy_divider_css!() },
    Block { name: "Data panel", category: "Cyberpunk", html: "<section class=\"cy-panel\">\n<h2>Mission brief</h2>\n<p>Write your story here. Short sentences, hard edges, a little mystery.</p>\n</section>", css: wc_cy_panel_css!() },
    // Retro web
    Block {
        name: "88×31 button wall",
        category: "Retro",
        html: "<div class=\"rt-buttons\">\n<a class=\"rt-b88 rt-b88-classic\" href=\"#\" title=\"My site\">MY SITE</a>\n<a class=\"rt-b88 rt-b88-neon\" href=\"#\" title=\"Neon zone\">NEON ZONE</a>\n<a class=\"rt-b88 rt-b88-night\" href=\"#\" title=\"Night owls\">NIGHT OWLS</a>\n<a class=\"rt-b88 rt-b88-candy\" href=\"#\" title=\"Pixel pals\">PIXEL PALS</a>\n</div>",
        css: wc_buttons_css!(),
    },
    Block {
        name: "88×31 button list",
        category: "Retro",
        html: "<ul class=\"rt-buttons rt-buttons-list\">\n<li><a class=\"rt-b88 rt-b88-night\" href=\"#\" title=\"Night owls\">NIGHT OWLS</a> <a class=\"rt-b88-name\" href=\"#\">Night owls</a> <span class=\"rt-b88-note\">pixel art and late-night links</span></li>\n<li><a class=\"rt-b88 rt-b88-candy\" href=\"#\" title=\"Pixel pals\">PIXEL PALS</a> <a class=\"rt-b88-name\" href=\"#\">Pixel pals</a> <span class=\"rt-b88-note\">a webring for tiny sites</span></li>\n</ul>",
        css: wc_buttons_css!(),
    },
    Block { name: "Scrolling text", category: "Retro", html: "<div class=\"rt-marquee\"><span>*** Welcome to my corner of the web! Sign the guestbook before you leave! ***</span></div>", css: wc_rt_marquee_css!() },
    Block { name: "Under construction", category: "Retro", html: "<div class=\"rt-construction\"><div><strong>UNDER CONSTRUCTION</strong><p>This page is still being built. Check back soon!</p></div></div>", css: wc_rt_construction_css!() },
    Block { name: "Hit counter", category: "Retro", html: "<p class=\"rt-counter\">You are visitor <span class=\"rt-digits\">0013370</span></p>", css: wc_rt_counter_css!() },
    Block { name: "Webring", category: "Retro", html: "<nav class=\"rt-webring\">\n<p><strong>This site is part of the Pixel Pals webring</strong></p>\n<p><a href=\"#\">&laquo; Previous</a> | <a href=\"#\">Random</a> | <a href=\"#\">List</a> | <a href=\"#\">Next &raquo;</a></p>\n</nav>", css: wc_rt_webring_css!() },
    Block {
        name: "Guestbook",
        category: "Retro",
        html: "<section class=\"rt-guestbook\">\n<h2>Sign my guestbook!</h2>\n<form class=\"rt-gb-form\" action=\"#\" method=\"post\">\n<label>Name <input type=\"text\" name=\"name\"></label>\n<label>Homepage <input type=\"url\" name=\"url\" placeholder=\"https://\"></label>\n<label>Message <textarea name=\"message\" rows=\"3\"></textarea></label>\n<button type=\"submit\">Sign it!</button>\n</form>\n<div class=\"rt-gb-entry\"><p class=\"rt-gb-meta\"><b>Pixelfan</b> wrote:</p><p>Cool site!! Love the buttons. Link back to mine?</p></div>\n<div class=\"rt-gb-entry\"><p class=\"rt-gb-meta\"><b>WebWanderer</b> wrote:</p><p>Found you through the webring. Bookmarked!</p></div>\n</section>",
        css: wc_rt_guestbook_css!(),
    },
    Block { name: "Retro window", category: "Retro", html: "<div class=\"rt-window\">\n<div class=\"rt-window-title\"><span>welcome.txt</span><span class=\"rt-window-btns\"><b>_</b><b>□</b><b>×</b></span></div>\n<div class=\"rt-window-body\"><p>Hi! Welcome to my home page. Make yourself at home and have a look around.</p></div>\n</div>", css: wc_rt_window_css!() },
    Block { name: "Blinkies", category: "Retro", html: "<div class=\"rt-blinkies\"><span class=\"rt-blinkie\">I ♥ the old web</span><span class=\"rt-blinkie rt-blinkie-alt\">powered by coffee</span><span class=\"rt-blinkie\">best viewed at 800×600</span></div>", css: wc_rt_blinkies_css!() },
    Block {
        name: "Sidebar layout",
        category: "Retro",
        html: "<div class=\"rt-layout\">\n<aside class=\"rt-sidebar\">\n<h3>Navigate</h3>\n<ul><li><a href=\"#\">Home</a></li><li><a href=\"#\">About me</a></li><li><a href=\"#\">My links</a></li><li><a href=\"#\">Guestbook</a></li></ul>\n</aside>\n<main class=\"rt-main\"><h2>Welcome!</h2><p>Put your content here.</p></main>\n</div>",
        css: wc_rt_layout_css!(),
    },
    Block { name: "What's new", category: "Retro", html: "<section class=\"rt-news\"><h3>What's new?</h3><ul>\n<li><b>12/09</b> Added new buttons to my links page!</li>\n<li><b>11/27</b> New background. Do you like it?</li>\n<li><b>11/02</b> Fixed the guestbook (again).</li>\n</ul></section>", css: wc_rt_news_css!() },
    Block {
        name: "Link to me",
        category: "Retro",
        html: "<div class=\"rt-linkme\">\n<p>Link to me! Copy this code:</p>\n<div class=\"rt-buttons\"><a class=\"rt-b88 rt-b88-neon\" href=\"#\" title=\"My site\">MY SITE</a></div>\n<textarea readonly>&lt;a href=\"https://example.com/\"&gt;&lt;img src=\"https://example.com/img/button.gif\" width=\"88\" height=\"31\" alt=\"My site\"&gt;&lt;/a&gt;</textarea>\n</div>",
        css: concat!(wc_rt_linkme_css!(), wc_buttons_css!()),
    },
    Block { name: "Retro footer", category: "Retro", html: "<footer class=\"rt-footer\"><p>Best viewed in 800×600 with any browser · Made with a text editor and love</p><p>&copy; Your name · <a href=\"mailto:you@example.com\">E-mail me!</a></p></footer>", css: wc_rt_footer_css!() },
];

pub struct Template {
    pub name: &'static str,
    pub description: &'static str,
    pub html: &'static str,
}

pub const TEMPLATES: &[Template] = &[
    Template {
        name: "Blank page",
        description: "An empty HTML5 page with a style element.",
        html: r##"<!DOCTYPE html>
<html lang="en">
<head>
  <meta charset="utf-8">
  <meta name="viewport" content="width=device-width, initial-scale=1">
  <title>New page</title>
  <style>
    body {
      margin: 0;
      font-family: system-ui, sans-serif;
      color: #222;
    }
  </style>
</head>
<body>
</body>
</html>
"##,
    },
    Template {
        name: "Landing page",
        description: "Navigation, hero, feature cards, call to action and footer.",
        html: r##"<!DOCTYPE html>
<html lang="en">
<head>
  <meta charset="utf-8">
  <meta name="viewport" content="width=device-width, initial-scale=1">
  <title>Landing page</title>
  <style>
    :root {
      --accent: #3b5bdb;
      --dark: #1f2430;
    }
    body {
      margin: 0;
      font-family: system-ui, sans-serif;
      color: #222;
      line-height: 1.5;
    }
    .navbar {
      display: flex;
      align-items: center;
      justify-content: space-between;
      padding: 16px 32px;
      background-color: var(--dark);
    }
    .navbar a {
      color: #e9ecf2;
      text-decoration: none;
    }
    .navbar .brand {
      font-size: 20px;
      font-weight: 700;
    }
    .nav-links {
      display: flex;
      gap: 24px;
    }
    .hero {
      padding: 96px 32px;
      text-align: center;
      background: linear-gradient(135deg, #3b5bdb, #7048e8);
      color: #ffffff;
    }
    .hero h1 {
      font-size: 48px;
      margin: 0 0 16px;
      line-height: 1.1;
    }
    .hero p {
      font-size: 20px;
      margin: 0 auto 32px;
      max-width: 640px;
    }
    .btn {
      display: inline-block;
      padding: 12px 24px;
      background-color: var(--accent);
      color: #ffffff;
      border-radius: 6px;
      text-decoration: none;
      font-weight: 600;
    }
    .hero .btn {
      background-color: #ffffff;
      color: var(--accent);
    }
    .features {
      display: flex;
      flex-wrap: wrap;
      gap: 24px;
      padding: 64px 32px;
      max-width: 1100px;
      margin: 0 auto;
    }
    .card {
      flex: 1;
      min-width: 220px;
      padding: 24px;
      border: 1px solid #e3e6ee;
      border-radius: 10px;
      background-color: #ffffff;
      box-shadow: 0 4px 14px rgba(0, 0, 0, 0.06);
    }
    .card h3 {
      margin-top: 0;
    }
    .cta {
      padding: 64px 32px;
      text-align: center;
      background-color: #f1f3f9;
    }
    .site-footer {
      padding: 32px;
      text-align: center;
      background-color: var(--dark);
      color: #aab1c2;
    }
    @media (max-width: 600px) {
      .hero h1 {
        font-size: 32px;
      }
      .nav-links {
        display: none;
      }
    }
  </style>
</head>
<body>
  <nav class="navbar">
    <a href="#" class="brand">Lumen</a>
    <div class="nav-links"><a href="#">Home</a><a href="#">Features</a><a href="#">Pricing</a><a href="#">Contact</a></div>
  </nav>
  <section class="hero">
    <h1>Design pages visually</h1>
    <p>Lumen helps small teams publish clear, fast websites without fighting their tools.</p>
    <a href="#" class="btn">Get started</a>
  </section>
  <section class="features">
    <div class="card">
      <h3>Fast</h3>
      <p>Everything is designed to load quickly and feel responsive.</p>
    </div>
    <div class="card">
      <h3>Flexible</h3>
      <p>Rearrange, restyle and extend each part as you like.</p>
    </div>
    <div class="card">
      <h3>Friendly</h3>
      <p>Clear structure that is easy to read and maintain.</p>
    </div>
  </section>
  <section class="cta">
    <h2>Ready to begin?</h2>
    <p>Join today and start creating in minutes.</p>
    <a href="#" class="btn">Sign up</a>
  </section>
  <footer class="site-footer">
    <p>&copy; 2026 Lumen. All rights reserved.</p>
  </footer>
</body>
</html>
"##,
    },
    Template {
        name: "Article",
        description: "A readable blog post layout.",
        html: r##"<!DOCTYPE html>
<html lang="en">
<head>
  <meta charset="utf-8">
  <meta name="viewport" content="width=device-width, initial-scale=1">
  <title>Article</title>
  <style>
    body {
      margin: 0;
      font-family: Georgia, serif;
      color: #2b2b2b;
      background-color: #fbfaf7;
      line-height: 1.7;
    }
    header {
      padding: 24px 32px;
      border-bottom: 1px solid #e6e2d8;
      font-family: system-ui, sans-serif;
    }
    article {
      max-width: 680px;
      margin: 0 auto;
      padding: 48px 24px;
    }
    article h1 {
      font-size: 40px;
      line-height: 1.2;
      margin-bottom: 8px;
    }
    .meta {
      color: #8a8577;
      font-family: system-ui, sans-serif;
      font-size: 14px;
    }
    blockquote {
      margin: 32px 0;
      padding-left: 20px;
      border-left: 4px solid #c9a227;
      font-style: italic;
      color: #555;
    }
  </style>
</head>
<body>
  <header><strong>The Notebook</strong></header>
  <article>
    <h1>Notes on making things by hand</h1>
    <p class="meta">December 2026 &middot; 4 min read</p>
    <p>There is a particular kind of attention that only appears when you build something slowly. Each decision becomes visible, and each mistake teaches you a little more about the material.</p>
    <h2>Start small</h2>
    <p>Pick a project you can finish in an afternoon. Finishing matters more than ambition at the beginning.</p>
    <blockquote>The work gets better when you stop waiting for it to be perfect.</blockquote>
    <h2>Keep notes</h2>
    <p>Write down what worked and what did not. Future you will be grateful.</p>
    <ul>
      <li>Measure twice</li>
      <li>Label everything</li>
      <li>Clean up as you go</li>
    </ul>
  </article>
</body>
</html>
"##,
    },
    Template {
        name: "Portfolio",
        description: "A personal portfolio with a project grid.",
        html: r##"<!DOCTYPE html>
<html lang="en">
<head>
  <meta charset="utf-8">
  <meta name="viewport" content="width=device-width, initial-scale=1">
  <title>Portfolio</title>
  <style>
    body {
      margin: 0;
      font-family: system-ui, sans-serif;
      background-color: #111318;
      color: #e8e8ea;
    }
    .intro {
      padding: 80px 32px 40px;
      max-width: 1000px;
      margin: 0 auto;
    }
    .intro h1 {
      font-size: 44px;
      margin: 0 0 12px;
    }
    .intro p {
      color: #9aa0ad;
      font-size: 18px;
      max-width: 560px;
    }
    .projects {
      display: grid;
      grid-template-columns: repeat(3, 1fr);
      gap: 20px;
      padding: 0 32px 80px;
      max-width: 1000px;
      margin: 0 auto;
    }
    .project {
      padding: 20px;
      border-radius: 12px;
      background-color: #1b1e26;
      border: 1px solid #2a2e39;
    }
    .project .thumb {
      height: 120px;
      border-radius: 8px;
      margin-bottom: 14px;
      background: linear-gradient(135deg, #f59f00, #e8590c);
    }
    .project h3 {
      margin: 0 0 6px;
    }
    .project p {
      margin: 0;
      color: #9aa0ad;
    }
    @media (max-width: 768px) {
      .projects {
        grid-template-columns: 1fr;
      }
    }
  </style>
</head>
<body>
  <section class="intro">
    <h1>Hi, I'm Sam.</h1>
    <p>I design and build friendly interfaces for the web. Here are a few things I worked on recently.</p>
  </section>
  <section class="projects">
    <div class="project"><div class="thumb"></div><h3>Weather board</h3><p>A calm dashboard for daily forecasts.</p></div>
    <div class="project"><div class="thumb"></div><h3>Recipe box</h3><p>Save and share family recipes.</p></div>
    <div class="project"><div class="thumb"></div><h3>Trail map</h3><p>Offline maps for weekend hikes.</p></div>
  </section>
</body>
</html>
"##,
    },
    Template {
        name: "Bootstrap starter",
        description: "Bootstrap 5 from the CDN: navbar, hero, cards and footer.",
        html: r##"<!DOCTYPE html>
<html lang="en">
<head>
  <meta charset="utf-8">
  <meta name="viewport" content="width=device-width, initial-scale=1">
  <title>Bootstrap page</title>
  <link rel="stylesheet" href="https://cdn.jsdelivr.net/npm/bootstrap@5.3.9/dist/css/bootstrap.min.css">
  <style>
  </style>
</head>
<body>
  <nav class="navbar navbar-expand-lg bg-body-tertiary">
    <div class="container">
      <a class="navbar-brand" href="#">Brand</a>
      <button class="navbar-toggler" type="button" data-bs-toggle="collapse" data-bs-target="#mainNav"><span class="navbar-toggler-icon"></span></button>
      <div class="collapse navbar-collapse" id="mainNav">
        <ul class="navbar-nav ms-auto">
          <li class="nav-item"><a class="nav-link active" href="#">Home</a></li>
          <li class="nav-item"><a class="nav-link" href="#">Features</a></li>
          <li class="nav-item"><a class="nav-link" href="#">Contact</a></li>
        </ul>
      </div>
    </div>
  </nav>
  <section class="py-5 text-center">
    <div class="container py-5">
      <h1 class="display-4 fw-bold">Build something great</h1>
      <p class="lead mb-4">A short sentence that explains what this page is about and why it matters.</p>
      <a href="#" class="btn btn-primary btn-lg me-2">Get started</a>
      <a href="#" class="btn btn-outline-secondary btn-lg">Learn more</a>
    </div>
  </section>
  <div class="container pb-5">
    <div class="row row-cols-1 row-cols-md-3 g-4">
      <div class="col"><div class="card h-100"><div class="card-body"><h5 class="card-title">Fast</h5><p class="card-text">Everything is designed to load quickly and feel responsive.</p></div></div></div>
      <div class="col"><div class="card h-100"><div class="card-body"><h5 class="card-title">Flexible</h5><p class="card-text">Rearrange, restyle and extend each part as you like.</p></div></div></div>
      <div class="col"><div class="card h-100"><div class="card-body"><h5 class="card-title">Friendly</h5><p class="card-text">Clear structure that is easy to read and maintain.</p></div></div></div>
    </div>
  </div>
  <footer class="py-4 bg-dark text-white-50">
    <div class="container"><p class="mb-0">&copy; 2026 Your Company</p></div>
  </footer>
  <script src="https://cdn.jsdelivr.net/npm/bootstrap@5.3.9/dist/js/bootstrap.bundle.min.js"></script>
</body>
</html>
"##,
    },
    Template {
        name: "Tailwind starter",
        description: "Tailwind CSS (Play CDN): navbar, gradient hero, feature grid and footer.",
        html: r##"<!DOCTYPE html>
<html lang="en">
<head>
  <meta charset="utf-8">
  <meta name="viewport" content="width=device-width, initial-scale=1">
  <title>Tailwind page</title>
  <script src="https://cdn.jsdelivr.net/npm/@tailwindcss/browser@4"></script>
</head>
<body class="bg-slate-50 font-sans text-slate-900">
  <nav class="flex items-center justify-between px-8 py-4 bg-slate-900 text-white">
    <a href="#" class="text-xl font-bold">Brand</a>
    <div class="flex gap-6 text-slate-300">
      <a href="#" class="hover:text-white">Home</a>
      <a href="#" class="hover:text-white">Features</a>
      <a href="#" class="hover:text-white">Contact</a>
    </div>
  </nav>
  <section class="bg-gradient-to-br from-indigo-600 to-violet-600 px-8 py-24 text-center text-white">
    <h1 class="mb-4 text-5xl font-extrabold tracking-tight">Build something great</h1>
    <p class="mx-auto mb-8 max-w-2xl text-xl text-indigo-100">A short sentence that explains what this page is about and why it matters.</p>
    <a href="#" class="inline-block rounded-lg bg-white px-6 py-3 font-semibold text-indigo-700 shadow hover:bg-indigo-50">Get started</a>
  </section>
  <section class="mx-auto grid max-w-6xl gap-6 px-8 py-16 md:grid-cols-3">
    <div class="rounded-xl border border-slate-200 bg-white p-6 shadow-sm"><h3 class="mb-2 text-lg font-semibold">Fast</h3><p class="text-slate-600">Everything is designed to load quickly and feel responsive.</p></div>
    <div class="rounded-xl border border-slate-200 bg-white p-6 shadow-sm"><h3 class="mb-2 text-lg font-semibold">Flexible</h3><p class="text-slate-600">Rearrange, restyle and extend each part as you like.</p></div>
    <div class="rounded-xl border border-slate-200 bg-white p-6 shadow-sm"><h3 class="mb-2 text-lg font-semibold">Friendly</h3><p class="text-slate-600">Clear structure that is easy to read and maintain.</p></div>
  </section>
  <footer class="bg-slate-900 px-8 py-8 text-center text-sm text-slate-400">
    <p>&copy; 2026 Your Company. All rights reserved.</p>
  </footer>
</body>
</html>
"##,
    },
    Template {
        name: "Cyberpunk",
        description: "Neon on black: status bar, glitch hero, ticker, cards, terminal and HUD (Neon Night preset).",
        html: concat!(
            r##"<!DOCTYPE html>
<html lang="en">
<head>
  <meta charset="utf-8">
  <meta name="viewport" content="width=device-width, initial-scale=1">
  <title>NEON//SIGNAL</title>
  <link rel="stylesheet" id="wc-preset-fonts" href="https://fonts.googleapis.com/css2?family=Orbitron:wght@500;800&amp;family=Share+Tech+Mono&amp;display=swap">
  <style>
"##,
            wc_neon_night_vars!(),
            "\n",
            wc_cyber_base!(),
            wc_cy_page_css!(),
            wc_cy_nav_css!(),
            wc_cy_hero_css!(),
            wc_cy_ticker_css!(),
            wc_cy_cards_css!(),
            wc_cy_term_css!(),
            wc_cy_hud_css!(),
            wc_cy_divider_css!(),
            r##"  </style>
</head>
<body>
  <header class="cy-nav">
    <a href="#" class="cy-logo">N//S</a>
    <nav><a href="#">Home</a><a href="#">Logs</a><a href="#">Gear</a><a href="#">Contact</a></nav>
    <span class="cy-status">● ONLINE</span>
  </header>
  <section class="cy-hero">
    <p class="cy-kicker">// system online · sector 7</p>
    <h1 class="cy-glitch" data-text="NEON//SIGNAL">NEON//SIGNAL</h1>
    <p class="cy-lead">Chrome, code and rain on the streets. Jack in and see what the city is broadcasting tonight.</p>
    <p><a href="#" class="cy-btn">Jack in</a> <a href="#" class="cy-btn cy-btn-alt">Read the logs</a></p>
  </section>
  <div class="cy-ticker"><span class="cy-ticker-track">+++ grid outage in sector 4 +++ new chrome shipment at the docks +++ curfew lifted at 03:00 +++ stay off the main channels +++</span></div>
  <main class="cy-wrap">
    <div class="cy-cards">
      <article class="cy-card"><span class="cy-card-no">01</span><h3>Netrunning</h3><p>Slip through the grid without leaving a trace.</p></article>
      <article class="cy-card"><span class="cy-card-no">02</span><h3>Chrome</h3><p>Upgrades, implants and gear from the night market.</p></article>
      <article class="cy-card"><span class="cy-card-no">03</span><h3>Street intel</h3><p>Rumours, leaks and maps nobody else has.</p></article>
    </div>
    <div class="cy-divider"><i></i><span>// INCOMING //</span><i></i></div>
    <div class="cy-split">
      <div class="cy-term">
        <div class="cy-term-bar"><span></span><span></span><span></span><b>root@grid:~</b></div>
        <pre class="cy-term-body">&gt; connect --node sector7
[ OK ] handshake complete
[ OK ] 3 new transmissions
&gt; cat manifesto.txt<span class="cy-cursor">_</span></pre>
      </div>
      <div>
        <h2>Who we are</h2>
        <p>A collective of coders, tinkerers and night owls. We build things the city does not want you to see.</p>
        <div class="cy-hud">
          <div class="cy-hud-head"><span>STATUS</span><span>v4.1</span></div>
          <div class="cy-meter"><span>Signal</span><div class="cy-bar"><i style="width: 82%"></i></div></div>
          <div class="cy-meter"><span>Firewall</span><div class="cy-bar"><i style="width: 64%"></i></div></div>
          <div class="cy-meter"><span>Heat</span><div class="cy-bar cy-bar-alt"><i style="width: 37%"></i></div></div>
        </div>
      </div>
    </div>
  </main>
  <footer class="cy-footer">// END OF TRANSMISSION // &copy; YOUR NAME</footer>
</body>
</html>
"##
        ),
    },
    Template {
        name: "Retro homepage",
        description: "A late-90s home page: marquee, sidebar, guestbook link, webring, hit counter and an 88×31 button wall.",
        html: concat!(
            r##"<!DOCTYPE html>
<html lang="en">
<head>
  <meta charset="utf-8">
  <meta name="viewport" content="width=device-width, initial-scale=1">
  <title>My Homepage</title>
  <link rel="stylesheet" id="wc-preset-fonts" href="https://fonts.googleapis.com/css2?family=Comic+Neue:wght@700&amp;display=swap">
  <style>
"##,
            wc_homestead_vars!(),
            "\n",
            wc_retro_base!(),
            ".rt-title {\n  margin: 12px 0;\n  text-align: center;\n}\n",
            wc_rt_marquee_css!(),
            wc_rt_layout_css!(),
            wc_rt_window_css!(),
            wc_rt_news_css!(),
            wc_rt_construction_css!(),
            wc_buttons_css!(),
            wc_rt_linkme_css!(),
            wc_rt_webring_css!(),
            wc_rt_counter_css!(),
            wc_rt_blinkies_css!(),
            wc_rt_footer_css!(),
            r##"  </style>
</head>
<body>
  <h1 class="rt-title">~*~ Welcome to My Homepage ~*~</h1>
  <div class="rt-marquee"><span>*** Thanks for stopping by! Don't forget to sign my guestbook! ***</span></div>
  <div class="rt-layout">
    <aside class="rt-sidebar">
      <h3>Navigate</h3>
      <ul><li><a href="#">Home</a></li><li><a href="#">About me</a></li><li><a href="#">My links</a></li><li><a href="#">Guestbook</a></li></ul>
      <h3>Friends</h3>
      <div class="rt-buttons">
        <a class="rt-b88 rt-b88-night" href="#" title="Night owls">NIGHT OWLS</a>
        <a class="rt-b88 rt-b88-candy" href="#" title="Pixel pals">PIXEL PALS</a>
      </div>
    </aside>
    <main class="rt-main">
      <div class="rt-window">
        <div class="rt-window-title"><span>welcome.txt</span><span class="rt-window-btns"><b>_</b><b>□</b><b>×</b></span></div>
        <div class="rt-window-body"><p>Hi! Welcome to my home page. Here you will find my drawings, my favourite links and a guestbook. Make yourself at home!</p></div>
      </div>
      <section class="rt-news"><h3>What's new?</h3><ul>
        <li><b>12/09</b> Added new buttons to my links page!</li>
        <li><b>11/27</b> New background. Do you like it?</li>
        <li><b>11/02</b> Fixed the guestbook (again).</li>
      </ul></section>
      <div class="rt-construction"><div><strong>UNDER CONSTRUCTION</strong><p>The art gallery is still being built. Check back soon!</p></div></div>
      <h2>Cool sites</h2>
      <div class="rt-buttons">
        <a class="rt-b88 rt-b88-classic" href="#" title="My site">MY SITE</a>
        <a class="rt-b88 rt-b88-neon" href="#" title="Neon zone">NEON ZONE</a>
        <a class="rt-b88 rt-b88-night" href="#" title="Night owls">NIGHT OWLS</a>
        <a class="rt-b88 rt-b88-candy" href="#" title="Pixel pals">PIXEL PALS</a>
      </div>
      <div class="rt-linkme">
        <p>Link to me! Copy this code:</p>
        <textarea readonly>&lt;a href="https://example.com/"&gt;&lt;img src="https://example.com/img/button.gif" width="88" height="31" alt="My site"&gt;&lt;/a&gt;</textarea>
      </div>
    </main>
  </div>
  <nav class="rt-webring">
    <p><strong>This site is part of the Pixel Pals webring</strong></p>
    <p><a href="#">&laquo; Previous</a> | <a href="#">Random</a> | <a href="#">List</a> | <a href="#">Next &raquo;</a></p>
  </nav>
  <p class="rt-counter">You are visitor <span class="rt-digits">0013370</span></p>
  <div class="rt-blinkies" style="justify-content: center"><span class="rt-blinkie">I ♥ the old web</span><span class="rt-blinkie rt-blinkie-alt">powered by coffee</span><span class="rt-blinkie">best viewed at 800×600</span></div>
  <footer class="rt-footer"><p>Best viewed in 800×600 with any browser · Made with a text editor and love</p><p>&copy; Your name · <a href="mailto:you@example.com">E-mail me!</a></p></footer>
</body>
</html>
"##
        ),
    },
];
