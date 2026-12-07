//! Built-in building blocks (insertable snippets) and starter page templates.

pub struct Block {
    pub name: &'static str,
    pub category: &'static str,
    pub html: &'static str,
    /// CSS rules that the block relies on; added to the page stylesheet on first insert.
    pub css: &'static str,
}

pub const CATEGORIES: &[&str] = &["Text", "Basic", "Layout", "Forms", "Media", "Sections"];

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
];
