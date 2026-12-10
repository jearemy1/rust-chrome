pub fn ui_html() -> String {
    r#"<!doctype html>
<html><head><meta charset="utf-8"><style>
  * { box-sizing: border-box; }
  html, body { margin:0; height:100%; overflow:hidden; user-select:none; background:transparent; }
  body {
    font:12px system-ui,"Segoe UI",Roboto,Arial,sans-serif;
    --strip:#dee1e6; --tb:#fff; --omni:#f1f3f4; --fg:#202124; --fg2:#5f6368;
    --bord:#dfe1e5; --hover:#e8eaed; --tab-hov:#d3d6da;
    color:var(--fg);
  }
  body[data-theme=dark] {
    --strip:#202124; --tb:#292a2d; --omni:#202124; --fg:#e8eaed; --fg2:#9aa0a6;
    --bord:#3c4043; --hover:#3c4043; --tab-hov:#3c4043;
  }
  #tabs { display:flex; align-items:flex-end; height:36px; padding:0 6px; background:var(--strip); }
  #strip { display:flex; flex:1 1 auto; gap:2px; overflow-x:auto; scrollbar-width:none; align-items:flex-end; height:36px; }
  #strip::-webkit-scrollbar { display:none; }
  .tab {
    display:flex; align-items:center; gap:8px; height:30px; max-width:240px; min-width:96px;
    padding:0 6px 0 12px; border-radius:9px 9px 0 0; color:var(--fg2); flex:0 1 auto; cursor:default;
  }
  .tab:hover { background:var(--tab-hov); }
  .tab.active { background:var(--tb); color:var(--fg); }
  .tab .t { flex:1 1 auto; overflow:hidden; white-space:nowrap; text-overflow:ellipsis; }
  .tab .x {
    width:18px; height:18px; border-radius:50%; display:flex; align-items:center;
    justify-content:center; font-size:14px; line-height:1; color:var(--fg2); flex:0 0 auto;
  }
  .tab .x:hover { background:var(--hover); }
  .tab .aud {
    width:18px; height:18px; border-radius:50%; display:flex; align-items:center;
    justify-content:center; font-size:11px; flex:0 0 auto; cursor:pointer;
  }
  .tab .aud:hover { background:var(--hover); }
  .tab.inco { color:#5e97f6; }
  #newtab {
    width:28px; height:28px; margin:0 0 2px 2px; border:0; background:transparent;
    border-radius:50%; font-size:16px; color:var(--fg2); cursor:pointer;
  }
  #newtab:hover { background:var(--tab-hov); }
  #bar { display:flex; align-items:center; gap:4px; height:48px; background:var(--tb); padding:0 8px; }
  .nav {
    width:32px; height:32px; border:0; background:transparent; border-radius:50%;
    color:var(--fg2); font-size:15px; cursor:pointer; display:flex; align-items:center; justify-content:center; flex:0 0 auto;
  }
  .nav:hover { background:var(--hover); }
  .nav:disabled { color:#c4c7c5; cursor:default; background:transparent; }
  #omni {
    flex:1 1 auto; height:34px; border-radius:17px; border:0; background:var(--omni);
    color:var(--fg); padding:0 16px; font:13px system-ui,"Segoe UI",Roboto,Arial,sans-serif; outline:none;
  }
  #omni:focus { background:var(--tb); box-shadow:0 1px 6px rgba(32,33,36,.28); }
  .sec { font-size:11.5px; padding:0 8px; color:var(--fg2); flex:0 0 auto; white-space:nowrap; }
  .sec.ok { color:var(--fg2); }
  .sec.warn { color:#c5221f; }
  .sec.bad { color:#d93025; font-weight:600; }
  #lock { font-size:12px; color:var(--fg2); padding:0 6px 0 4px; flex:0 0 auto; }
  .pill-badge {
    font-size:11px; padding:3px 8px; border-radius:12px; background:var(--omni);
    color:var(--fg2); flex:0 0 auto; white-space:nowrap; display:none; border:0; cursor:pointer;
  }
  .pill-badge.on { display:inline-flex; align-items:center; gap:4px; }
  .pill-badge.paused { background:#fef7e0; color:#b06000; }
  .nav.has-dl { color:#1a73e8; font-weight:600; }
  #menu-panel {
    position:absolute; top:84px; right:8px; width:340px; max-height:calc(100vh - 96px);
    overflow:auto; background:var(--tb); border:1px solid var(--bord); border-radius:10px;
    box-shadow:0 4px 16px rgba(0,0,0,.22); padding:8px 0; display:none; z-index:9;
  }
  #omni-drop {
    position:fixed; top:82px; left:172px; width:480px;
    max-height:320px; overflow:auto; background:var(--tb); border:1px solid var(--bord);
    border-radius:10px; box-shadow:0 6px 20px rgba(0,0,0,.22); padding:6px 0; display:none; z-index:11;
  }
  #omni-drop.open { display:block; }
  .sug-item { display:flex; align-items:center; gap:8px; padding:7px 12px; cursor:pointer; color:var(--fg); }
  .sug-item:hover, .sug-item.sel { background:var(--hover); }
  .sug-kind { font-size:10px; text-transform:uppercase; color:var(--fg2); width:56px; flex:0 0 auto; }
  .sug-title { font-weight:500; overflow:hidden; text-overflow:ellipsis; white-space:nowrap; max-width:240px; }
  .sug-url { color:var(--fg2); font-size:11px; overflow:hidden; text-overflow:ellipsis; white-space:nowrap; flex:1 1 auto; }
  #menu-panel.open { display:block; }
  #menu-panel h4 { margin:8px 14px 6px; color:var(--fg2); font-size:11px; text-transform:uppercase; letter-spacing:.4px; }
  .row { display:flex; align-items:center; gap:8px; padding:7px 14px; color:var(--fg); cursor:default; }
  .row:hover { background:var(--hover); }
  .row .grow { flex:1 1 auto; overflow:hidden; white-space:nowrap; text-overflow:ellipsis; }
  .row .act { color:var(--fg2); font-size:14px; flex:0 0 auto; width:20px; height:20px; border-radius:50%; display:flex; align-items:center; justify-content:center; }
  .row .act:hover { background:var(--hover); }
  .row.current { font-weight:600; }
  .row.inco { color:#5e97f6; }
  .switch { margin-left:auto; }
  .switch input { transform:scale(1.1); }
  .inline-input {
    width:170px; height:26px; border:1px solid var(--bord); border-radius:6px; background:var(--omni);
    color:var(--fg); padding:0 8px; font:12px system-ui,sans-serif; outline:none;
  }
  .btn {
    border:1px solid var(--bord); background:var(--omni); color:var(--fg); border-radius:6px;
    padding:4px 10px; font:12px system-ui,sans-serif; cursor:pointer;
  }
  .btn:hover { background:var(--hover); }
  .panel-foot { display:flex; gap:6px; padding:8px 14px; }
  .zoomrow { display:flex; align-items:center; gap:6px; padding:8px 14px; }
  .zbtn {
    width:28px; height:28px; border:0; border-radius:50%; background:transparent;
    color:var(--fg); font-size:15px; cursor:pointer; display:flex; align-items:center; justify-content:center;
  }
  .zbtn:hover { background:var(--hover); }
  .zval { border:0; background:transparent; color:var(--fg); font:600 12px system-ui,sans-serif; cursor:pointer; padding:0 6px; }
  .zval:hover { background:var(--hover); border-radius:6px; }
  .zsep { width:1px; height:20px; background:var(--bord); margin:0 4px; }
  .menu-item {
    display:flex; align-items:center; justify-content:space-between; gap:10px;
    padding:8px 14px; color:var(--fg); cursor:pointer;
  }
  .menu-item:hover { background:var(--hover); }
  .kbd { color:var(--fg2); font-size:11px; font-family:ui-monospace,Consolas,monospace; }
  .sep { height:1px; background:var(--bord); margin:6px 0; }
  #tab-menu {
    position:absolute; z-index:10; min-width:210px; background:var(--tb);
    border:1px solid var(--bord); border-radius:8px; box-shadow:0 4px 16px rgba(0,0,0,.22);
    padding:6px 0; display:none;
  }
  #tab-menu.open { display:block; }
  .mi { padding:7px 14px; color:var(--fg); cursor:default; white-space:nowrap; }
  .mi:hover { background:var(--hover); }
  .tab.pin { min-width:44px; max-width:44px; padding:0 10px; justify-content:center; }
  .tab.pin .t { display:none; }
  .tab.pin::before { content:'\u{1F4CC}'; font-size:11px; opacity:.75; }
</style></head>
<body>
  <div id="tabs">
    <div id="strip"></div>
    <button id="newtab" title="New tab (Ctrl+T)">+</button>
  </div>
  <div id="bar">
    <button class="nav" id="back" title="Back (Alt+Left)">&#8592;</button>
    <button class="nav" id="forward" title="Forward (Alt+Right)">&#8594;</button>
    <button class="nav" id="reload" title="Reload (Ctrl+R)">&#8635;</button>
    <button class="nav" id="home" title="Home">&#8962;</button>
    <button class="nav" id="star" title="Bookmark this page">&#9733;</button>
    <input id="omni" spellcheck="false" autocomplete="off" placeholder="Search Google or type a URL">
    <span id="lock" class="sec"></span>
    <button id="ad-badge" class="pill-badge" title="Click to pause/resume adblock on this site"></button>
    <button class="nav" id="extensions" title="Chrome Extensions">&#129513;</button>
    <button class="nav" id="downloads" title="Downloads (Ctrl+J)">&#8681;</button>
    <button class="nav" id="devtools" title="DevTools (F12)">&#9776;</button>
    <button class="nav" id="menu" title="Menu">&#8942;</button>
  </div>
  <div id="omni-drop"></div>
  <div id="menu-panel"></div>
  <div id="tab-menu"></div>
<script>
  const strip = document.getElementById('strip');
  const omni = document.getElementById('omni');
  const omniDrop = document.getElementById('omni-drop');
  const panel = document.getElementById('menu-panel');
  const tabMenu = document.getElementById('tab-menu');
  const send = (o) => window.ipc.postMessage(JSON.stringify(o));
  let overlayOpen = false;
  function syncOverlay() {
    const open = panel.classList.contains('open') || tabMenu.classList.contains('open') || omniDrop.classList.contains('open');
    if (open !== overlayOpen) {
      overlayOpen = open;
      send({ c: 'ui_overlay', b: open });
    }
  }
  function closeAllOverlays() {
    panel.classList.remove('open');
    tabMenu.classList.remove('open');
    omniDrop.classList.remove('open');
    syncOverlay();
  }
  document.getElementById('back').onclick = () => send({ c: 'back' });
  document.getElementById('forward').onclick = () => send({ c: 'forward' });
  document.getElementById('reload').onclick = () => send({ c: 'reload' });
  document.getElementById('home').onclick = () => send({ c: 'home' });
  document.getElementById('newtab').onclick = () => send({ c: 'newtab' });
  document.getElementById('ad-badge').onclick = () => send({ c: 'adblock_site' });
  document.getElementById('extensions').onclick = () => send({ c: 'extensions' });
  document.getElementById('downloads').onclick = () => send({ c: 'downloads' });
  document.getElementById('devtools').onclick = () => send({ c: 'key', k: 'devtools' });
  document.getElementById('star').onclick = () => send({ c: 'bookmark' });
  document.getElementById('menu').onclick = (e) => {
    e.stopPropagation();
    tabMenu.classList.remove('open');
    omniDrop.classList.remove('open');
    panel.classList.toggle('open');
    syncOverlay();
  };
  document.body.addEventListener('click', (e) => {
    if (!panel.contains(e.target) && e.target !== document.getElementById('menu')) panel.classList.remove('open');
    if (!tabMenu.contains(e.target)) tabMenu.classList.remove('open');
    if (!omniDrop.contains(e.target) && e.target !== omni) omniDrop.classList.remove('open');
    syncOverlay();
  });
  let sugItems = [];
  let sugIdx = -1;
  omni.addEventListener('input', () => {
    sugIdx = -1;
    send({ c: 'omni_query', s: omni.value });
  });
  omni.addEventListener('blur', () => {
    setTimeout(() => {
      if (!omniDrop.matches(':hover')) {
        omniDrop.classList.remove('open');
        syncOverlay();
      }
    }, 120);
  });
  omni.addEventListener('keydown', e => {
    if (e.key === 'ArrowDown' && sugItems.length) {
      e.preventDefault();
      sugIdx = (sugIdx + 1) % sugItems.length;
      renderSuggestionsList();
      return;
    }
    if (e.key === 'ArrowUp' && sugItems.length) {
      e.preventDefault();
      sugIdx = (sugIdx - 1 + sugItems.length) % sugItems.length;
      renderSuggestionsList();
      return;
    }
    if (e.key === 'Enter') {
      const target = (sugIdx >= 0 && sugItems[sugIdx]) ? sugItems[sugIdx].url : omni.value;
      closeAllOverlays();
      send({ c: 'nav', u: target });
      omni.blur();
    }
    if (e.key === 'Escape') {
      closeAllOverlays();
      omni.blur();
    }
  });
  strip.addEventListener('wheel', (e) => {
    if (e.deltaY) { strip.scrollLeft += e.deltaY; e.preventDefault(); }
  }, { passive: false });
  window.addEventListener('keydown', e => {
    const k = (e.key || '').toLowerCase();
    const mod = e.ctrlKey && !e.shiftKey && !e.altKey;
    if (mod && k === 'l') { e.preventDefault(); omni.focus(); omni.select(); }
    else if (mod && k === 't') { e.preventDefault(); send({ c: 'newtab' }); }
    else if (mod && k === 'w') { e.preventDefault(); send({ c: 'key', k: 'w' }); }
    else if ((mod && k === 'r') || e.key === 'F5') { e.preventDefault(); send({ c: 'reload' }); }
    else if (mod && k === 'p') { e.preventDefault(); send({ c: 'print' }); }
    else if (mod && k === 'f') { e.preventDefault(); send({ c: 'find' }); }
    else if (mod && k === 'h') { e.preventDefault(); send({ c: 'history' }); }
    else if (mod && k === 'j') { e.preventDefault(); send({ c: 'downloads' }); }
    else if (e.ctrlKey && e.shiftKey && k === 't') { e.preventDefault(); send({ c: 'reopen_closed' }); }
    else if (e.ctrlKey && e.shiftKey && k === 'n') { e.preventDefault(); send({ c: 'incognito' }); }
    else if (e.ctrlKey && e.key === 'Tab') { e.preventDefault(); send({ c: 'key', k: e.shiftKey ? 'prev_tab' : 'next_tab' }); }
    else if (e.altKey && e.key === 'ArrowLeft') { e.preventDefault(); send({ c: 'back' }); }
    else if (e.altKey && e.key === 'ArrowRight') { e.preventDefault(); send({ c: 'forward' }); }
    else if (mod && (k === '=' || k === '+')) { e.preventDefault(); send({ c: 'key', k: 'zoom_in' }); }
    else if (mod && k === '-') { e.preventDefault(); send({ c: 'key', k: 'zoom_out' }); }
    else if (mod && k === '0') { e.preventDefault(); send({ c: 'key', k: 'zoom_reset' }); }
    else if (e.key === 'F11') { e.preventDefault(); send({ c: 'fullscreen' }); }
    else if (e.ctrlKey && e.shiftKey && e.key === 'Delete') { e.preventDefault(); send({ c: 'cleardata' }); }
    else if ((e.ctrlKey && e.shiftKey && k === 'i') || e.key === 'F12') { e.preventDefault(); send({ c: 'key', k: 'devtools' }); }
    else if (e.key === 'Escape') { closeAllOverlays(); }
  }, true);
  let state = { tabs: [], activeId: 0, url: '', accounts: [], bookmarks: [], extensions: [], settings: {} };
  function renderTabs() {
    strip.innerHTML = '';
    for (const t of state.tabs) {
      const d = document.createElement('div');
      d.className = 'tab' + (t.id === state.activeId ? ' active' : '') + (t.incognito ? ' inco' : '') + (t.pinned ? ' pin' : '');
      d.dataset.id = t.id;
      d.title = t.url || t.title;
      const label = document.createElement('span');
      label.className = 't';
      const titleText = (t.loading ? '\u23F3 ' : '') + (t.title || 'New Tab');
      label.textContent = t.incognito ? '\u{1F575} ' + titleText : titleText;
      if (!t.pinned) {
        const x = document.createElement('span');
        x.className = 'x'; x.textContent = '\u00d7';
        x.onclick = (ev) => { ev.stopPropagation(); send({ c: 'close', i: t.id }); };
        d.appendChild(x);
      }
      d.addEventListener('auxclick', (ev) => {
        if (ev.button === 1 && !t.pinned) { ev.preventDefault(); send({ c: 'close', i: t.id }); }
      });
      d.onclick = () => send({ c: 'activate', i: t.id });
      d.appendChild(label);
      if (t.audible || t.muted) {
        const aud = document.createElement('span');
        aud.className = 'aud';
        aud.textContent = t.muted ? '\u{1F507}' : '\u{1F50A}';
        aud.title = t.muted ? 'Unmute tab' : 'Mute tab';
        aud.onclick = (ev) => { ev.stopPropagation(); send({ c: 'mute', i: t.id }); };
        d.appendChild(aud);
      }
      if (t.pinned) d.insertBefore(label, d.firstChild);
      strip.appendChild(d);
    }
    if (document.activeElement !== omni) {
      omni.value = state.url === 'rustchrome://newtab' ? '' : (state.url || '');
    }
  }
  strip.addEventListener('contextmenu', (e) => {
    const el = e.target.closest('.tab');
    if (!el) return;
    e.preventDefault();
    const id = +el.dataset.id;
    const t = state.tabs.find(x => x.id === id);
    if (!t) return;
    panel.classList.remove('open');
    omniDrop.classList.remove('open');
    tabMenu.innerHTML = ''
      + '<div class="mi" data-m="newtab">New tab to the right</div>'
      + (state.canReopen ? '<div class="mi" data-m="reopen">Reopen closed tab</div>' : '')
      + '<div class="sep"></div>'
      + '<div class="mi" data-m="reload">Reload</div>'
      + '<div class="mi" data-m="duplicate">Duplicate</div>'
      + '<div class="mi" data-m="pin">' + (t.pinned ? 'Unpin' : 'Pin') + '</div>'
      + '<div class="mi" data-m="mute">' + (t.muted ? 'Unmute tab' : 'Mute tab') + '</div>'
      + '<div class="sep"></div>'
      + '<div class="mi" data-m="close">Close tab</div>'
      + '<div class="mi" data-m="close_others">Close other tabs</div>'
      + '<div class="mi" data-m="close_right">Close tabs to the right</div>';
    tabMenu.style.left = Math.min(e.clientX, window.innerWidth - 220) + 'px';
    tabMenu.style.top = '36px';
    tabMenu.classList.add('open');
    syncOverlay();
    tabMenu.querySelectorAll('.mi').forEach(mi => {
      mi.onclick = () => {
        const m = mi.getAttribute('data-m');
        if (m === 'newtab') send({ c: 'newtab' });
        else if (m === 'reopen') send({ c: 'reopen_closed' });
        else if (m === 'reload') send({ c: 'reload_tab', i: id });
        else if (m === 'duplicate') send({ c: 'duplicate', i: id });
        else if (m === 'pin') send({ c: 'pin', i: id });
        else if (m === 'mute') send({ c: 'mute', i: id });
        else if (m === 'close') send({ c: 'close', i: id });
        else if (m === 'close_others') send({ c: 'close_others', i: id });
        else if (m === 'close_right') send({ c: 'close_right', i: id });
        tabMenu.classList.remove('open');
        syncOverlay();
      };
    });
  });
  document.body.addEventListener('contextmenu', (e) => {
    if (!e.target.closest('#strip')) { tabMenu.classList.remove('open'); syncOverlay(); }
  });
  function renderPanel() {
    const s = state.settings || {};
    const zoomPct = Math.round((s.zoom || 1) * 100);
    let h = '';
    h += '<div class="zoomrow">'
      + '<button class="zbtn" id="z-out" title="Zoom out">&#8722;</button>'
      + '<button class="zval" id="z-val" title="Reset zoom">' + zoomPct + '%</button>'
      + '<button class="zbtn" id="z-in" title="Zoom in">+</button>'
      + '<span class="zsep"></span>'
      + '<button class="zbtn" id="m-full" title="Full screen (F11)">&#9974;</button>'
      + '</div>';
    h += '<div class="menu-item" id="m-newtab"><span>New tab</span><span class="kbd">Ctrl+T</span></div>';
    if (state.canReopen) {
      h += '<div class="menu-item" id="m-reopen"><span>Reopen closed tab</span><span class="kbd">Ctrl+Shift+T</span></div>';
    }
    h += '<div class="menu-item" id="m-inco"><span>New Incognito session</span><span class="kbd">Ctrl+Shift+N</span></div>';
    h += '<div class="sep"></div>';
    h += '<div class="menu-item" id="m-history"><span>History</span><span class="kbd">Ctrl+H</span></div>';
    h += '<div class="menu-item" id="m-downloads"><span>Downloads</span><span class="kbd">Ctrl+J</span></div>';
    h += '<div class="menu-item" id="m-bookmarks"><span>Bookmarks manager</span></div>';
    h += '<div class="menu-item" id="m-extensions"><span>Extensions</span></div>';
    h += '<div class="menu-item" id="m-settings"><span>Settings</span></div>';
    h += '<div class="menu-item" id="m-print"><span>Print</span><span class="kbd">Ctrl+P</span></div>';
    h += '<div class="menu-item" id="m-find"><span>Find in page</span><span class="kbd">Ctrl+F</span></div>';
    h += '<div class="menu-item" id="m-copy"><span>Copy link</span></div>';
    h += '<div class="sep"></div>';
    h += '<h4>Profiles</h4>';
    for (const a of state.accounts) {
      h += '<div class="row' + (a.active ? ' current' : '') + (a.incognito ? ' inco' : '') + '" data-acct="' + esc(a.name) + '">'
        + '<span>' + (a.incognito ? '\u{1F575} ' : '\u{1F464} ') + esc(a.name) + '</span><span class="grow"></span>'
        + (a.active ? '<span class="act">&#10003;</span>' : '') + '</div>';
    }
    h += '<div class="panel-foot">'
      + '<input class="inline-input" id="p-name" placeholder="New profile" style="width:116px">'
      + '<button class="btn" id="p-add">Add</button>'
      + '<button class="btn" id="p-inco">Incognito</button>'
      + '</div>';
    const activeExts = (state.extensions || []).filter(x => x.enabled);
    if (activeExts.length) {
      h += '<h4>Extensions</h4>';
      activeExts.forEach((ex, idx) => {
        h += '<div class="row"><span>\u{1F9E9} ' + esc(ex.name) + '</span><span class="grow"></span>'
          + (ex.popup_path ? '<button class="btn" data-ext-open="' + idx + '">Popup</button>' : '')
          + '</div>';
      });
    }
    h += '<h4>Bookmarks</h4>';
    if (!state.bookmarks.length) h += '<div class="row" style="color:var(--fg2)">No bookmarks yet</div>';
    state.bookmarks.forEach((b, i) => {
      h += '<div class="row" data-bm="' + i + '"><span>&#9733;</span><span class="grow">' + esc(b.title || b.url) + '</span>'
        + '<span class="act" data-bm-x="' + i + '">\u00d7</span></div>';
    });
    h += '<h4>Settings</h4>';
    h += '<div class="row"><span>Dark theme</span><label class="switch"><input type="checkbox" id="s-theme"' + (s.theme === 'dark' ? ' checked' : '') + '></label></div>';
    h += '<div class="row"><span>Block ads</span><label class="switch"><input type="checkbox" id="s-ad"' + (s.adblock ? ' checked' : '') + '></label></div>';
    h += '<div class="row"><span>Restore session</span><label class="switch"><input type="checkbox" id="s-restore"' + (s.restore_session !== false ? ' checked' : '') + '></label></div>';
    h += '<div class="row"><span>Hardware acceleration' + (s.hardware_acceleration !== s.env_hw_accel ? ' (restart)' : '') + '</span><label class="switch"><input type="checkbox" id="s-hw"' + (s.hardware_acceleration !== false ? ' checked' : '') + '></label></div>';
    const presets = ['Google|https://www.google.com/search?q={}', 'Bing|https://www.bing.com/search?q={}', 'DuckDuckGo|https://duckduckgo.com/?q={}'];
    const isPreset = presets.some(o => o.split('|')[1] === s.search_url);
    h += '<div class="row"><span>Search</span><select class="btn" id="s-search">'
      + presets.map(o => { const p = o.split('|'); return '<option value="' + p[1] + '"' + (s.search_url === p[1] ? ' selected' : '') + '>' + p[0] + '</option>'; }).join('')
      + (!isPreset && s.search_url ? '<option value="' + esc(s.search_url) + '" selected>Custom</option>' : '')
      + '</select></div>';
    h += '<div class="row"><span>Home</span><input class="inline-input" id="s-home" value="' + esc(s.home || '') + '"></div>';
    h += '<div class="menu-item" id="m-cleardata"><span>Delete browsing data</span><span class="kbd">Ctrl+Shift+Del</span></div>';
    h += '<div class="row"><span>Safety warnings</span><button class="btn" id="s-reset">Reset allowed sites</button></div>';
    h += '<div class="sep"></div>';
    h += '<h4>Help</h4>';
    h += '<div class="menu-item" id="m-help"><span>Help</span></div>';
    h += '<div class="menu-item" id="m-shortcuts"><span>Keyboard shortcuts</span></div>';
    h += '<div class="menu-item" id="m-exit"><span>Exit</span></div>';
    panel.innerHTML = h;
    document.getElementById('z-out').onclick = () => send({ c: 'zoom_step', s: '-0.1' });
    document.getElementById('z-in').onclick = () => send({ c: 'zoom_step', s: '0.1' });
    document.getElementById('z-val').onclick = () => send({ c: 'key', k: 'zoom_reset' });
    document.getElementById('m-full').onclick = () => { closeAllOverlays(); send({ c: 'fullscreen' }); };
    document.getElementById('m-newtab').onclick = () => { closeAllOverlays(); send({ c: 'newtab' }); };
    const reopenEl = document.getElementById('m-reopen');
    if (reopenEl) reopenEl.onclick = () => { closeAllOverlays(); send({ c: 'reopen_closed' }); };
    document.getElementById('m-inco').onclick = () => { closeAllOverlays(); send({ c: 'incognito' }); };
    document.getElementById('m-history').onclick = () => { closeAllOverlays(); send({ c: 'history' }); };
    document.getElementById('m-downloads').onclick = () => { closeAllOverlays(); send({ c: 'downloads' }); };
    document.getElementById('m-bookmarks').onclick = () => { closeAllOverlays(); send({ c: 'bookmarks' }); };
    document.getElementById('m-extensions').onclick = () => { closeAllOverlays(); send({ c: 'extensions' }); };
    document.getElementById('m-settings').onclick = () => { closeAllOverlays(); send({ c: 'settings' }); };
    document.getElementById('m-print').onclick = () => { closeAllOverlays(); send({ c: 'print' }); };
    document.getElementById('m-find').onclick = () => { closeAllOverlays(); send({ c: 'find' }); };
    document.getElementById('m-cleardata').onclick = () => { closeAllOverlays(); send({ c: 'cleardata' }); };
    document.getElementById('m-help').onclick = () => { closeAllOverlays(); send({ c: 'help' }); };
    document.getElementById('m-shortcuts').onclick = () => { closeAllOverlays(); send({ c: 'shortcuts' }); };
    document.getElementById('m-exit').onclick = () => send({ c: 'exit' });
    panel.querySelectorAll('[data-ext-open]').forEach(el => {
      el.onclick = () => {
        const activeExts = (state.extensions || []).filter(x => x.enabled);
        const ex = activeExts[+el.getAttribute('data-ext-open')];
        if (ex && ex.popup_path) { closeAllOverlays(); send({ c: 'ext_open', s: ex.id, u: ex.popup_path }); }
      };
    });
    document.getElementById('m-copy').onclick = () => {
      const u = state.url || '';
      if (u) { navigator.clipboard.writeText(u).catch(() => {}); }
      closeAllOverlays();
    };
    panel.querySelectorAll('[data-acct]').forEach(el => {
      el.onclick = () => { closeAllOverlays(); send({ c: 'account', s: el.getAttribute('data-acct') }); };
    });
    panel.querySelectorAll('[data-bm]').forEach(el => {
      el.onclick = (ev) => {
        if (ev.target.hasAttribute('data-bm-x')) return;
        const b = state.bookmarks[+el.getAttribute('data-bm')];
        if (b) { closeAllOverlays(); send({ c: 'nav', u: b.url }); }
      };
    });
    panel.querySelectorAll('[data-bm-x]').forEach(el => {
      el.onclick = (ev) => { ev.stopPropagation(); send({ c: 'bookmark_remove', i: +el.getAttribute('data-bm-x') }); };
    });
    const pName = document.getElementById('p-name');
    const submitProfile = () => {
      const n = (pName.value || '').trim();
      if (n) { closeAllOverlays(); send({ c: 'account_new', s: n }); }
    };
    document.getElementById('p-add').onclick = submitProfile;
    pName.addEventListener('keydown', (e) => { if (e.key === 'Enter') submitProfile(); });
    document.getElementById('p-inco').onclick = () => { closeAllOverlays(); send({ c: 'incognito' }); };
    document.getElementById('s-theme').onchange = () => send({ c: 'theme' });
    document.getElementById('s-ad').onchange = () => send({ c: 'adblock' });
    document.getElementById('s-restore').onchange = () => send({ c: 'restore_session' });
    document.getElementById('s-hw').onchange = () => send({ c: 'hw_accel' });
    document.getElementById('s-reset').onclick = () => send({ c: 'reset_warnings' });
    document.getElementById('s-search').onchange = (e) => send({ c: 'set_search', u: e.target.value });
    const home = document.getElementById('s-home');
    home.onchange = () => send({ c: 'set_home', u: home.value });
  }
  function esc(s) {
    return String(s == null ? '' : s).replace(/[&<>"']/g, c => ({'&':'&amp;','<':'&lt;','>':'&gt;','"':'&quot;',"'":'&#39;'}[c]));
  }
  function renderSuggestionsList() {
    if (!sugItems.length || document.activeElement !== omni) {
      omniDrop.classList.remove('open');
      omniDrop.innerHTML = '';
      syncOverlay();
      return;
    }
    const r = omni.getBoundingClientRect();
    omniDrop.style.left = Math.max(8, r.left) + 'px';
    omniDrop.style.top = (r.bottom + 4) + 'px';
    omniDrop.style.width = Math.max(260, r.width) + 'px';
    omniDrop.innerHTML = sugItems.map((it, idx) =>
      '<div class="sug-item' + (idx === sugIdx ? ' sel' : '') + '" data-sug-idx="' + idx + '">'
      + '<span class="sug-kind">' + esc(it.kind) + '</span>'
      + '<span class="sug-title">' + esc(it.title || it.url) + '</span>'
      + '<span class="sug-url">' + esc(it.url) + '</span></div>'
    ).join('');
    omniDrop.classList.add('open');
    syncOverlay();
    omniDrop.querySelectorAll('[data-sug-idx]').forEach(el => {
      el.onmousedown = (ev) => {
        ev.preventDefault();
        const it = sugItems[+el.getAttribute('data-sug-idx')];
        if (it) { closeAllOverlays(); send({ c: 'nav', u: it.url }); omni.blur(); }
      };
    });
  }
  window.renderSuggestions = (items) => {
    sugItems = Array.isArray(items) ? items : [];
    sugIdx = -1;
    renderSuggestionsList();
  };
  window.updateBadges = (adBlocked, dlActive, adPaused) => {
    const ab = document.getElementById('ad-badge');
    if (adPaused) {
      ab.textContent = '\u{1F6E1} Paused';
      ab.classList.add('on', 'paused');
      ab.title = 'Adblock paused on this site — click to resume';
    } else if (adBlocked > 0) {
      ab.textContent = '\u{1F6E1} ' + adBlocked;
      ab.classList.remove('paused');
      ab.classList.add('on');
      ab.title = 'Blocked ' + adBlocked + ' ads/trackers on this tab — click to pause on this site';
    } else {
      ab.textContent = '';
      ab.classList.remove('on', 'paused');
    }
    const dl = document.getElementById('downloads');
    if (dlActive > 0) {
      dl.textContent = '\u21E9 ' + dlActive;
      dl.classList.add('has-dl');
      dl.title = 'Downloads (' + dlActive + ' active, Ctrl+J)';
    } else {
      dl.textContent = '\u21E9';
      dl.classList.remove('has-dl');
      dl.title = 'Downloads (Ctrl+J)';
    }
  };
  window.render = (st) => {
    state = st;
    document.body.dataset.theme = st.settings && st.settings.theme === 'dark' ? 'dark' : 'light';
    renderTabs();
    renderPanel();
    window.updateBadges(st.adBlocked || 0, st.downloadsActive || 0, !!st.adPaused);
    const extBtn = document.getElementById('extensions');
    const enExt = (st.extensions || []).filter(x => x.enabled).length;
    extBtn.title = enExt ? ('Chrome Extensions (' + enExt + ' active)') : 'Chrome Extensions';
    extBtn.style.color = enExt ? '#1a73e8' : '';
    document.getElementById('back').disabled = !st.canBack;
    document.getElementById('forward').disabled = !st.canFwd;
    document.getElementById('star').style.color = st.bookmarked ? '#f4b400' : '';
    const lock = document.getElementById('lock');
    const sec = st.sec || 'neutral';
    if (sec === 'secure') { lock.textContent = '\u{1F512}'; lock.className = 'sec ok'; }
    else if (sec === 'insecure') { lock.textContent = '\u26A0 Not secure'; lock.className = 'sec warn'; }
    else if (sec === 'dangerous') { lock.textContent = '\u26A0 Dangerous'; lock.className = 'sec bad'; }
    else { lock.textContent = ''; lock.className = 'sec'; }
    lock.title = sec === 'secure' ? 'Connection is secure (HTTPS)' : (sec === 'insecure' ? 'Connection is not secure (HTTP)' : (sec === 'dangerous' ? 'This site looks unsafe' : ''));
  };
  window.focusUrl = () => { omni.focus(); omni.select(); };
</script>
</body></html>"#
        .to_string()
}
