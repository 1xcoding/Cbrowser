use crate::storage::SearchEngine;

pub fn init_js() -> String {
    format!("{}\n{}", KEYDOWN_JS, FIND_JS)
}

pub fn new_tab_html(dark: bool, engine: SearchEngine) -> String {
    let scheme = if dark { "dark" } else { "light" };
    let tiles: [(&str, &str); 6] = [
        ("Яндекс", "https://ya.ru"),
        ("Википедия", "https://ru.wikipedia.org"),
        ("GitHub", "https://github.com"),
        ("Ozon", "https://www.ozon.ru"),
        ("Авито", "https://www.avito.ru"),
        ("Кинопоиск", "https://www.kinopoisk.ru"),
    ];
    let tiles_html: String = tiles
        .iter()
        .map(|(name, url)| {
            let letter = name.chars().next().unwrap_or('?');
            format!(
                "<a class=\"tile\" href=\"{url}\"><span class=\"letter\">{letter}</span><span class=\"name\">{name}</span></a>"
            )
        })
        .collect();
    let placeholder = format!("Поиск в {} или адрес сайта", engine.label());
    format!(
        r#"<!doctype html>
<html lang="ru" data-theme="{scheme}">
<head>
<meta charset="utf-8">
<meta name="viewport" content="width=device-width, initial-scale=1">
<title>Новая вкладка</title>
<style>
  :root {{
    color-scheme: {scheme};
    --bg: #f3f5f8; --fg: #1c2430; --muted: #6b7685; --card: #ffffff;
    --accent: #2f6fed; --accent-2: #1f59c9; --border: #e2e7ee; --shadow: 0 10px 30px rgba(20,40,80,.08);
  }}
  html[data-theme="dark"] {{
    --bg: #11151b; --fg: #e8ecf2; --muted: #93a0b1; --card: #1a2029;
    --accent: #5b8dff; --accent-2: #4377f0; --border: #2a323d; --shadow: 0 10px 30px rgba(0,0,0,.35);
  }}
  * {{ box-sizing: border-box; }}
  html, body {{ height: 100%; margin: 0; }}
  body {{
    background: radial-gradient(1200px 600px at 50% -10%, color-mix(in srgb, var(--accent) 12%, var(--bg)), var(--bg) 70%);
    color: var(--fg);
    font-family: "Segoe UI", system-ui, -apple-system, Roboto, Arial, sans-serif;
    display: flex; flex-direction: column;
  }}
  main {{ flex: 1; display: flex; flex-direction: column; align-items: center; justify-content: center; padding: 24px; }}
  .logo {{ font-size: 44px; font-weight: 700; letter-spacing: -1px; margin-bottom: 28px; user-select: none; }}
  .logo span {{ color: var(--accent); }}
  .logo small {{ display: block; text-align: center; font-size: 13px; font-weight: 400; letter-spacing: 0; color: var(--muted); margin-top: 4px; }}
  form {{ width: 100%; max-width: 620px; display: flex; gap: 10px; }}
  input[type=text] {{
    flex: 1; height: 52px; padding: 0 20px; font-size: 17px; color: var(--fg);
    background: var(--card); border: 1px solid var(--border); border-radius: 14px; outline: none;
    box-shadow: var(--shadow); transition: border-color .15s, box-shadow .15s;
  }}
  input[type=text]:focus {{ border-color: var(--accent); box-shadow: 0 0 0 4px color-mix(in srgb, var(--accent) 18%, transparent), var(--shadow); }}
  button {{
    height: 52px; padding: 0 24px; font-size: 16px; font-weight: 600; cursor: pointer;
    color: #fff; background: var(--accent); border: none; border-radius: 14px;
    box-shadow: var(--shadow); transition: background .15s;
  }}
  button:hover {{ background: var(--accent-2); }}
  .tiles {{ margin-top: 34px; display: grid; grid-template-columns: repeat(6, 96px); gap: 14px; }}
  .tile {{
    display: flex; flex-direction: column; align-items: center; gap: 8px; padding: 14px 6px;
    text-decoration: none; color: var(--fg); background: var(--card); border: 1px solid var(--border);
    border-radius: 16px; box-shadow: var(--shadow); transition: transform .12s, border-color .12s;
  }}
  .tile:hover {{ transform: translateY(-2px); border-color: var(--accent); }}
  .tile .letter {{
    width: 40px; height: 40px; border-radius: 12px; display: flex; align-items: center; justify-content: center;
    font-size: 20px; font-weight: 700; color: #fff;
    background: linear-gradient(135deg, var(--accent), var(--accent-2));
  }}
  .tile .name {{ font-size: 13px; white-space: nowrap; overflow: hidden; text-overflow: ellipsis; max-width: 84px; }}
  footer {{ padding: 16px 24px 22px; text-align: center; font-size: 12.5px; color: var(--muted); line-height: 1.7; }}
  kbd {{
    display: inline-block; padding: 1px 6px; margin: 0 2px; font-family: inherit; font-size: 11.5px;
    background: var(--card); border: 1px solid var(--border); border-bottom-width: 2px; border-radius: 6px; color: var(--fg);
  }}
  @media (max-width: 720px) {{ .tiles {{ grid-template-columns: repeat(3, 96px); }} .logo {{ font-size: 34px; }} }}
</style>
</head>
<body>
  <main>
    <div class="logo">c<span>browser</span><small>браузер на Rust · движок WebView2</small></div>
    <form id="search-form" autocomplete="off">
      <input id="query" type="text" placeholder="{placeholder}" autofocus spellcheck="false">
      <button type="submit">Найти</button>
    </form>
    <div class="tiles">{tiles_html}</div>
  </main>
  <footer>
    <div><kbd>Ctrl</kbd>+<kbd>T</kbd> — новая вкладка · <kbd>Ctrl</kbd>+<kbd>L</kbd> — адресная строка · <kbd>Ctrl</kbd>+<kbd>F</kbd> — поиск на странице · <kbd>Ctrl</kbd>+<kbd>Shift</kbd>+<kbd>T</kbd> — вернуть закрытую вкладку</div>
    <div><kbd>Ctrl</kbd>+<kbd>D</kbd> — в закладки · <kbd>Ctrl</kbd>+<kbd>H</kbd> — история · <kbd>Ctrl</kbd>+<kbd>J</kbd> — загрузки · <kbd>F12</kbd> — инструменты разработчика</div>
  </footer>
  <script>
    (function () {{
      var form = document.getElementById('search-form');
      var input = document.getElementById('query');
      form.addEventListener('submit', function (e) {{
        e.preventDefault();
        var q = input.value.trim();
        if (q) window.ipc.postMessage(JSON.stringify({{ type: 'search', query: q }}));
      }});
    }})();
  </script>
</body>
</html>"#
    )
}

pub const KEYDOWN_JS: &str = r#"
(function () {
  if (window.__cbKeysInstalled) return;
  window.__cbKeysInstalled = true;
  document.addEventListener('keydown', function (e) {
    var ctrl = e.ctrlKey || e.metaKey;
    var alt = e.altKey;
    var shift = e.shiftKey;
    var k = e.key;
    var lower = (k && k.length === 1) ? k.toLowerCase() : k;
    var name = null;
    if (ctrl && !alt) {
      if (lower === 't' && shift) name = 'reopen-tab';
      else if (lower === 'n' && shift) name = 'new-incognito-tab';
      else if (lower === 't') name = 'new-tab';
      else if (lower === 'w') name = 'close-tab';
      else if (lower === 'l') name = 'focus-address';
      else if (lower === 'r' && shift) name = 'hard-reload';
      else if (lower === 'r') name = 'reload';
      else if (lower === 'd') name = 'bookmark';
      else if (lower === 'h') name = 'history';
      else if (lower === 'j') name = 'downloads';
      else if (lower === 'f') name = 'find';
      else if (lower === 'p') name = 'print';
      else if (lower === 'u') name = 'view-source';
      else if (lower === 's') name = 'save-page';
      else if (lower === 'Tab') name = shift ? 'prev-tab' : 'next-tab';
      else if (lower === ',') name = 'settings';
      else if (lower === '=' || lower === '+') name = 'zoom-in';
      else if (lower === '-') name = 'zoom-out';
      else if (lower === '0') name = 'zoom-reset';
      else if (lower === 'i' && shift) name = 'devtools';
    } else if (alt && !ctrl) {
      if (k === 'ArrowLeft') name = 'back';
      else if (k === 'ArrowRight') name = 'forward';
      else if (k === 'Home') name = 'home';
    } else if (!ctrl && !alt) {
      if (k === 'F5') name = 'reload';
      else if (k === 'F12') name = 'devtools';
      else if (k === 'F11') name = 'fullscreen';
      else if (k === 'F6') name = 'focus-address';
      else if (k === 'F3') name = shift ? 'find-prev' : 'find-next';
      else if (k === 'Escape') name = 'escape';
      else if (k === 'BrowserBack') name = 'back';
      else if (k === 'BrowserForward') name = 'forward';
    }
    if (name) {
      e.preventDefault();
      e.stopPropagation();
      window.ipc.postMessage(JSON.stringify({ type: 'shortcut', name: name }));
    }
  }, true);
})();
"#;

pub const FIND_JS: &str = r#"
(function () {
  if (window.__cbFind) return;
  var state = { query: '', marks: [], idx: -1 };
  function clear() {
    for (var i = 0; i < state.marks.length; i++) {
      var m = state.marks[i];
      if (m.parentNode) m.parentNode.replaceChild(document.createTextNode(m.textContent), m);
    }
    state.marks = [];
    state.idx = -1;
  }
  function highlight(q) {
    var root = document.body;
    if (!root) return;
    var needle = q.toLocaleLowerCase();
    var walker = document.createTreeWalker(root, NodeFilter.SHOW_TEXT, {
      acceptNode: function (node) {
        if (!node.nodeValue || !node.nodeValue.trim()) return NodeFilter.FILTER_REJECT;
        var parent = node.parentElement;
        if (!parent) return NodeFilter.FILTER_REJECT;
        var tag = parent.tagName;
        if (tag === 'SCRIPT' || tag === 'STYLE' || tag === 'NOSCRIPT' || tag === 'TEXTAREA' || tag === 'TITLE') return NodeFilter.FILTER_REJECT;
        if (parent.isContentEditable) return NodeFilter.FILTER_REJECT;
        return NodeFilter.FILTER_ACCEPT;
      }
    });
    var nodes = [];
    while (walker.nextNode()) nodes.push(walker.currentNode);
    for (var n = 0; n < nodes.length; n++) {
      var node = nodes[n];
      var text = node.nodeValue;
      var lower = text.toLocaleLowerCase();
      var pos = lower.indexOf(needle);
      if (pos === -1) continue;
      var frag = document.createDocumentFragment();
      var last = 0;
      while (pos !== -1) {
        if (pos > last) frag.appendChild(document.createTextNode(text.slice(last, pos)));
        var mark = document.createElement('mark');
        mark.className = 'cb-find';
        mark.style.borderRadius = '2px';
        mark.textContent = text.slice(pos, pos + q.length);
        frag.appendChild(mark);
        state.marks.push(mark);
        last = pos + q.length;
        pos = lower.indexOf(needle, last);
      }
      if (last < text.length) frag.appendChild(document.createTextNode(text.slice(last)));
      node.parentNode.replaceChild(frag, node);
    }
  }
  function style() {
    for (var i = 0; i < state.marks.length; i++) {
      var m = state.marks[i];
      if (i === state.idx) {
        m.style.backgroundColor = '#ff8f00';
        m.style.boxShadow = '0 0 0 2px rgba(255,143,0,0.45)';
      } else {
        m.style.backgroundColor = '#ffe082';
        m.style.boxShadow = 'none';
      }
    }
  }
  window.__cbFind = function (q, mode) {
    q = String(q == null ? '' : q);
    if (q !== state.query) {
      clear();
      state.query = q;
      if (q) highlight(q);
      state.idx = state.marks.length ? 0 : -1;
    } else if (q) {
      var len = state.marks.length;
      if (len) {
        if (mode > 0) state.idx = (state.idx + 1) % len;
        else if (mode < 0) state.idx = (state.idx - 1 + len) % len;
      }
    }
    style();
    if (state.idx >= 0 && state.marks[state.idx]) {
      try { state.marks[state.idx].scrollIntoView({ block: 'center', inline: 'nearest' }); } catch (e) {}
    }
    return state.marks.length;
  };
})();
"#;

pub const PAGE_DATA_JS: &str = r#"
(function () {
  try {
    return { html: document.documentElement.outerHTML, title: document.title, url: location.href };
  } catch (e) {
    return null;
  }
})()
"#;

pub fn source_html(title: &str, url: &str, html: &str) -> String {
    let escaped = crate::util::escape_html(html);
    let title_escaped = crate::util::escape_html(title);
    let url_escaped = crate::util::escape_html(url);
    format!(
        r#"<!doctype html>
<html lang="ru"><head><meta charset="utf-8"><title>Исходный код: {title_escaped}</title>
<style>
  html, body {{ margin: 0; padding: 0; background: #10141a; color: #d7e0ea; }}
  .bar {{ position: sticky; top: 0; padding: 8px 14px; background: #1a2029; border-bottom: 1px solid #2a323d;
         font: 13px "Segoe UI", system-ui, sans-serif; color: #93a0b1; }}
  pre {{ margin: 0; padding: 16px 14px 40px; white-space: pre-wrap; word-break: break-word;
        font: 12.5px/1.55 Consolas, "Cascadia Mono", monospace; }}
</style></head>
<body><div class="bar">Исходный код: {url_escaped}</div><pre>{escaped}</pre></body></html>"#
    )
}
