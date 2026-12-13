pub fn ui_html() -> String {
    r#"<!doctype html>
<html><head><meta charset="utf-8"><style>
  * { box-sizing: border-box; }
  html, body { margin:0; height:100%; overflow:hidden; user-select:none; background:transparent; }
  body {
    font:12px system-ui,"Segoe UI",Roboto,Arial,sans-serif;
    color-scheme:light;
    --strip:#dee1e6; --tb:#ffffff; --omni:#f1f3f4; --fg:#202124; --fg2:#5f6368;
    --bord:#dadce0; --hover:#e8eaed; --tab-hov:#d3d6da;
    --accent:#1a73e8; --accent-fg:#ffffff; --accent-soft:#e8f0fe;
    --warn-bg:#fef7e0; --warn-fg:#b06000; --danger:#c5221f;
    --ok-bg:#e6f4ea; --ok-fg:#137333;
    color:var(--fg);
  }
  body[data-theme=dark] {
    color-scheme:dark;
    --strip:#202124; --tb:#292a2d; --omni:#1f2023; --fg:#e8eaed; --fg2:#9aa0a6;
    --bord:#3c4043; --hover:#3c4043; --tab-hov:#333539;
    --accent:#8ab4f8; --accent-fg:#202124; --accent-soft:#303a4b;
    --warn-bg:#423315; --warn-fg:#fdd663; --danger:#f28b82;
    --ok-bg:#1e3a29; --ok-fg:#81c995;
  }
  #tabs {
    display:flex; align-items:flex-end; height:38px; padding:0 0 0 6px; gap:2px;
    background:var(--strip); transition:background-color .15s ease;
  }
  .win-drag-space { flex:0 0 40px; min-width:24px; height:100%; }
  .win-ctrls {
    display:flex; align-items:stretch; flex:0 0 auto; height:38px; margin-left:auto;
  }
  #win-ctrls-v { display:none; height:46px; margin:0 -8px 0 4px; }
  body.vtabs #win-ctrls-v { display:flex; }
  .win-btn {
    width:44px; border:0; background:transparent; color:var(--fg); padding:0;
    display:flex; align-items:center; justify-content:center; cursor:default;
    transition:background-color .12s ease, color .12s ease;
  }
  .win-btn:hover { background:var(--tab-hov); }
  .win-btn.win-x:hover { background:#e81123; color:#ffffff; }
  .win-rz { position:fixed; z-index:60; }
  .rz-n { top:0; left:7px; right:7px; height:4px; cursor:ns-resize; }
  .rz-nw { top:0; left:0; width:7px; height:7px; cursor:nwse-resize; }
  .rz-ne { top:0; right:0; width:7px; height:7px; cursor:nesw-resize; }
  .rz-w { top:7px; left:0; width:4px; height:46px; cursor:ew-resize; }
  .rz-e { top:7px; right:0; width:4px; height:46px; cursor:ew-resize; }
  body.maximized .win-rz { display:none; }
  #tab-search-btn {
    width:28px; height:28px; margin:0 4px 4px 0; border:0; border-radius:50%;
    background:rgba(128,128,128,.14); color:var(--fg); cursor:pointer;
    display:flex; align-items:center; justify-content:center; flex:0 0 auto;
    transition:background-color .12s ease;
  }
  #tab-search-btn:hover { background:var(--tab-hov); }
  #ws-btn, #ws-btn-v {
    height:26px; border:0; border-radius:99px; padding:0 9px; gap:6px;
    background:rgba(128,128,128,.14); color:var(--fg); cursor:pointer;
    display:inline-flex; align-items:center; font:500 11.5px system-ui,sans-serif;
    flex:0 0 auto; max-width:128px; transition:background-color .12s ease;
  }
  #ws-btn { margin:0 4px 5px 2px; }
  #ws-btn-v { display:none; margin:0 2px; }
  body.vtabs #ws-btn-v { display:inline-flex; }
  body.incognito #ws-btn, body.incognito #ws-btn-v,
  body.guest #ws-btn, body.guest #ws-btn-v,
  body.app-mode #ws-btn, body.app-mode #ws-btn-v { display:none !important; }
  #ws-btn:hover, #ws-btn-v:hover { background:var(--tab-hov); }
  .ws-dot { width:8px; height:8px; border-radius:50%; flex:0 0 auto; }
  .ws-lbl { overflow:hidden; text-overflow:ellipsis; white-space:nowrap; }
  #ws-pop { top:42px; left:8px; width:276px; padding:10px; z-index:15; }
  body.vtabs #ws-pop { top:48px; left:40px; }
  #strip {
    display:flex; flex:1 1 auto; gap:1px; overflow-x:auto; scrollbar-width:none;
    align-items:flex-end; height:38px; padding:4px 4px 0;
  }
  #strip::-webkit-scrollbar { display:none; }
  .tab {
    position:relative; display:flex; align-items:center; gap:7px; height:34px;
    max-width:240px; min-width:108px; padding:0 8px 0 11px;
    border-radius:10px 10px 0 0; color:var(--fg2); flex:0 1 auto; cursor:default;
    background-image:linear-gradient(var(--bord), var(--bord));
    background-size:1px 16px; background-position:right center; background-repeat:no-repeat;
    transition:background-color .12s ease, color .12s ease, height .12s ease, margin-bottom .12s ease, border-radius .12s ease;
  }
  .tab:has(+ .tab.active), .tab:has(+ .tab:hover), .tab:last-of-type { background-image:none; }
  .tab:hover { background-color:var(--tab-hov); background-image:none; color:var(--fg); border-radius:10px; height:30px; margin-bottom:2px; }
  .tab.active {
    background-color:var(--tb); background-image:none; color:var(--fg); font-weight:500;
    height:34px; margin-bottom:0; border-radius:10px 10px 0 0; z-index:2;
  }
  .tab.active:not(.drop-before)::before, .tab.active:not(.drop-after)::after {
    content:''; position:absolute; bottom:0; width:8px; height:8px; pointer-events:none;
  }
  .tab.active:not(.drop-before)::before {
    left:-8px; background:radial-gradient(circle at 0 0, transparent 8px, var(--tb) 8.2px);
  }
  .tab.active:not(.drop-after)::after {
    right:-8px; background:radial-gradient(circle at 100% 0, transparent 8px, var(--tb) 8.2px);
  }
  .tab.pin { min-width:40px; max-width:40px; padding:0; justify-content:center; }
  /* Opening and closing grow/shrink the tab. The `from`/`to` frame animates to/from the tab's own size. */
  @keyframes rc-tab-in { from { max-width:0; min-width:0; padding-left:0; padding-right:0; opacity:0; } }
  @keyframes rc-tab-out { to { max-width:0; min-width:0; padding-left:0; padding-right:0; opacity:0; } }
  .tab.entering { animation:rc-tab-in .18s cubic-bezier(.2,.8,.2,1) backwards; }
  .tab.leaving { animation:rc-tab-out .16s cubic-bezier(.4,0,1,1) forwards; pointer-events:none; overflow:hidden; }
  @media (prefers-reduced-motion: reduce) {
    .tab { transition:none; }
    .tab.entering, .tab.leaving { animation:none; }
    .pop.open, #clear-modal.open, #dl-danger-modal.open { animation:none; }
  }
  .tab .tfav {
    width:16px; height:16px; flex:0 0 auto; display:flex; align-items:center;
    justify-content:center; color:var(--fg2);
  }
  .tab.active .tfav { color:var(--fg); }
  .fav-img { width:16px; height:16px; border-radius:3px; object-fit:contain; display:block; }
  @keyframes rc-spin { to { transform:rotate(360deg); } }
  .throbber {
    width:14px; height:14px; border:2px solid var(--bord); border-top-color:var(--accent);
    border-radius:50%; animation:rc-spin .75s linear infinite; display:inline-block;
  }
  .tab .t { flex:1 1 auto; overflow:hidden; white-space:nowrap; text-overflow:ellipsis; font-size:12px; }
  .tab .x {
    width:18px; height:18px; border-radius:50%; display:flex; align-items:center;
    justify-content:center; color:var(--fg2); flex:0 0 auto; opacity:.75;
  }
  .tab:hover .x, .tab.active .x { opacity:1; }
  .tab .x:hover { background:var(--hover); color:var(--fg); }
  .tab .aud {
    width:18px; height:18px; border-radius:50%; display:flex; align-items:center;
    justify-content:center; flex:0 0 auto; cursor:pointer; color:var(--fg2);
  }
  .tab .aud:hover { background:var(--hover); color:var(--fg); }
  .tab.inco { color:var(--accent); }
  .tab.sleep { opacity:.62; }
  .tab.sleep .t { font-style:italic; }
  #newtab {
    width:28px; height:28px; margin:0 0 3px 4px; border:0; background:transparent;
    border-radius:50%; color:var(--fg2); cursor:pointer;
    display:flex; align-items:center; justify-content:center; flex:0 0 auto;
    transition:background-color .12s ease, color .12s ease;
  }
  #newtab:hover { background:var(--tab-hov); color:var(--fg); }
  .tab-scroll {
    width:22px; height:28px; margin:0 2px 3px 0; border:0; background:transparent;
    border-radius:50%; font-size:16px; line-height:1; color:var(--fg2); cursor:pointer;
    display:none; align-items:center; justify-content:center; flex:0 0 auto;
  }
  .tab-scroll.show { display:flex; }
  .tab-scroll:hover { background:var(--tab-hov); color:var(--fg); }
  #bar {
    display:flex; align-items:center; gap:3px; height:46px;
    background:var(--tb); padding:0 8px; border-bottom:1px solid var(--bord);
    transition:background-color .15s ease, border-color .15s ease;
  }
  .nav {
    width:32px; height:32px; border:0; background:transparent; border-radius:50%;
    color:var(--fg2); cursor:pointer; display:flex;
    align-items:center; justify-content:center; flex:0 0 auto;
    transition:background-color .12s ease, color .12s ease;
  }
  .nav:hover:not(:disabled) { background:var(--hover); color:var(--fg); }
  .nav:disabled { opacity:.35; cursor:default; }
  .nav.active-ext { color:var(--accent); }
  .nav.has-dl { color:var(--accent); font-weight:600; width:auto; padding:0 9px; border-radius:16px; gap:4px; font-size:12px; }
  .tb-sep { width:1px; height:18px; background:var(--bord); margin:0 3px; flex:0 0 auto; }
  #profile-btn {
    height:28px; min-width:28px; border:0; border-radius:14px; padding:0;
    background:transparent; color:var(--fg); cursor:pointer; display:flex;
    align-items:center; justify-content:center; gap:5px; flex:0 0 auto;
    transition:background-color .12s ease;
  }
  #profile-btn:hover { background:var(--hover); }
  .avatar-dot {
    width:22px; height:22px; border-radius:50%; background:var(--accent);
    color:var(--accent-fg); font-size:11.5px; font-weight:600; display:flex;
    align-items:center; justify-content:center; line-height:1;
  }
  #profile-btn.inco {
    padding:0 9px 0 7px; background:var(--accent-soft); color:var(--accent);
    font-size:11.5px; font-weight:600;
  }
  .omni-wrap {
    flex:1 1 auto; min-width:160px; height:34px; border-radius:17px; margin:0 4px;
    background:var(--omni); border:1.5px solid transparent;
    display:flex; align-items:center; gap:2px; padding:0 6px 0 6px;
    transition:background-color .15s ease, border-color .15s ease, box-shadow .15s ease;
  }
  .omni-wrap:hover { background:var(--hover); }
  .omni-wrap:focus-within {
    background:var(--tb); border-color:var(--accent);
    box-shadow:0 0 0 2px var(--accent-soft), 0 2px 8px rgba(0,0,0,.12);
  }
  #lock {
    font-size:11.5px; height:24px; padding:0 7px; border-radius:12px; color:var(--fg);
    flex:0 0 auto; white-space:nowrap; display:flex; align-items:center; gap:5px;
    border:0; background:transparent; cursor:pointer; font-family:inherit;
    transition:background-color .12s ease;
  }
  #lock:hover { background:var(--hover); }
  #lock.empty { display:none; }
  #lock.ok { width:26px; padding:0; justify-content:center; color:var(--fg2); }
  #lock.ok-pill { width:auto; padding:0 8px; background:var(--hover); color:var(--fg); font-weight:500; }
  #lock.warn { background:var(--warn-bg); color:var(--warn-fg); font-weight:500; }
  #lock.bad { background:rgba(217,48,37,.16); color:var(--danger); font-weight:600; }
  #omni {
    flex:1 1 auto; min-width:0; height:100%; border:0; background:transparent;
    color:var(--fg); padding:0 6px; font:13px system-ui,"Segoe UI",Roboto,Arial,sans-serif; outline:none;
  }
  #omni::placeholder { color:var(--fg2); }
  .pill-badge {
    font-size:11px; height:24px; padding:0 8px; border-radius:12px; background:var(--hover);
    color:var(--fg2); flex:0 0 auto; white-space:nowrap; display:none; border:0; cursor:pointer;
  }
  .pill-badge.on { display:inline-flex; align-items:center; gap:4px; }
  .pill-badge.paused { background:var(--warn-bg); color:var(--warn-fg); }
  #zoom-pill { color:var(--accent); font-weight:500; }
  #translate-btn.on { color:var(--accent); background:var(--accent-soft); }
  #translate-pop { top:82px; right:116px; width:304px; padding:12px 14px; z-index:13; }
  #star { width:26px; height:26px; }
  .pop {
    position:absolute; background:var(--tb); border:1px solid var(--bord);
    border-radius:14px; box-shadow:0 12px 32px rgba(0,0,0,.22), 0 2px 8px rgba(0,0,0,.10);
    display:none; z-index:10; color:var(--fg);
  }
  /* Menus and popups ease in when they open (closing stays instant, like Chrome). */
  @keyframes rc-pop-in { from { opacity:0; transform:translateY(-4px) scale(.98); } }
  .pop.open { display:block; animation:rc-pop-in .12s cubic-bezier(.2,.8,.2,1); }
  @keyframes rc-fade-in { from { opacity:0; } }
  #menu-panel { top:86px; right:8px; width:280px; max-height:calc(100vh - 96px); overflow:auto; padding:6px 0; z-index:12; }
  #menu-sub { top:86px; min-width:252px; max-width:300px; max-height:calc(100vh - 96px); overflow:auto; padding:6px 0; z-index:13; }
  .menu-item.has-sub.sub-on { background:var(--hover); }
  .menu-sub-arr { color:var(--fg2); font-size:13px; margin-left:auto; padding-left:10px; }
  #bm-folder-drop { min-width:236px; max-width:300px; max-height:calc(100vh - 126px); overflow:auto; padding:6px 0; z-index:14; }
  #bm-menu { min-width:220px; padding:6px 0; z-index:16; }
  #bm-edit-pop { width:310px; padding:14px 16px; z-index:17; }
  #clear-modal {
    position:fixed; inset:0; background:rgba(0,0,0,.44); display:none;
    align-items:center; justify-content:center; z-index:30;
  }
  #clear-modal.open { display:flex; animation:rc-fade-in .14s ease-out; }
  .cd-card {
    width:min(440px,92vw); background:var(--tb); color:var(--fg); border:1px solid var(--bord);
    border-radius:14px; box-shadow:0 12px 34px rgba(0,0,0,.35); padding:18px 20px;
    display:flex; flex-direction:column; gap:12px;
  }
  .cd-head { display:flex; align-items:center; justify-content:space-between; font-size:16px; font-weight:500; }
  .cd-chk {
    display:flex; align-items:flex-start; gap:10px; padding:8px 10px; border-radius:10px;
    background:var(--omni); cursor:pointer;
  }
  .cd-chk:hover { background:var(--hover); }
  .cd-chk input { accent-color:var(--accent); margin-top:2px; transform:scale(1.1); cursor:pointer; }
  .cd-chk b { display:block; font-size:13px; font-weight:500; }
  .cd-chk span { display:block; font-size:11.5px; color:var(--fg2); }
  @keyframes rc-dlspin { to { transform:rotate(360deg); } }
  .dl-ring-ind { transform-origin:12px 12px; animation:rc-dlspin .9s linear infinite; }
  #profile-pop { top:86px; right:40px; width:292px; max-height:calc(100vh - 96px); overflow:auto; padding:10px 0; z-index:13; }
  #tab-search { top:42px; left:8px; width:340px; padding:10px; z-index:15; }
  #tab-hover {
    position:absolute; top:40px; left:8px; width:256px; background:var(--tb);
    border:1px solid var(--bord); border-radius:12px; color:var(--fg);
    box-shadow:0 10px 26px rgba(0,0,0,.22), 0 2px 6px rgba(0,0,0,.10);
    padding:0; overflow:hidden; z-index:15; pointer-events:none; display:none;
  }
  #tab-hover.open { display:block; }
  .th-body { padding:9px 11px; }
  .th-thumb {
    width:100%; height:132px; background:var(--omni); border-top:1px solid var(--bord);
    display:flex; align-items:center; justify-content:center; overflow:hidden;
  }
  .th-img { width:100%; height:100%; object-fit:cover; object-position:top center; display:block; }
  .th-ph { display:flex; flex-direction:column; align-items:center; gap:5px; font-size:11px; color:var(--fg2); text-align:center; padding:8px; }
  .tab.dragging.tear { opacity:.24; }
  .th-grp { display:inline-flex; align-items:center; gap:5px; font-size:10.5px; font-weight:600; color:var(--fg2); margin-bottom:4px; }
  .th-gdot { width:8px; height:8px; border-radius:50%; flex:0 0 auto; }
  .th-title {
    font-size:12.5px; font-weight:600; line-height:1.35; color:var(--fg);
    display:-webkit-box; -webkit-line-clamp:2; -webkit-box-orient:vertical; overflow:hidden;
  }
  .th-url {
    font-size:11px; color:var(--fg2); margin-top:3px;
    white-space:nowrap; overflow:hidden; text-overflow:ellipsis;
    display:flex; align-items:center; gap:5px;
  }
  .th-foot {
    margin-top:7px; padding-top:6px; border-top:1px solid var(--bord);
    font-size:11px; color:var(--fg2); display:flex; align-items:center; justify-content:space-between; gap:6px;
  }
  .th-pill {
    font-size:10.5px; padding:1px 6px; border-radius:9px;
    background:var(--accent-soft); color:var(--accent); font-weight:600; flex:0 0 auto;
  }
  .th-pill.warn { background:var(--warn-bg); color:var(--warn-fg); }
  #media-btn { display:none; position:relative; }
  #media-btn.show { display:flex; }
  #media-btn.pip-on { color:var(--accent); }
  #media-pop { top:86px; right:124px; width:340px; max-height:calc(100vh - 96px); overflow:auto; padding:10px 12px; z-index:13; }
  .mc-head { display:flex; align-items:center; justify-content:space-between; margin-bottom:8px; }
  .mc-head h4 { margin:0; font-size:12.5px; font-weight:600; color:var(--fg); }
  .mc-card {
    border:1px solid var(--bord); border-radius:11px; background:var(--omni);
    padding:9px 10px; margin-bottom:8px; display:flex; flex-direction:column; gap:7px;
  }
  .mc-card:last-child { margin-bottom:0; }
  .mc-top { display:flex; align-items:center; gap:9px; cursor:pointer; }
  .mc-ico {
    width:32px; height:32px; border-radius:8px; background:var(--tb); border:1px solid var(--bord);
    display:flex; align-items:center; justify-content:center; flex:0 0 auto; color:var(--fg2); overflow:hidden;
  }
  .mc-ico img { width:18px; height:18px; object-fit:contain; }
  .mc-meta { flex:1 1 auto; min-width:0; }
  .mc-title { font-size:12.5px; font-weight:600; white-space:nowrap; overflow:hidden; text-overflow:ellipsis; }
  .mc-sub { font-size:11px; color:var(--fg2); white-space:nowrap; overflow:hidden; text-overflow:ellipsis; }
  .mc-bar { width:100%; height:3px; border-radius:2px; background:var(--bord); overflow:hidden; }
  .mc-bar > i { display:block; height:100%; background:var(--accent); border-radius:2px; }
  .mc-time { display:flex; justify-content:space-between; font-size:10.5px; color:var(--fg2); font-variant-numeric:tabular-nums; }
  .mc-ctrls { display:flex; align-items:center; gap:4px; }
  .mc-btn {
    height:28px; min-width:28px; padding:0 8px; border:0; border-radius:14px;
    background:var(--tb); color:var(--fg); cursor:pointer; display:inline-flex;
    align-items:center; justify-content:center; gap:4px; font-size:11px; font-family:inherit;
    transition:background-color .12s ease, color .12s ease;
  }
  .mc-btn:hover { background:var(--hover); }
  .mc-btn.pri { background:var(--accent); color:var(--accent-fg); }
  .mc-btn.on { background:var(--accent-soft); color:var(--accent); font-weight:600; }
  #pinned-exts { display:none; align-items:center; gap:2px; flex:0 0 auto; }
  #pinned-exts.show { display:flex; }
  .ext-pin-item {
    width:28px; height:28px; border:0; border-radius:50%; background:transparent;
    color:var(--fg); cursor:pointer; display:inline-flex; align-items:center; justify-content:center;
    padding:0; font-family:inherit; transition:background-color .12s ease;
  }
  .ext-pin-item:hover { background:var(--hover); }
  .ext-mono {
    width:20px; height:20px; border-radius:6px; background:var(--accent-soft); color:var(--accent);
    font-size:11px; font-weight:700; display:inline-flex; align-items:center; justify-content:center;
  }
  .ext-pin-btn { min-width:26px; padding:3px 5px; display:inline-flex; align-items:center; justify-content:center; }
  .ext-pin-btn.on { background:var(--accent-soft); color:var(--accent); }
  #ext-drop { top:86px; right:104px; width:310px; max-height:calc(100vh - 96px); overflow:auto; padding:8px 0; z-index:12; }
  #dl-drop { top:86px; right:72px; width:364px; max-height:calc(100vh - 96px); overflow:auto; padding:8px 0; z-index:12; }
  #site-info { top:86px; left:118px; width:336px; max-height:calc(100vh - 96px); overflow:auto; padding:10px 0 8px; z-index:13; }
  .si-head { display:flex; align-items:center; justify-content:space-between; gap:8px; padding:2px 14px 8px; border-bottom:1px solid var(--bord); }
  .si-host { font-weight:600; font-size:13px; overflow:hidden; text-overflow:ellipsis; white-space:nowrap; }
  .si-conn { padding:10px 14px; display:flex; flex-direction:column; gap:5px; }
  .si-title { font-weight:600; font-size:12.5px; display:flex; align-items:center; gap:6px; }
  .si-title.ok { color:var(--ok-fg); }
  .si-title.warn { color:var(--warn-fg); }
  .si-title.bad { color:var(--danger); }
  .si-desc { color:var(--fg2); font-size:11.5px; line-height:1.4; }
  .si-cert { font-size:11.5px; color:var(--fg2); }
  .si-cert summary { cursor:pointer; color:var(--accent); font-weight:500; padding:2px 0; }
  .si-perm-head { display:flex; align-items:center; justify-content:space-between; padding:6px 14px 4px; }
  .si-perm-head h4 { margin:0; }
  .si-perm-row { display:flex; align-items:center; justify-content:space-between; gap:8px; padding:5px 14px; }
  .si-perm-lbl { display:flex; align-items:center; gap:7px; font-size:12px; }
  .si-sel { padding:2px 6px; font-size:11.5px; height:26px; min-width:116px; }
  #star-pop { width:300px; top:82px; right:116px; padding:12px 14px; }
  .bp-title { font-weight:600; font-size:13.5px; margin-bottom:10px; }
  .bp-row { display:flex; align-items:center; gap:8px; margin-bottom:8px; }
  .bp-row label { width:48px; font-size:12px; color:var(--fg2); flex:0 0 auto; }
  .bp-row .inline-input, .bp-row select { flex:1 1 auto; width:auto; height:28px; }
  .bp-acts { display:flex; justify-content:flex-end; gap:8px; margin-top:10px; }
  #nav-menu { width:246px; top:82px; z-index:15; padding:6px 0; }
  #nav-menu .mi { overflow:hidden; text-overflow:ellipsis; white-space:nowrap; }
  .acct-act { border:0; background:transparent; color:var(--fg2); cursor:pointer; font-size:12px; padding:2px 5px; border-radius:4px; }
  .acct-act:hover { background:var(--hover); color:var(--fg); }
  .acct-act.del:hover { color:var(--danger); }
  #shield-pop { width:332px; top:82px; right:148px; padding:12px 14px; max-height:calc(100vh - 96px); overflow:auto; }
  .sh-head { display:flex; align-items:center; justify-content:space-between; gap:8px; padding-bottom:8px; border-bottom:1px solid var(--bord); }
  .sh-stat { font-size:20px; font-weight:600; color:var(--accent); margin:10px 0 2px; }
  .sh-sub { color:var(--fg2); font-size:11.5px; margin-bottom:8px; }
  .sh-doms { max-height:160px; overflow:auto; border:1px solid var(--bord); border-radius:8px; background:var(--omni); margin:8px 0; }
  .sh-dom { display:flex; justify-content:space-between; gap:8px; padding:5px 10px; font-size:12px; border-bottom:1px solid var(--bord); }
  .sh-dom:last-child { border-bottom:0; }
  .sh-dom span:last-child { color:var(--fg2); font-variant-numeric:tabular-nums; }
  #omni-drop {
    position:fixed; top:82px; left:172px; width:480px; max-height:360px; overflow:auto;
    background:var(--tb); border:1px solid var(--bord); border-radius:14px;
    box-shadow:0 12px 32px rgba(0,0,0,.22), 0 2px 8px rgba(0,0,0,.10); padding:6px 0; display:none; z-index:11;
  }
  #omni-drop.open { display:block; }
  .sug-item {
    display:flex; align-items:center; gap:10px; padding:8px 12px; margin:1px 6px; border-radius:9px;
    cursor:pointer; color:var(--fg); transition:background-color .1s ease;
  }
  .sug-item:hover, .sug-item.sel { background:var(--hover); }
  .sug-kind {
    width:26px; height:26px; border-radius:50%; background:var(--omni); color:var(--fg2);
    flex:0 0 auto; display:flex; align-items:center; justify-content:center;
  }
  .sug-item.sel .sug-kind, .sug-item:hover .sug-kind { background:var(--accent-soft); color:var(--accent); }
  .sug-title { font-weight:500; overflow:hidden; text-overflow:ellipsis; white-space:nowrap;
    max-width:240px; }
  .sug-title mark, .sug-url mark { background:transparent; color:var(--accent); font-weight:700; }
  .sug-hint { color:var(--accent); font-size:11px; font-weight:600; flex:0 0 auto; white-space:nowrap; }
  .sug-url { color:var(--fg2); font-size:11.5px; overflow:hidden; text-overflow:ellipsis; white-space:nowrap; flex:1 1 auto; }
  h4 { margin:8px 14px 5px; color:var(--fg2); font-size:11px; font-weight:600; text-transform:uppercase; letter-spacing:.5px; }
  .row { display:flex; align-items:center; gap:9px; padding:7px 12px; margin:1px 6px; border-radius:8px; color:var(--fg); cursor:default; }
  .row:hover { background:var(--hover); }
  .row .grow { flex:1 1 auto; overflow:hidden; white-space:nowrap; text-overflow:ellipsis; }
  .row .act {
    color:var(--fg2); font-size:14px; flex:0 0 auto; width:20px; height:20px;
    border-radius:50%; display:flex; align-items:center; justify-content:center; cursor:pointer;
  }
  .row .act:hover { background:var(--hover); color:var(--fg); }
  .row.current { font-weight:600; background:var(--accent-soft); color:var(--accent); }
  .row.inco { color:var(--accent); }
  .switch { margin-left:auto; display:flex; align-items:center; cursor:pointer; }
  .switch input {
    appearance:none; -webkit-appearance:none; position:relative;
    width:34px; height:20px; border-radius:10px; background:var(--bord);
    margin:0; cursor:pointer; flex:0 0 auto; transition:background-color .16s ease;
  }
  .switch input::after {
    content:''; position:absolute; top:3px; left:3px; width:14px; height:14px; border-radius:50%;
    background:var(--tb); box-shadow:0 1px 2px rgba(0,0,0,.22); transition:transform .16s ease;
  }
  .switch input:checked { background:var(--accent); }
  .switch input:checked::after { transform:translateX(14px); background:var(--accent-fg); }
  .mi-ic {
    width:18px; height:18px; display:inline-flex; align-items:center; justify-content:center;
    color:var(--fg2); flex:0 0 auto;
  }
  .ext-ic {
    width:26px; height:26px; border-radius:8px; background:var(--accent-soft); color:var(--accent);
    display:inline-flex; align-items:center; justify-content:center; flex:0 0 auto;
  }
  .pp-hero {
    margin:2px 10px 8px; padding:12px; border-radius:12px; background:var(--omni);
    border:1px solid var(--bord); display:flex; flex-direction:column; gap:10px;
  }
  .pp-hero-top { display:flex; align-items:center; gap:10px; min-width:0; }
  .inline-input {
    width:170px; height:28px; border:1px solid var(--bord); border-radius:8px; background:var(--omni);
    color:var(--fg); padding:0 9px; font:12px system-ui,sans-serif; outline:none;
  }
  .inline-input:focus { border-color:var(--accent); }
  .btn {
    border:1px solid var(--bord); background:var(--omni); color:var(--fg); border-radius:8px;
    padding:4px 10px; font:12px system-ui,sans-serif; cursor:pointer;
  }
  .btn:hover { background:var(--hover); }
  .btn.pri { background:var(--accent); color:var(--accent-fg); border-color:var(--accent); font-weight:500; }
  .btn.danger { color:var(--danger); border-color:var(--danger); }
  select.btn { background:var(--omni); color:var(--fg); }
  select.btn option { background:var(--tb); color:var(--fg); }
  .panel-foot { display:flex; gap:6px; padding:8px 14px; }
  .zoomrow { display:flex; align-items:center; gap:6px; padding:6px 14px; }
  .zbtn {
    width:28px; height:28px; border:0; border-radius:50%; background:transparent;
    color:var(--fg); font-size:15px; cursor:pointer; display:flex; align-items:center; justify-content:center;
  }
  .zbtn:hover { background:var(--hover); }
  .zval { border:0; background:transparent; color:var(--fg); font:600 12px system-ui,sans-serif; cursor:pointer; padding:2px 8px; }
  .zval:hover { background:var(--hover); border-radius:6px; }
  .zsep { width:1px; height:20px; background:var(--bord); margin:0 4px; }
  .menu-item {
    display:flex; align-items:center; justify-content:space-between; gap:10px;
    padding:7px 10px; margin:1px 6px; border-radius:8px; color:var(--fg); cursor:pointer;
    transition:background-color .1s ease;
  }
  .menu-item:hover { background:var(--hover); }
  .menu-item.disabled { opacity:.45; pointer-events:none; cursor:default; }
  .kbd { color:var(--fg2); font-size:11px; font-family:ui-monospace,Consolas,monospace; }
  .sep { height:1px; background:var(--bord); margin:6px 10px; }
  .swatches { display:flex; flex-wrap:wrap; align-items:center; gap:7px; padding:6px 14px 8px; }
  .swatch {
    width:22px; height:22px; border-radius:50%; border:2px solid transparent; cursor:pointer;
    display:inline-flex; align-items:center; justify-content:center; padding:0;
    box-shadow:inset 0 0 0 1px rgba(0,0,0,.18); transition:transform .1s ease;
  }
  .swatch:hover { transform:scale(1.12); }
  .swatch.on { border-color:var(--fg); box-shadow:0 0 0 2px var(--tb), 0 0 0 4px var(--accent); }
  .swatch-pick {
    width:24px; height:24px; border:1px solid var(--bord); border-radius:50%;
    padding:0; background:transparent; cursor:pointer; overflow:hidden;
  }
  .swatch-pick::-webkit-color-swatch-wrapper { padding:0; }
  .swatch-pick::-webkit-color-swatch { border:0; border-radius:50%; }
  #tab-menu { min-width:210px; padding:6px 0; z-index:13; }
  .mi { padding:7px 10px; margin:1px 6px; border-radius:8px; color:var(--fg); cursor:default; white-space:nowrap; display:flex; align-items:center; gap:8px; }
  .mi:hover { background:var(--hover); }
  .ext-sub { font-size:11.5px; color:var(--fg2); padding:6px 14px; line-height:1.4; }
  .dl-head { display:flex; align-items:center; justify-content:space-between; padding:6px 14px 8px; border-bottom:1px solid var(--bord); }
  .dl-head b { font-size:13px; }
  .dl-item { padding:9px 14px; border-bottom:1px solid var(--bord); display:flex; flex-direction:column; gap:5px; }
  .dl-item:hover { background:var(--hover); }
  .dl-top { display:flex; align-items:center; gap:6px; }
  .dl-name { flex:1 1 auto; font-weight:500; overflow:hidden; text-overflow:ellipsis; white-space:nowrap; }
  .dl-st { font-size:10.5px; padding:1px 7px; border-radius:9px; background:var(--omni); color:var(--fg2); flex:0 0 auto; }
  .dl-st.prog { background:var(--accent-soft); color:var(--accent); }
  .dl-st.ok { background:var(--ok-bg); color:var(--ok-fg); }
  .dl-st.err { background:rgba(217,48,37,.16); color:var(--danger); }
  .dl-meta { font-size:11px; color:var(--fg2); display:flex; justify-content:space-between; }
  .dl-prog { width:100%; height:4px; background:var(--omni); border-radius:2px; overflow:hidden; }
  .dl-bar { height:100%; background:var(--accent); transition:width .18s linear; }
  .dl-acts { display:flex; gap:6px; flex-wrap:wrap; }
  .dl-acts .btn { padding:2px 8px; font-size:11px; border-radius:10px; }
  .chip {
    display:inline-flex; align-items:center; gap:5px; height:26px; max-width:200px;
    padding:0 10px 0 8px; margin:0 1px 0 2px; border-radius:13px; cursor:pointer;
    font:12px system-ui,"Segoe UI",Roboto,Arial,sans-serif; white-space:nowrap;
    border:1px solid transparent; flex:0 0 auto; align-self:center;
  }
  .chip:hover { background:var(--hover); }
  .chip .gd { width:10px; height:10px; border-radius:50%; flex:0 0 auto; box-shadow:inset 0 0 0 1px rgba(0,0,0,.12); }
  .chip .gn { font-weight:500; color:var(--fg); overflow:hidden; text-overflow:ellipsis; max-width:120px; }
  .chip .gct { color:var(--fg2); font-size:9px; margin-left:2px; }
  .tab.grp { box-shadow: inset 0 2px 0 0 var(--gc, var(--accent)); }
  .tab.split-pane { box-shadow: inset 0 -2px 0 0 var(--accent); }
  .tab.dragging { opacity:.42; }
  .tab.drop-before::before, .tab.drop-after::after {
    content:''; position:absolute; top:4px; bottom:4px; width:3px; border-radius:2px;
    background:var(--accent); z-index:4; pointer-events:none;
  }
  .tab.drop-before::before { left:-2px; }
  .tab.drop-after::after { right:-2px; }
  .chip.drop-target { background:var(--accent-soft); border-color:var(--accent); }
  body.vtabs #tabs { display:none; }
  body.vtabs #menu-panel, body.vtabs #menu-sub, body.vtabs #profile-pop, body.vtabs #ext-drop, body.vtabs #dl-drop, body.vtabs #site-info,
  body.vtabs #star-pop, body.vtabs #nav-menu, body.vtabs #shield-pop,
  body.vtabs #omni-drop, body.vtabs #tab-search { top:48px; }
  body.vtabs #menu-panel, body.vtabs #menu-sub, body.vtabs #profile-pop, body.vtabs #ext-drop, body.vtabs #dl-drop,
  body.vtabs #site-info, body.vtabs #shield-pop { max-height:calc(100vh - 58px); }
  #bmbar {
    display:none; align-items:center; gap:4px; height:32px; padding:0 10px;
    background:var(--tb); border-bottom:1px solid var(--bord); overflow-x:auto; scrollbar-width:none;
  }
  #bmbar::-webkit-scrollbar { display:none; }
  body.has-bmbar #bmbar { display:flex; }
  body.has-bmbar #menu-panel, body.has-bmbar #menu-sub, body.has-bmbar #profile-pop, body.has-bmbar #ext-drop, body.has-bmbar #dl-drop,
  body.has-bmbar #site-info, body.has-bmbar #star-pop, body.has-bmbar #nav-menu,
  body.has-bmbar #shield-pop, body.has-bmbar #omni-drop, body.has-bmbar #qr-pop { top:118px; }
  body.vtabs.has-bmbar #menu-panel, body.vtabs.has-bmbar #menu-sub, body.vtabs.has-bmbar #profile-pop, body.vtabs.has-bmbar #ext-drop, body.vtabs.has-bmbar #dl-drop,
  body.vtabs.has-bmbar #site-info, body.vtabs.has-bmbar #star-pop, body.vtabs.has-bmbar #nav-menu,
  body.vtabs.has-bmbar #shield-pop, body.vtabs.has-bmbar #omni-drop, body.vtabs.has-bmbar #qr-pop { top:80px; }
  #app-head, #app-open-browser { display:none; }
  body.app-mode #tabs, body.app-mode #bmbar, body.app-mode #vtabs-btn, body.app-mode #home,
  body.app-mode #omni-wrap, body.app-mode #media-btn, body.app-mode #split-btn,
  body.app-mode #pinned-exts, body.app-mode #extensions, body.app-mode #downloads,
  body.app-mode #side-panel-btn, body.app-mode .tb-sep, body.app-mode #profile-btn { display:none !important; }
  body.app-mode #bar { height:38px; padding:0 0 0 8px; gap:4px; background:var(--strip); }
  body.app-mode #win-ctrls-v { display:flex; height:38px; margin:0 0 0 4px; }
  body.app-mode #app-head { display:flex; align-items:center; gap:7px; flex:1 1 auto; min-width:0; padding:0 8px; }
  body.app-mode #app-open-browser { display:inline-flex; }
  body.app-mode #menu-panel, body.app-mode #menu-sub, body.app-mode #qr-pop { top:42px; max-height:calc(100vh - 52px); }
  #app-fav { width:16px; height:16px; display:inline-flex; align-items:center; justify-content:center; flex:0 0 auto; }
  #app-fav img { width:16px; height:16px; border-radius:3px; object-fit:contain; }
  #app-title { font-weight:600; font-size:12.5px; white-space:nowrap; overflow:hidden; text-overflow:ellipsis; }
  #app-host { font-size:11px; color:var(--fg2); background:var(--hover); padding:2px 7px; border-radius:99px; white-space:nowrap; flex:0 0 auto; }
  .bm-chip {
    display:inline-flex; align-items:center; gap:5px; height:24px; max-width:170px;
    padding:0 9px; border-radius:12px; border:0; background:transparent; color:var(--fg);
    font:12px system-ui,sans-serif; cursor:pointer; flex:0 0 auto; white-space:nowrap;
    overflow:hidden; text-overflow:ellipsis;
  }
  .bm-chip:hover { background:var(--hover); }
  .bm-chip.bm-sgrp {
    background:var(--hover); font-weight:500; padding:0 9px; gap:6px;
  }
  .bm-chip.bm-sgrp .sgd { width:8px; height:8px; border-radius:50%; flex:0 0 auto; }
  .bm-chip.more { margin-left:auto; color:var(--fg2); }
  #omni-menu { width:220px; padding:6px 0; z-index:16; }
  #qr-pop { top:86px; right:116px; width:292px; padding:14px; z-index:15; }
  .qr-box {
    width:208px; height:208px; margin:10px auto; background:#fff; border:1px solid var(--bord);
    border-radius:12px; padding:8px; display:flex; align-items:center; justify-content:center;
  }
  .qr-box svg { width:100%; height:100%; display:block; }
  #dl-danger-modal {
    position:fixed; inset:0; background:rgba(0,0,0,.42); display:none;
    align-items:center; justify-content:center; z-index:30;
  }
  #dl-danger-modal.open { display:flex; animation:rc-fade-in .14s ease-out; }
  .dlm-card {
    width:min(420px,90vw); background:var(--tb); color:var(--fg); border:1px solid var(--bord);
    border-radius:14px; box-shadow:0 12px 34px rgba(0,0,0,.35); padding:18px 20px;
    display:flex; flex-direction:column; gap:10px;
  }
  .dlm-title { font-size:15px; font-weight:600; color:var(--danger); display:flex; align-items:center; gap:8px; }
  .dlm-file { font-weight:600; word-break:break-all; font-size:13px; }
  .dlm-desc { font-size:12.5px; color:var(--fg2); line-height:1.45; }
  .dlm-acts { display:flex; justify-content:flex-end; gap:8px; margin-top:6px; }
  #tab-search {
    top:38px; right:8px; width:360px; max-height:calc(100vh - 48px); overflow:auto;
    padding:0; z-index:14;
  }
  #tab-search .ts-head { padding:10px 12px; border-bottom:1px solid var(--bord); position:sticky; top:0; background:var(--tb); }
  #tab-search .ts-input {
    width:100%; height:32px; border:1px solid var(--bord); background:var(--omni); color:var(--fg);
    border-radius:16px; padding:0 14px; font:13px system-ui,sans-serif; outline:none;
  }
  #tab-search .ts-input:focus { border-color:var(--accent); }
  #tab-search .ts-sec { padding:8px 14px 4px; font-size:11px; font-weight:600; color:var(--fg2); text-transform:uppercase; letter-spacing:.5px; }
  #tab-search .ts-item { display:flex; align-items:center; gap:10px; padding:8px 12px; margin:1px 6px; border-radius:9px; cursor:pointer; }
  #tab-search .ts-item:hover, #tab-search .ts-item.sel { background:var(--hover); }
  #tab-search .ts-ic {
    width:26px; height:26px; border-radius:7px; background:var(--omni); color:var(--fg2);
    display:inline-flex; align-items:center; justify-content:center; flex:0 0 auto;
  }
  #tab-search .ts-item.sel .ts-ic, #tab-search .ts-item:hover .ts-ic { background:var(--accent-soft); color:var(--accent); }
  #tab-search .ts-item .ti { font-weight:500; overflow:hidden; text-overflow:ellipsis; white-space:nowrap; }
  #tab-search .ts-item .tu { color:var(--fg2); font-size:11px; overflow:hidden; text-overflow:ellipsis; white-space:nowrap; }
  #tab-search .ts-empty { padding:24px; text-align:center; color:var(--fg2); }
  .sw-row { display:flex; gap:6px; padding:6px 14px; }
  .swatch-mini { width:18px; height:18px; border-radius:50%; border:2px solid transparent; cursor:pointer; padding:0; box-shadow:inset 0 0 0 1px rgba(0,0,0,.12); }
  .swatch-mini.on { border-color:var(--fg); }
  .gname { width:calc(100% - 28px); height:26px; border:1px solid var(--bord); border-radius:8px; background:var(--omni); color:var(--fg); padding:0 8px; font:12px system-ui,sans-serif; outline:none; margin:4px 14px 6px; }
  #status-bubble {
    position:fixed; left:0; bottom:0; max-width:42vw; padding:3px 12px 4px 10px;
    background:var(--tb); color:var(--fg); border-top:1px solid var(--bord);
    border-right:1px solid var(--bord); border-radius:0 8px 0 0;
    box-shadow:0 -1px 6px rgba(0,0,0,.10);
    font:12px system-ui,"Segoe UI",Roboto,Arial,sans-serif;
    white-space:nowrap; overflow:hidden; text-overflow:ellipsis; display:none;
    z-index:9; pointer-events:none;
  }
  #status-bubble.on { display:block; }
</style></head>
<body>
  <div class="win-rz rz-n" data-rz="n"></div>
  <div class="win-rz rz-nw" data-rz="nw"></div>
  <div class="win-rz rz-ne" data-rz="ne"></div>
  <div class="win-rz rz-w" data-rz="w"></div>
  <div class="win-rz rz-e" data-rz="e"></div>
  <div id="tabs">
    <button id="ws-btn" title="Switch workspace"><span class="ws-dot" id="ws-dot"></span><span class="ws-lbl" id="ws-lbl">General</span></button>
    <button id="tab-search-btn" title="Search tabs (Ctrl+Shift+A)"><svg width="16" height="16" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><path d="M6 9l6 6 6-6"/></svg></button>
    <button id="tabs-prev" class="tab-scroll" title="Scroll tabs left">&lsaquo;</button>
    <div id="strip"></div>
    <button id="tabs-next" class="tab-scroll" title="Scroll tabs right">&rsaquo;</button>
    <button id="newtab" title="New tab (Ctrl+T)"><svg width="18" height="18" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round"><path d="M12 5v14M5 12h14"/></svg></button>
    <div class="win-drag-space" id="win-drag-space"></div>
    <div class="win-ctrls" id="win-ctrls">
      <button class="win-btn" data-wc="min" title="Minimize" aria-label="Minimize"></button>
      <button class="win-btn" data-wc="max" title="Maximize" aria-label="Maximize"></button>
      <button class="win-btn win-x" data-wc="close" title="Close" aria-label="Close"></button>
    </div>
  </div>
  <div id="bar">
    <button class="nav" id="vtabs-btn" title="Turn on vertical tabs"><svg width="18" height="18" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round"><rect x="3" y="4" width="18" height="16" rx="2"/><path d="M9 4v16"/></svg></button>
    <button id="ws-btn-v" title="Switch workspace"><span class="ws-dot" id="ws-dot-v"></span><span class="ws-lbl" id="ws-lbl-v">General</span></button>
    <button class="nav" id="back" title="Click to go back, hold to see history"><svg width="18" height="18" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><path d="M19 12H5"/><path d="M12 19l-7-7 7-7"/></svg></button>
    <button class="nav" id="forward" title="Click to go forward, hold to see history"><svg width="18" height="18" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><path d="M5 12h14"/><path d="M12 5l7 7-7 7"/></svg></button>
    <button class="nav" id="reload" title="Reload (Ctrl+R)"><svg width="17" height="17" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><path d="M21 12a9 9 0 1 1-2.64-6.36"/><path d="M21 3v6h-6"/></svg></button>
    <button class="nav" id="home" title="Home"><svg width="17" height="17" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.9" stroke-linecap="round" stroke-linejoin="round"><path d="M3 10.5L12 3l9 7.5V20a1 1 0 0 1-1 1h-5v-6H9v6H4a1 1 0 0 1-1-1z"/></svg></button>
    <div id="app-head"><span id="app-fav"></span><span id="app-title"></span><span id="app-host"></span></div>
    <div class="omni-wrap" id="omni-wrap">
      <button type="button" id="lock" class="empty" aria-label="View site information"></button>
      <input id="omni" spellcheck="false" autocomplete="off" placeholder="Search Google or type a URL">
      <button id="ad-badge" class="pill-badge" title="Privacy Shield"></button>
      <button id="zoom-pill" class="pill-badge" title="Reset zoom (Ctrl+0)"></button>
      <button id="translate-btn" class="pill-badge" title="Translate this page"></button>
      <button class="nav" id="star" title="Bookmark this page"></button>
    </div>
    <button class="nav" id="media-btn" title="Control your music, videos, and more"></button>
    <button class="nav" id="split-btn" title="Split view with new tab"><svg width="18" height="18" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round"><rect x="3" y="4" width="18" height="16" rx="2"/><path d="M12 4v16"/></svg></button>
    <div id="pinned-exts"></div>
    <button class="nav" id="extensions" title="Chrome Extensions"><svg width="18" height="18" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.7" stroke-linecap="round" stroke-linejoin="round"><path d="M20.5 11H19V7a2 2 0 0 0-2-2h-4V3.5a2.5 2.5 0 0 0-5 0V5H4a2 2 0 0 0-2 2v3.8h1.5a2.7 2.7 0 0 1 0 5.4H2V20a2 2 0 0 0 2 2h3.8v-1.5a2.7 2.7 0 0 1 5.4 0V22H17a2 2 0 0 0 2-2v-4h1.5a2.5 2.5 0 0 0 0-5z"/></svg></button>
    <button class="nav" id="downloads" title="Downloads (Ctrl+J)"></button>
    <button class="nav" id="side-panel-btn" title="Show side panel"><svg width="18" height="18" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round"><rect x="3" y="4" width="18" height="16" rx="2"/><path d="M15 4v16"/></svg></button>
    <span class="tb-sep"></span>
    <button id="profile-btn" title="Profiles &amp; Google Account"></button>
    <button class="nav" id="menu" title="Customize and control rust-chrome"><svg width="18" height="18" viewBox="0 0 24 24" fill="currentColor"><circle cx="12" cy="5.5" r="1.7"/><circle cx="12" cy="12" r="1.7"/><circle cx="12" cy="18.5" r="1.7"/></svg></button>
    <button class="nav" id="app-open-browser" title="Open in rust-chrome"><svg width="16" height="16" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><path d="M14 4h6v6"/><path d="M10 14L20 4"/><path d="M20 14v5a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2V6a2 2 0 0 1 2-2h5"/></svg></button>
    <div class="win-ctrls" id="win-ctrls-v">
      <button class="win-btn" data-wc="min" title="Minimize" aria-label="Minimize"></button>
      <button class="win-btn" data-wc="max" title="Maximize" aria-label="Maximize"></button>
      <button class="win-btn win-x" data-wc="close" title="Close" aria-label="Close"></button>
    </div>
  </div>
  <div id="bmbar"></div>
  <div id="omni-drop"></div>
  <div id="omni-menu" class="pop"></div>
  <div id="qr-pop" class="pop"></div>
  <div id="dl-danger-modal"></div>
  <div id="clear-modal"></div>
  <div id="site-info" class="pop"></div>
  <div id="shield-pop" class="pop"></div>
  <div id="star-pop" class="pop"></div>
  <div id="translate-pop" class="pop"></div>
  <div id="pw-save-pop" class="pop"></div>
  <div id="addr-fill-pop" class="pop"></div>
  <div id="ws-pop" class="pop"></div>
  <div id="bm-folder-drop" class="pop"></div>
  <div id="bm-menu" class="pop"></div>
  <div id="bm-edit-pop" class="pop"></div>
  <div id="ext-drop" class="pop"></div>
  <div id="media-pop" class="pop"></div>
  <div id="dl-drop" class="pop"></div>
  <div id="profile-pop" class="pop"></div>
  <div id="menu-panel" class="pop"></div>
  <div id="menu-sub" class="pop"></div>
  <div id="tab-menu" class="pop"></div>
  <div id="tab-hover"></div>
  <div id="nav-menu" class="pop"></div>
  <div id="tab-search" class="pop"></div>
  <div id="status-bubble"></div>
<script>
  const strip = document.getElementById('strip');
  const omni = document.getElementById('omni');
  const omniWrap = document.getElementById('omni-wrap');
  const omniDrop = document.getElementById('omni-drop');
  const siteInfo = document.getElementById('site-info');
  const shieldPop = document.getElementById('shield-pop');
  const starPop = document.getElementById('star-pop');
  const translateBtn = document.getElementById('translate-btn');
  const translatePop = document.getElementById('translate-pop');
  const pwSavePop = document.getElementById('pw-save-pop');
  const addrFillPop = document.getElementById('addr-fill-pop');
  const wsPop = document.getElementById('ws-pop');
  const extDrop = document.getElementById('ext-drop');
  const mediaBtn = document.getElementById('media-btn');
  const mediaPop = document.getElementById('media-pop');
  const tabHover = document.getElementById('tab-hover');
  const dlDrop = document.getElementById('dl-drop');
  const profilePop = document.getElementById('profile-pop');
  const panel = document.getElementById('menu-panel');
  const menuSub = document.getElementById('menu-sub');
  const bmFolderDrop = document.getElementById('bm-folder-drop');
  const bmMenu = document.getElementById('bm-menu');
  const bmEditPop = document.getElementById('bm-edit-pop');
  const clearModal = document.getElementById('clear-modal');
  const SVG = {
    tune: '<svg width="15" height="15" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round"><path d="M4 7h10M18 7h2M14 5v4"/><path d="M4 17h2M10 17h10M6 15v4"/></svg>',
    warn: '<svg width="14" height="14" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><path d="M10.3 3.9L1.8 18a2 2 0 0 0 1.7 3h17a2 2 0 0 0 1.7-3L13.7 3.9a2 2 0 0 0-3.4 0z"/><path d="M12 9v4M12 17h.01"/></svg>',
    info: '<svg width="14" height="14" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round"><circle cx="12" cy="12" r="9"/><path d="M12 16v-4M12 8h.01"/></svg>',
    file: '<svg width="14" height="14" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><path d="M14 2H6a2 2 0 0 0-2 2v16a2 2 0 0 0 2 2h12a2 2 0 0 0 2-2V8z"/><path d="M14 2v6h6"/></svg>',
    ext: '<svg width="14" height="14" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><path d="M19 11h-1V7a2 2 0 0 0-2-2h-4V4a2 2 0 0 0-4 0v1H4a2 2 0 0 0-2 2v3h1a2 2 0 0 1 0 4H2v4a2 2 0 0 0 2 2h3v-1a2 2 0 0 1 4 0v1h5a2 2 0 0 0 2-2v-4h1a2 2 0 0 0 0-4z"/></svg>',
    globe: '<svg width="15" height="15" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.8" stroke-linecap="round"><circle cx="12" cy="12" r="9"/><path d="M3 12h18M12 3a14 14 0 0 1 0 18M12 3a14 14 0 0 0 0 18"/></svg>',
    search: '<svg width="15" height="15" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round"><circle cx="11" cy="11" r="7"/><path d="M20 20l-3.5-3.5"/></svg>',
    tabSwitch: '<svg width="15" height="15" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><rect x="3" y="5" width="18" height="14" rx="2"/><path d="M9 12h6M13 9l3 3-3 3"/></svg>',
    hist: '<svg width="15" height="15" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.9" stroke-linecap="round"><circle cx="12" cy="12" r="9"/><path d="M12 7v5l3 2"/></svg>',
    starOutline: '<svg width="16" height="16" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.9" stroke-linejoin="round"><path d="M12 2.5l2.9 6 6.6.9-4.8 4.6 1.2 6.5L12 17.4 6.1 20.5l1.2-6.5-4.8-4.6 6.6-.9z"/></svg>',
    starFill: '<svg width="16" height="16" viewBox="0 0 24 24" fill="currentColor"><path d="M12 2.5l2.9 6 6.6.9-4.8 4.6 1.2 6.5L12 17.4 6.1 20.5l1.2-6.5-4.8-4.6 6.6-.9z"/></svg>',
    shield: '<svg width="13" height="13" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><path d="M12 3l7 3v6c0 5-3.5 8.2-7 9.5C8.5 20.2 5 17 5 12V6l7-3z"/></svg>',
    dl: '<svg width="18" height="18" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><path d="M12 4v11"/><path d="M7.5 11.5L12 16l4.5-4.5"/><path d="M5 19.5h14"/></svg>',
    reload: '<svg width="17" height="17" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><path d="M21 12a9 9 0 1 1-2.64-6.36"/><path d="M21 3v6h-6"/></svg>',
    stop: '<svg width="16" height="16" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2.1" stroke-linecap="round"><path d="M6 6l12 12M18 6L6 18"/></svg>',
    closeX: '<svg width="12" height="12" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2.2" stroke-linecap="round"><path d="M6 6l12 12M18 6L6 18"/></svg>',
    volOn: '<svg width="14" height="14" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><path d="M11 5L6 9H3v6h3l5 4V5z"/><path d="M15.5 8.5a5 5 0 0 1 0 7"/></svg>',
    volOff: '<svg width="14" height="14" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><path d="M11 5L6 9H3v6h3l5 4V5z"/><path d="M22 9l-6 6M16 9l6 6"/></svg>',
    inco: '<svg width="15" height="15" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.9" stroke-linecap="round"><path d="M3 11h18M7 11l1.5-5h7L17 11"/><circle cx="8" cy="16.5" r="2.5"/><circle cx="16" cy="16.5" r="2.5"/><path d="M10.5 16.5h3"/></svg>',
    sleep: '<svg width="14" height="14" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round"><path d="M20 14.5A8 8 0 0 1 9.5 4a7 7 0 1 0 10.5 10.5z"/></svg>',
    settings: '<svg width="15" height="15" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.8" stroke-linecap="round"><circle cx="12" cy="12" r="3"/><path d="M19.4 15a1.6 1.6 0 0 0 .3 1.8l.1.1a2 2 0 1 1-2.8 2.8l-.1-.1a1.6 1.6 0 0 0-1.8-.3 1.6 1.6 0 0 0-1 1.5V21a2 2 0 0 1-4 0v-.1a1.6 1.6 0 0 0-1-1.5 1.6 1.6 0 0 0-1.8.3l-.1.1a2 2 0 1 1-2.8-2.8l.1-.1a1.6 1.6 0 0 0 .3-1.8 1.6 1.6 0 0 0-1.5-1H3a2 2 0 0 1 0-4h.1a1.6 1.6 0 0 0 1.5-1 1.6 1.6 0 0 0-.3-1.8l-.1-.1a2 2 0 1 1 2.8-2.8l.1.1a1.6 1.6 0 0 0 1.8.3H9a1.6 1.6 0 0 0 1-1.5V3a2 2 0 0 1 4 0v.1a1.6 1.6 0 0 0 1 1.5 1.6 1.6 0 0 0 1.8-.3l.1-.1a2 2 0 1 1 2.8 2.8l-.1.1a1.6 1.6 0 0 0-.3 1.8V9c.2.6.8 1 1.5 1H21a2 2 0 0 1 0 4h-.1c-.7 0-1.3.4-1.5 1z"/></svg>',
    newtab: '<svg width="15" height="15" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.9" stroke-linecap="round"><rect x="3" y="4" width="18" height="16" rx="2"/><path d="M3 9h18"/></svg>',
    folder: '<svg width="14" height="14" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.9" stroke-linecap="round" stroke-linejoin="round"><path d="M3 6a2 2 0 0 1 2-2h4l2 2h8a2 2 0 0 1 2 2v10a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2z"/></svg>',
    sync: '<svg width="14" height="14" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><path d="M21 12a9 9 0 0 0-15.5-6.36L3 8"/><path d="M3 3v5h5"/><path d="M3 12a9 9 0 0 0 15.5 6.36L21 16"/><path d="M16 16h5v5"/></svg>',
    pinLoc: '<svg width="14" height="14" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.9" stroke-linecap="round" stroke-linejoin="round"><path d="M12 21s-6-5.3-6-10a6 6 0 1 1 12 0c0 4.7-6 10-6 10z"/><circle cx="12" cy="11" r="2.2"/></svg>',
    winMin: '<svg width="11" height="11" viewBox="0 0 12 12" fill="none" stroke="currentColor" stroke-width="1.15"><path d="M1.5 6h9"/></svg>',
    winMax: '<svg width="11" height="11" viewBox="0 0 12 12" fill="none" stroke="currentColor" stroke-width="1.15"><rect x="1.75" y="1.75" width="8.5" height="8.5" rx="0.5"/></svg>',
    winRestore: '<svg width="11" height="11" viewBox="0 0 12 12" fill="none" stroke="currentColor" stroke-width="1.15"><rect x="1.5" y="3.5" width="7" height="7" rx="0.5"/><path d="M3.5 3.5V1.8h6.7v6.7H8.5"/></svg>',
    winClose: '<svg width="11" height="11" viewBox="0 0 12 12" fill="none" stroke="currentColor" stroke-width="1.2" stroke-linecap="round"><path d="M2 2l8 8M10 2l-8 8"/></svg>',
    cam: '<svg width="14" height="14" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.9" stroke-linecap="round" stroke-linejoin="round"><rect x="3" y="6" width="13" height="12" rx="2"/><path d="M16 10l5-3v10l-5-3z"/></svg>',
    mic: '<svg width="14" height="14" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.9" stroke-linecap="round" stroke-linejoin="round"><rect x="9" y="3" width="6" height="11" rx="3"/><path d="M5 11a7 7 0 0 0 14 0M12 18v3"/></svg>',
    bell: '<svg width="14" height="14" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.9" stroke-linecap="round" stroke-linejoin="round"><path d="M18 8a6 6 0 0 0-12 0c0 7-3 9-3 9h18s-3-2-3-9"/><path d="M10 21h4"/></svg>',
    clip: '<svg width="14" height="14" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.9" stroke-linecap="round" stroke-linejoin="round"><rect x="6" y="4" width="12" height="16" rx="2"/><path d="M9 4.5h6"/></svg>',
    sensor: '<svg width="14" height="14" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.9" stroke-linecap="round" stroke-linejoin="round"><rect x="7" y="2.5" width="10" height="19" rx="2"/><path d="M11 18h2"/></svg>',
    cookie: '<svg width="14" height="14" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.9" stroke-linecap="round" stroke-linejoin="round"><path d="M12 3a9 9 0 1 0 9 9 4 4 0 0 1-5-5 4 4 0 0 1-4-4z"/><circle cx="8.5" cy="10.5" r="1"/><circle cx="11" cy="15.5" r="1"/><circle cx="15" cy="13.5" r="1"/></svg>',
    lock: '<svg width="14" height="14" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.9" stroke-linecap="round" stroke-linejoin="round"><rect x="5" y="11" width="14" height="10" rx="2"/><path d="M8 11V7a4 4 0 0 1 8 0v4"/></svg>',
    ban: '<svg width="14" height="14" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round"><circle cx="12" cy="12" r="9"/><path d="M6 6l12 12"/></svg>',
    sparkle: '<svg width="14" height="14" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.9" stroke-linecap="round" stroke-linejoin="round"><path d="M12 3l2 5 5 2-5 2-2 5-2-5-5-2 5-2z"/></svg>',
    plus: '<svg width="14" height="14" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2.1" stroke-linecap="round"><path d="M12 5v14M5 12h14"/></svg>',
    win: '<svg width="14" height="14" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.9" stroke-linecap="round" stroke-linejoin="round"><rect x="3" y="4" width="18" height="16" rx="2"/><path d="M3 9h18"/></svg>',
    split: '<svg width="14" height="14" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.9" stroke-linecap="round"><rect x="3" y="4" width="18" height="16" rx="2"/><path d="M12 4v16"/></svg>',
    swap: '<svg width="14" height="14" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.9" stroke-linecap="round" stroke-linejoin="round"><path d="M7 7h12l-3-3M17 17H5l3 3"/></svg>',
    book: '<svg width="14" height="14" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.9" stroke-linecap="round" stroke-linejoin="round"><path d="M4 5.5A2.5 2.5 0 0 1 6.5 3H12v18H6.5A2.5 2.5 0 0 1 4 18.5z"/><path d="M20 5.5A2.5 2.5 0 0 0 17.5 3H12v18h5.5a2.5 2.5 0 0 0 2.5-2.5z"/></svg>',
    qr: '<svg width="14" height="14" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.9" stroke-linecap="round"><rect x="3" y="3" width="7" height="7" rx="1"/><rect x="14" y="3" width="7" height="7" rx="1"/><rect x="3" y="14" width="7" height="7" rx="1"/><path d="M14 14h3v3h-3zM18 18h3v3h-3zM18 14h3M14 19v2"/></svg>',
    moon: '<svg width="14" height="14" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.9" stroke-linecap="round"><path d="M20 14.5A8 8 0 0 1 9.5 4a7 7 0 1 0 10.5 10.5z"/></svg>',
    chart: '<svg width="14" height="14" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.9" stroke-linecap="round"><path d="M4 20V10M10 20V4M16 20v-7M22 20H2"/></svg>',
    trash: '<svg width="14" height="14" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.9" stroke-linecap="round" stroke-linejoin="round"><path d="M3 6h18M8 6V4h8v2M6 6l1 14h10l1-14"/></svg>',
    print: '<svg width="14" height="14" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.9" stroke-linecap="round" stroke-linejoin="round"><path d="M6 9V4h12v5"/><rect x="3" y="9" width="18" height="8" rx="2"/><path d="M6 14h12v6H6z"/></svg>',
    pin: '<svg width="14" height="14" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.9" stroke-linecap="round" stroke-linejoin="round"><path d="M12 17v5M9 4h6l-1 6 3 3H7l3-3z"/></svg>',
    edit: '<svg width="13" height="13" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><path d="M12 20h9"/><path d="M16.5 3.5a2.1 2.1 0 0 1 3 3L7 19l-4 1 1-4z"/></svg>',
    reopen: '<svg width="14" height="14" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><path d="M3 12a9 9 0 1 0 3-6.7L3 8"/><path d="M3 3v5h5"/></svg>',
    check: '<svg width="14" height="14" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2.2" stroke-linecap="round" stroke-linejoin="round"><path d="M5 13l4 4L19 7"/></svg>',
    full: '<svg width="15" height="15" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.9" stroke-linecap="round"><path d="M4 9V4h5M20 9V4h-5M4 15v5h5M20 15v5h-5"/></svg>',
    key: '<svg width="14" height="14" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.9" stroke-linecap="round" stroke-linejoin="round"><circle cx="7.5" cy="15.5" r="4.5"/><path d="M11 12l9.5-9.5M18 5l2 2M15.5 7.5l2 2"/></svg>',
    mediaNote: '<svg width="17" height="17" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.9" stroke-linecap="round" stroke-linejoin="round"><path d="M9 18V5l12-2v13"/><circle cx="6" cy="18" r="3"/><circle cx="18" cy="16" r="3"/></svg>',
    play: '<svg width="14" height="14" viewBox="0 0 24 24" fill="currentColor"><path d="M7 5v14l12-7z"/></svg>',
    pause: '<svg width="14" height="14" viewBox="0 0 24 24" fill="currentColor"><rect x="6" y="5" width="4" height="14" rx="1"/><rect x="14" y="5" width="4" height="14" rx="1"/></svg>',
    pip: '<svg width="14" height="14" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.9" stroke-linecap="round" stroke-linejoin="round"><rect x="2" y="4" width="20" height="15" rx="2"/><rect x="12" y="10" width="8" height="6" rx="1" fill="currentColor"/></svg>',
    back10: '<svg width="13" height="13" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><path d="M12 5V1L7 6l5 5V7a6 6 0 1 1-6 6"/></svg>',
    fwd10: '<svg width="13" height="13" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><path d="M12 5V1l5 5-5 5V7a6 6 0 1 0 6 6"/></svg>',
    translate: '<svg width="14" height="14" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.9" stroke-linecap="round" stroke-linejoin="round"><path d="M4 5h9M8.5 3v2M6 5c0 4.5 2.5 8 6.5 9.5M11.5 5c-1 3.5-3.5 6.5-7 8"/><path d="M13 20l4-10 4 10M14.3 17h5.4"/></svg>',
    guest: '<svg width="15" height="15" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.9" stroke-linecap="round" stroke-linejoin="round"><circle cx="12" cy="8.5" r="4"/><path d="M4.5 20a7.5 7.5 0 0 1 15 0"/></svg>',
    calc: '<svg width="15" height="15" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2.1" stroke-linecap="round"><path d="M5 9h14M5 15h14"/></svg>',
    app: '<svg width="14" height="14" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.9" stroke-linecap="round" stroke-linejoin="round"><rect x="3" y="4" width="18" height="15" rx="2"/><path d="M12 8v7M9 12l3 3 3-3"/></svg>',
  };
  function fallbackFavSvg(url, incognito) {
    const u = (url || '').toLowerCase();
    if (incognito && (!u || u === 'rustchrome://newtab')) return SVG.inco;
    if (u.startsWith('rustchrome://settings')) return SVG.settings;
    if (u.startsWith('rustchrome://history')) return SVG.hist;
    if (u.startsWith('rustchrome://downloads')) return SVG.dl;
    if (u.startsWith('rustchrome://bookmarks')) return SVG.starOutline;
    if (u.startsWith('rustchrome://extensions')) return SVG.ext;
    if (u.startsWith('rustchrome://passwords')) return SVG.key;
    if (u.startsWith('rustchrome://tasks')) return SVG.chart;
    if (u.startsWith('rustchrome://newtab')) return SVG.newtab;
    if (u.startsWith('rustchrome://')) return SVG.info;
    return SVG.globe;
  }
  const tabMenu = document.getElementById('tab-menu');
  const navMenu = document.getElementById('nav-menu');
  const bmbar = document.getElementById('bmbar');
  const omniMenu = document.getElementById('omni-menu');
  const qrPop = document.getElementById('qr-pop');
  const dlDangerModal = document.getElementById('dl-danger-modal');
  const send = (o) => window.ipc.postMessage(JSON.stringify(o));
  let overlayOpen = false;
  let activeLoading = false;
  let siteDataClearedHost = '';
  let lastActiveTabId = -1;
  const TAB_ENTER_MS = 180;
  const TAB_LEAVE_MS = 160;
  const tabReduceMotion = window.matchMedia('(prefers-reduced-motion: reduce)');
  // Tabs that appear while the window is still starting (session restore) must not animate.
  const TAB_ANIM_GRACE_MS = 1200;
  const tabsEntering = new Map();   // tab id -> when its grow animation started
  const tabGhosts = [];             // closed tabs still shrinking: { el, prevId, start }
  let suppressTabClick = false;
  let tabDrag = null;
  function clearTabDragUI() {
    strip.querySelectorAll('.dragging').forEach(x => x.classList.remove('dragging'));
    strip.querySelectorAll('.drop-before,.drop-after').forEach(x => { x.classList.remove('drop-before'); x.classList.remove('drop-after'); });
    strip.querySelectorAll('.drop-target').forEach(x => x.classList.remove('drop-target'));
  }
  function computeHorizontalDrop(clientX, pinned) {
    const candidates = Array.from(strip.querySelectorAll('.tab')).filter(el => {
      const tid = +el.dataset.id;
      const tobj = (state.tabs || []).find(t => t.id === tid);
      return tobj && !!tobj.pinned === !!pinned;
    });
    const chips = !pinned ? Array.from(strip.querySelectorAll('.chip')) : [];
    for (const ch of chips) {
      const r = ch.getBoundingClientRect();
      if (clientX >= r.left && clientX <= r.right) {
        const g = parseGroup(ch.dataset.gk || '');
        if (g) {
          let lastIdx = -1;
          (state.tabs || []).forEach((t, idx) => {
            if (!t.pinned && t.group && gkey(t.group) === gkey(g)) lastIdx = idx;
          });
          if (lastIdx >= 0) return { el: ch, isChip: true, slot: lastIdx + 1, updateGroup: true, group: g };
        }
      }
    }
    if (!candidates.length) return null;
    for (let k = 0; k < candidates.length; k++) {
      const el = candidates[k];
      const r = el.getBoundingClientRect();
      const mid = r.left + r.width / 2;
      const tid = +el.dataset.id;
      const realIdx = (state.tabs || []).findIndex(t => t.id === tid);
      const tobj = state.tabs[realIdx];
      if (clientX < mid || k === candidates.length - 1) {
        const before = clientX < mid;
        return {
          el,
          before,
          isChip: false,
          slot: before ? realIdx : realIdx + 1,
          updateGroup: !pinned,
          group: (!pinned && tobj && tobj.group) ? tobj.group : null
        };
      }
    }
    return null;
  }
  document.getElementById('vtabs-btn').onclick = () => { closeAllOverlays(); send({ c: 'vertical_tabs' }); };
  function syncOverlay() {
    const open = panel.classList.contains('open')
      || menuSub.classList.contains('open')
      || profilePop.classList.contains('open')
      || siteInfo.classList.contains('open')
      || shieldPop.classList.contains('open')
      || starPop.classList.contains('open')
      || translatePop.classList.contains('open')
      || pwSavePop.classList.contains('open')
      || addrFillPop.classList.contains('open')
      || wsPop.classList.contains('open')
      || bmFolderDrop.classList.contains('open')
      || bmMenu.classList.contains('open')
      || bmEditPop.classList.contains('open')
      || extDrop.classList.contains('open')
      || mediaPop.classList.contains('open')
      || tabHover.classList.contains('open')
      || dlDrop.classList.contains('open')
      || tabMenu.classList.contains('open')
      || navMenu.classList.contains('open')
      || omniDrop.classList.contains('open')
      || omniMenu.classList.contains('open')
      || qrPop.classList.contains('open')
      || dlDangerModal.classList.contains('open')
      || clearModal.classList.contains('open')
      || tabSearchEl.classList.contains('open');
    if (open !== overlayOpen) {
      overlayOpen = open;
      send({ c: 'ui_overlay', b: open });
    }
  }
  function closeAllOverlays() {
    panel.classList.remove('open');
    menuSub.classList.remove('open');
    profilePop.classList.remove('open');
    siteInfo.classList.remove('open');
    shieldPop.classList.remove('open');
    starPop.classList.remove('open');
    translatePop.classList.remove('open');
    pwSavePop.classList.remove('open');
    addrFillPop.classList.remove('open');
    wsPop.classList.remove('open');
    bmFolderDrop.classList.remove('open');
    bmMenu.classList.remove('open');
    bmEditPop.classList.remove('open');
    extDrop.classList.remove('open');
    mediaPop.classList.remove('open');
    stopMediaPoll();
    hideTabHover(true);
    dlDrop.classList.remove('open');
    tabMenu.classList.remove('open');
    navMenu.classList.remove('open');
    omniDrop.classList.remove('open');
    omniMenu.classList.remove('open');
    qrPop.classList.remove('open');
    dlDangerModal.classList.remove('open');
    clearModal.classList.remove('open');
    tabSearchEl.classList.remove('open');
    syncOverlay();
  }
  document.getElementById('back').onclick = () => { if (!suppressNavClick) send({ c: 'back' }); suppressNavClick = false; };
  document.getElementById('forward').onclick = () => { if (!suppressNavClick) send({ c: 'forward' }); suppressNavClick = false; };
  document.getElementById('reload').onclick = () => { if (!suppressNavClick) send({ c: activeLoading ? 'stop' : 'reload' }); suppressNavClick = false; };
  let suppressNavClick = false;
  function openNavHistoryMenu(btn, items, sign) {
    if (!items || !items.length) return;
    closeAllOverlays();
    const r = btn.getBoundingClientRect();
    navMenu.innerHTML = items.map(it =>
      '<div class="mi" data-hgo="' + (sign * it.steps) + '" title="' + esc(it.url) + '">'
      + esc(it.title || it.url) + '</div>'
    ).join('');
    navMenu.style.left = Math.min(Math.max(8, r.left), window.innerWidth - 260) + 'px';
    navMenu.classList.add('open');
    syncOverlay();
    navMenu.querySelectorAll('[data-hgo]').forEach(el => {
      el.onclick = () => {
        send({ c: 'history_go', s: el.getAttribute('data-hgo') });
        navMenu.classList.remove('open');
        syncOverlay();
      };
    });
  }
  function openReloadMenu(btn) {
    closeAllOverlays();
    const r = btn.getBoundingClientRect();
    navMenu.innerHTML = ''
      + '<div class="mi" data-rm="0">Normal Reload</div>'
      + '<div class="mi" data-rm="1">Hard Reload</div>'
      + '<div class="mi" data-rm="2">Empty Cache and Hard Reload</div>';
    navMenu.style.left = Math.min(Math.max(8, r.left), window.innerWidth - 260) + 'px';
    navMenu.classList.add('open');
    syncOverlay();
    navMenu.querySelectorAll('[data-rm]').forEach(el => {
      el.onclick = () => {
        send({ c: 'reload_mode', i: +el.getAttribute('data-rm') });
        navMenu.classList.remove('open');
        syncOverlay();
      };
    });
  }
  function attachHoldAndContext(btn, opener) {
    let timer = null;
    btn.addEventListener('pointerdown', (e) => {
      if (e.button !== 0 || btn.disabled) return;
      timer = setTimeout(() => { suppressNavClick = true; opener(); }, 460);
    });
    const clearT = () => { if (timer) { clearTimeout(timer); timer = null; } };
    btn.addEventListener('pointerup', clearT);
    btn.addEventListener('pointerleave', clearT);
    btn.addEventListener('contextmenu', (e) => {
      e.preventDefault(); e.stopPropagation();
      if (!btn.disabled) opener();
    });
  }
  attachHoldAndContext(document.getElementById('back'), () => openNavHistoryMenu(document.getElementById('back'), state.backHistory, -1));
  attachHoldAndContext(document.getElementById('forward'), () => openNavHistoryMenu(document.getElementById('forward'), state.forwardHistory, 1));
  attachHoldAndContext(document.getElementById('reload'), () => openReloadMenu(document.getElementById('reload')));
  const homeEl = document.getElementById('home');
  homeEl.onclick = () => send({ c: 'home' });
  homeEl.onauxclick = (ev) => {
    if (ev.button === 1) {
      ev.preventDefault();
      const hu = state.settings && state.settings.home_url;
      if (hu) send({ c: 'nav_new_tab', u: hu });
      else send({ c: 'newtab' });
    }
  };
  document.getElementById('newtab').onclick = () => send({ c: 'newtab' });
  document.getElementById('tabs-prev').onclick = () => { strip.scrollBy({ left: -180, behavior: 'smooth' }); };
  document.getElementById('tabs-next').onclick = () => { strip.scrollBy({ left: 180, behavior: 'smooth' }); };
  document.getElementById('ad-badge').onclick = (e) => {
    e.stopPropagation();
    const willOpen = !shieldPop.classList.contains('open');
    closeAllOverlays();
    if (willOpen) {
      renderShieldPop();
      shieldPop.classList.add('open');
      syncOverlay();
    }
  };
  document.getElementById('tab-search-btn').onclick = (e) => { e.stopPropagation(); toggleTabSearch(); };
  function renderWorkspacePop() {
    if (!wsPop) return;
    const list = Array.isArray(state.workspaces) ? state.workspaces : [];
    const activeId = state.activeWorkspaceId || '';
    let h = '<div class="bp-title" style="display:flex;align-items:center;justify-content:space-between;"><span>Workspaces</span><span style="font-size:11px;color:var(--fg2);">' + list.length + '</span></div>';
    list.forEach(w => {
      const isCur = w.id === activeId;
      const col = GRP_COLORS[Math.min(w.color || 0, 8)] || GRP_COLORS[1];
      const cnt = isCur ? (state.tabs || []).length : (w.tabCount || 0);
      h += '<div class="row' + (isCur ? ' current' : '') + '" style="cursor:pointer;" data-ws-go="' + esc(w.id) + '">'
        + '<span class="ws-dot" style="background:' + col + ';"></span>'
        + '<span class="grow">' + esc(w.name) + '</span>'
        + '<span style="font-size:11px;color:var(--fg2);">' + cnt + ' tab' + (cnt === 1 ? '' : 's') + '</span>'
        + (!isCur && list.length > 1 ? '<span class="act" data-ws-del="' + esc(w.id) + '" title="Delete workspace">&times;</span>' : '')
        + '</div>';
    });
    h += '<div class="sep"></div><div style="display:flex;gap:6px;align-items:center;">'
      + '<input class="inline-input" id="ws-new-inp" style="flex:1 1 auto;width:auto;" placeholder="New workspace\u2026">'
      + '<button class="btn pri" id="ws-new-add">Add</button></div>';
    wsPop.innerHTML = h;
    wsPop.querySelectorAll('[data-ws-go]').forEach(row => {
      row.onclick = () => {
        const wid = row.getAttribute('data-ws-go');
        closeAllOverlays();
        if (wid && wid !== activeId) send({ c: 'ws_switch', s: wid });
      };
    });
    wsPop.querySelectorAll('[data-ws-del]').forEach(btn => {
      btn.onclick = (ev) => {
        ev.stopPropagation();
        send({ c: 'ws_delete', s: btn.getAttribute('data-ws-del') });
      };
    });
    const newInp = document.getElementById('ws-new-inp');
    const newAdd = document.getElementById('ws-new-add');
    const submitWs = () => {
      const nm = (newInp && newInp.value || '').trim();
      if (!nm) return;
      send({ c: 'ws_create', name: nm, color: (list.length % 8) + 1 });
      if (newInp) newInp.value = '';
    };
    if (newAdd) newAdd.onclick = submitWs;
    if (newInp) newInp.onkeydown = (ev) => { if (ev.key === 'Enter') submitWs(); };
  }
  const toggleWsPop = (ev) => {
    ev.stopPropagation();
    const willOpen = !wsPop.classList.contains('open');
    closeAllOverlays();
    if (willOpen) { renderWorkspacePop(); wsPop.classList.add('open'); }
    syncOverlay();
  };
  const wsBtnEl = document.getElementById('ws-btn');
  const wsBtnVEl = document.getElementById('ws-btn-v');
  if (wsBtnEl) wsBtnEl.onclick = toggleWsPop;
  if (wsBtnVEl) wsBtnVEl.onclick = toggleWsPop;
  const appOpenBtn = document.getElementById('app-open-browser');
  if (appOpenBtn) appOpenBtn.onclick = () => { closeAllOverlays(); send({ c: 'open_in_browser' }); };
  document.getElementById('zoom-pill').onclick = () => send({ c: 'key', k: 'zoom_reset' });
  if (translateBtn) {
    translateBtn.onclick = (e) => {
      e.stopPropagation();
      const willOpen = !translatePop.classList.contains('open');
      closeAllOverlays();
      if (willOpen) { renderTranslatePop(); translatePop.classList.add('open'); }
      syncOverlay();
    };
  }
  document.getElementById('split-btn').onclick = () => {
    closeAllOverlays();
    if (state.splitTabId) send({ c: 'split_close' });
    else send({ c: 'split_new_tab' });
  };
  document.getElementById('star').onclick = (e) => { e.stopPropagation(); send({ c: 'bookmark' }); };
  document.getElementById('lock').onclick = (e) => {
    e.stopPropagation();
    const sch = state.urlScheme || '';
    const hasInfo = !!state.host || sch === 'rustchrome' || sch === 'file' || sch === 'chrome-extension';
    if (!hasInfo) return;
    panel.classList.remove('open');
    starPop.classList.remove('open');
    extDrop.classList.remove('open');
    mediaPop.classList.remove('open');
    stopMediaPoll();
    hideTabHover(true);
    dlDrop.classList.remove('open');
    tabMenu.classList.remove('open');
    navMenu.classList.remove('open');
    omniDrop.classList.remove('open');
    tabSearchEl.classList.remove('open');
    const willOpen = !siteInfo.classList.contains('open');
    if (willOpen) {
      const r = omniWrap.getBoundingClientRect();
      siteInfo.style.left = Math.max(8, r.left) + 'px';
      renderSiteInfo();
    }
    siteInfo.classList.toggle('open', willOpen);
    syncOverlay();
  };
  document.getElementById('extensions').onclick = (e) => {
    e.stopPropagation();
    const willOpen = !extDrop.classList.contains('open');
    closeAllOverlays();
    if (willOpen) { renderExtensionsDrop(); extDrop.classList.add('open'); }
    syncOverlay();
  };
  let mediaPollTimer = null;
  function stopMediaPoll() {
    if (mediaPollTimer) { clearInterval(mediaPollTimer); mediaPollTimer = null; }
  }
  if (mediaBtn) {
    mediaBtn.innerHTML = SVG.mediaNote;
    mediaBtn.onclick = (e) => {
      e.stopPropagation();
      const willOpen = !mediaPop.classList.contains('open');
      closeAllOverlays();
      if (willOpen) {
        send({ c: 'media_refresh' });
        renderMediaPop();
        mediaPop.classList.add('open');
        stopMediaPoll();
        mediaPollTimer = setInterval(() => {
          if (mediaPop.classList.contains('open')) send({ c: 'media_refresh' });
          else stopMediaPoll();
        }, 1000);
      }
      syncOverlay();
    };
  }
  document.getElementById('downloads').onclick = (e) => {
    e.stopPropagation();
    const willOpen = !dlDrop.classList.contains('open');
    closeAllOverlays();
    if (willOpen) { renderDownloadsDrop(); dlDrop.classList.add('open'); }
    syncOverlay();
  };
  document.getElementById('side-panel-btn').onclick = () => {
    closeAllOverlays();
    send({ c: 'side_panel_toggle' });
  };
  document.getElementById('profile-btn').onclick = (e) => {
    e.stopPropagation();
    const willOpen = !profilePop.classList.contains('open');
    closeAllOverlays();
    if (willOpen) { renderProfilePop(); profilePop.classList.add('open'); }
    syncOverlay();
  };
  document.getElementById('menu').onclick = (e) => {
    e.stopPropagation();
    const willOpen = !panel.classList.contains('open');
    closeAllOverlays();
    if (willOpen) { renderPanel(); panel.classList.add('open'); }
    syncOverlay();
  };
  document.body.addEventListener('click', (e) => {
    if (!panel.contains(e.target) && !menuSub.contains(e.target) && !document.getElementById('menu').contains(e.target)) {
      panel.classList.remove('open');
      menuSub.classList.remove('open');
    }
    if (!profilePop.contains(e.target) && !document.getElementById('profile-btn').contains(e.target)) profilePop.classList.remove('open');
    if (!siteInfo.contains(e.target) && !document.getElementById('lock').contains(e.target)) siteInfo.classList.remove('open');
    if (!shieldPop.contains(e.target) && !document.getElementById('ad-badge').contains(e.target)) shieldPop.classList.remove('open');
    if (!starPop.contains(e.target) && !document.getElementById('star').contains(e.target)) starPop.classList.remove('open');
    if (!translatePop.contains(e.target) && (!translateBtn || !translateBtn.contains(e.target))) translatePop.classList.remove('open');
    if (!bmFolderDrop.contains(e.target) && !e.target.closest('.bm-folder')) bmFolderDrop.classList.remove('open');
    if (!bmMenu.contains(e.target)) bmMenu.classList.remove('open');
    if (!bmEditPop.contains(e.target)) bmEditPop.classList.remove('open');
    if (!extDrop.contains(e.target) && !document.getElementById('extensions').contains(e.target)) extDrop.classList.remove('open');
    if (!mediaPop.contains(e.target) && (!mediaBtn || !mediaBtn.contains(e.target))) { mediaPop.classList.remove('open'); stopMediaPoll(); }
    if (!dlDrop.contains(e.target) && !document.getElementById('downloads').contains(e.target)) dlDrop.classList.remove('open');
    if (!tabMenu.contains(e.target)) tabMenu.classList.remove('open');
    if (!navMenu.contains(e.target)) navMenu.classList.remove('open');
    if (!omniDrop.contains(e.target) && e.target !== omni) omniDrop.classList.remove('open');
    if (!omniMenu.contains(e.target)) omniMenu.classList.remove('open');
    if (!qrPop.contains(e.target) && e.target.id !== 'm-qr') qrPop.classList.remove('open');
    if (!tabSearchEl.contains(e.target) && !document.getElementById('tab-search-btn').contains(e.target) && !e.ctrlKey) tabSearchEl.classList.remove('open');
    if (wsPop && !wsPop.contains(e.target) && e.target.id !== 'ws-btn' && e.target.id !== 'ws-btn-v' && !(e.target.closest && (e.target.closest('#ws-btn') || e.target.closest('#ws-btn-v')))) wsPop.classList.remove('open');
    syncOverlay();
  });
  let omniPasteAndGo = false;
  function insertIntoOmni(text, goAfter) {
    const clean = (text == null ? '' : String(text)).replace(/[\r\n]+/g, ' ').trim();
    if (!clean) return;
    const s = typeof omni.selectionStart === 'number' ? omni.selectionStart : omni.value.length;
    const e = typeof omni.selectionEnd === 'number' ? omni.selectionEnd : omni.value.length;
    omni.value = omni.value.slice(0, s) + clean + omni.value.slice(e);
    const pos = s + clean.length;
    omni.focus();
    omni.setSelectionRange(pos, pos);
    if (goAfter) {
      omniDrop.classList.remove('open');
      syncOverlay();
      send({ c: 'nav', u: omni.value });
    } else {
      send({ c: 'omni_query', s: omni.value });
    }
  }
  window.applyClipboardText = (text, goAfter) => insertIntoOmni(text, !!goAfter);
  omni.addEventListener('contextmenu', (e) => {
    e.preventDefault();
    e.stopPropagation();
    closeAllOverlays();
    const hasSel = omni.selectionStart !== omni.selectionEnd;
    const looksLikeUrl = /^[a-z0-9-]+(\.[a-z0-9-]+)+|^https?:\/\//i.test((omni.value || '').trim());
    omniMenu.innerHTML = ''
      + '<div class="mi" data-om="undo">Undo</div>'
      + '<div class="sep"></div>'
      + '<div class="mi" data-om="cut">Cut</div>'
      + '<div class="mi" data-om="copy">Copy</div>'
      + '<div class="mi" data-om="copy_clean">Copy clean link</div>'
      + '<div class="mi" data-om="paste">Paste</div>'
      + '<div class="mi" data-om="paste_go">' + (looksLikeUrl ? 'Paste and go' : 'Paste and go / search') + '</div>'
      + '<div class="sep"></div>'
      + '<div class="mi" data-om="select_all">Select all</div>';
    omniMenu.style.left = Math.min(Math.max(6, e.clientX), Math.max(6, window.innerWidth - 230)) + 'px';
    omniMenu.style.top = Math.min(Math.max(6, e.clientY), Math.max(6, window.innerHeight - 250)) + 'px';
    omniMenu.classList.add('open');
    syncOverlay();
    omniMenu.querySelectorAll('.mi').forEach(mi => {
      mi.onclick = () => {
        const act = mi.getAttribute('data-om');
        omniMenu.classList.remove('open');
        syncOverlay();
        omni.focus();
        if (act === 'undo') document.execCommand('undo');
        else if (act === 'cut') {
          if (hasSel) navigator.clipboard && navigator.clipboard.writeText(omni.value.slice(omni.selectionStart, omni.selectionEnd)).catch(() => {});
          document.execCommand('cut');
        } else if (act === 'copy') {
          const txt = hasSel ? omni.value.slice(omni.selectionStart, omni.selectionEnd) : omni.value;
          if (txt && navigator.clipboard) navigator.clipboard.writeText(txt).catch(() => {});
        } else if (act === 'copy_clean') {
          send({ c: 'copy_clean_link' });
        } else if (act === 'select_all') {
          omni.select();
        } else if (act === 'paste' || act === 'paste_go') {
          const andGo = act === 'paste_go';
          if (navigator.clipboard && navigator.clipboard.readText) {
            navigator.clipboard.readText()
              .then(txt => { if (txt) insertIntoOmni(txt, andGo); else send({ c: 'paste_clipboard', b: andGo }); })
              .catch(() => send({ c: 'paste_clipboard', b: andGo }));
          } else {
            send({ c: 'paste_clipboard', b: andGo });
          }
        }
      };
    });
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
      e.preventDefault();
      pickSuggestion(e);
    }
    if (e.key === 'Escape') {
      closeAllOverlays();
      omni.blur();
    }
  });
  strip.addEventListener('wheel', (e) => {
    if (e.deltaY) { strip.scrollLeft += e.deltaY; e.preventDefault(); }
  }, { passive: false });
  const DEF_SHORTCUTS = {
    new_tab: 'Ctrl+T', close_tab: 'Ctrl+W', reopen_tab: 'Ctrl+Shift+T',
    find: 'Ctrl+F', bookmarks_bar: 'Ctrl+Shift+B', vertical_tabs: 'Ctrl+Shift+S',
    command_palette: 'Ctrl+K', tab_search: 'Ctrl+Shift+A', sleep_tab: 'Alt+S',
    copy_clean_link: 'Ctrl+Shift+C', screenshot_visible: 'Ctrl+Shift+E',
    view_source: 'Ctrl+U', tasks: 'Shift+Esc'
  };
  function uiKeyCombo(e) {
    const k = e.key || '';
    const low = k.toLowerCase();
    if (['control','shift','alt','meta'].includes(low)) return '';
    let keyName = '';
    if (/^f([1-9]|1[0-2])$/i.test(k)) keyName = k.toUpperCase();
    else if (k === 'Tab') keyName = 'Tab';
    else if (k === 'Escape') keyName = 'Esc';
    else if (k === 'Delete') keyName = 'Del';
    else if (k === ' ') keyName = 'Space';
    else if (k === 'ArrowLeft') keyName = 'Left';
    else if (k === 'ArrowRight') keyName = 'Right';
    else if (k.length === 1 && /^[a-z0-9]$/i.test(k)) keyName = k.toUpperCase();
    else return '';
    const isFn = /^F([1-9]|1[0-2])$/.test(keyName);
    const isShiftEsc = e.shiftKey && !e.ctrlKey && !e.altKey && keyName === 'Esc';
    if (!e.ctrlKey && !e.altKey && !isFn && !isShiftEsc) return '';
    const parts = [];
    if (e.ctrlKey) parts.push('Ctrl');
    if (e.altKey) parts.push('Alt');
    if (e.shiftKey) parts.push('Shift');
    parts.push(keyName);
    return parts.join('+');
  }
  window.addEventListener('keydown', e => {
    const combo = uiKeyCombo(e);
    if (combo) {
      const custom = (state.settings && state.settings.custom_shortcuts) || {};
      const eff = Object.assign({}, DEF_SHORTCUTS, custom);
      for (const [act, bind] of Object.entries(eff)) {
        if (bind && bind.toLowerCase() === combo.toLowerCase()) {
          e.preventDefault();
          if (act === 'command_palette') toggleCommandPalette();
          else if (act === 'tab_search') toggleTabSearch();
          else send({ c: 'shortcut_action', s: act });
          return;
        }
      }
    }
    const k = (e.key || '').toLowerCase();
    const mod = e.ctrlKey && !e.shiftKey && !e.altKey;
    if (mod && k === 'l') { e.preventDefault(); omni.focus(); omni.select(); }
    else if (mod && k === 't') { e.preventDefault(); send({ c: 'newtab' }); }
    else if (mod && k === 'w') { e.preventDefault(); send({ c: 'key', k: 'w' }); }
    else if ((mod && k === 'r') || e.key === 'F5') { e.preventDefault(); send({ c: 'reload' }); }
    else if (e.ctrlKey && e.shiftKey && k === 'r') { e.preventDefault(); send({ c: 'reload_mode', i: 1 }); }
    else if (mod && k === 's') { e.preventDefault(); send({ c: 'save_page' }); }
    else if (mod && k === 'p') { e.preventDefault(); send({ c: 'print' }); }
    else if (mod && k === 'f') { e.preventDefault(); send({ c: 'find' }); }
    else if (mod && k === 'u') { e.preventDefault(); send({ c: 'view_source' }); }
    else if (mod && k === 'd') { e.preventDefault(); send({ c: 'bookmark' }); }
    else if (e.ctrlKey && e.shiftKey && k === 'd') { e.preventDefault(); send({ c: 'bookmark_all' }); }
    else if (mod && k === 'h') { e.preventDefault(); send({ c: 'history' }); }
    else if (mod && k === 'j') { e.preventDefault(); send({ c: 'downloads' }); }
    else if (e.ctrlKey && e.shiftKey && k === 'o') { e.preventDefault(); send({ c: 'bookmarks' }); }
    else if (e.ctrlKey && e.shiftKey && k === 't') { e.preventDefault(); send({ c: 'reopen_closed' }); }
    else if (e.ctrlKey && e.shiftKey && k === 'a') { e.preventDefault(); toggleTabSearch(); }
    else if (e.ctrlKey && e.shiftKey && k === 'n') { e.preventDefault(); send({ c: 'incognito' }); }
    else if (e.ctrlKey && e.key === 'Tab') { e.preventDefault(); send({ c: 'key', k: e.shiftKey ? 'prev_tab' : 'next_tab' }); }
    else if (mod && k >= '1' && k <= '9') { e.preventDefault(); send({ c: 'key', k: 'tab_' + k }); }
    else if (e.altKey && e.key === 'ArrowLeft') { e.preventDefault(); send({ c: 'back' }); }
    else if (e.altKey && e.key === 'ArrowRight') { e.preventDefault(); send({ c: 'forward' }); }
    else if (mod && (k === '=' || k === '+')) { e.preventDefault(); send({ c: 'key', k: 'zoom_in' }); }
    else if (mod && k === '-') { e.preventDefault(); send({ c: 'key', k: 'zoom_out' }); }
    else if (mod && k === '0') { e.preventDefault(); send({ c: 'key', k: 'zoom_reset' }); }
    else if (e.key === 'F11') { e.preventDefault(); send({ c: 'fullscreen' }); }
    else if (e.ctrlKey && e.shiftKey && e.key === 'Delete') { e.preventDefault(); send({ c: 'cleardata' }); }
    else if ((e.ctrlKey && e.shiftKey && k === 'i') || e.key === 'F12') { e.preventDefault(); send({ c: 'key', k: 'devtools' }); }
    else if (e.shiftKey && !e.ctrlKey && !e.altKey && e.key === 'Escape') { e.preventDefault(); send({ c: 'tasks' }); }
    else if (e.key === 'Escape') { closeAllOverlays(); }
  }, true);
    const GRP_COLORS = ['#5f6368','#1a73e8','#d93025','#f9ab00','#1e8e3e','#f06292','#a142f4','#00acc1','#fa903e'];
  const GRP_NAMES = ['Grey','Blue','Red','Yellow','Green','Pink','Purple','Cyan','Orange'];
  const tabSearchEl = document.getElementById('tab-search');
  let collapsedGroups = new Set();
  let tsSel = 0;
  let tsQuery = '';
  function gkey(g) { return g ? (g.name + '|' + g.color) : ''; }
  let state = { tabs: [], activeId: 0, url: '', host: '', sec: 'neutral', permissions: {}, accounts: [], bookmarks: [], extensions: [], downloads: [], closedTabs: [], closedGroups: [], settings: {}, palette: null, themePresets: [] };
  function fmtBytes(n) {
    if (!n || n <= 0) return '0 B';
    const u = ['B', 'KB', 'MB', 'GB'];
    let i = 0; let v = n;
    while (v >= 1024 && i < u.length - 1) { v /= 1024; i++; }
    return (i === 0 ? v : v.toFixed(1)) + ' ' + u[i];
  }
  function searchEngineName(u) {
    const raw = String(u || '').toLowerCase();
    if (!raw) return 'Google';
    if (raw.includes('bing.com')) return 'Bing';
    if (raw.includes('duckduckgo.com')) return 'DuckDuckGo';
    if (raw.includes('yahoo.')) return 'Yahoo';
    if (raw.includes('brave.com')) return 'Brave';
    if (raw.includes('ecosia.org')) return 'Ecosia';
    if (raw.includes('startpage.com')) return 'Startpage';
    if (raw.includes('kagi.com')) return 'Kagi';
    if (raw.includes('perplexity.ai')) return 'Perplexity';
    if (raw.includes('yandex.')) return 'Yandex';
    if (raw.includes('baidu.com')) return 'Baidu';
    if (raw.includes('google.')) return 'Google';
    try {
      const h = new URL(raw.replace('{}', 'test').replace('%s', 'test')).hostname.replace(/^www\.|^search\./, '');
      return h || 'Google';
    } catch (_) {
      return 'Google';
    }
  }
  function applyPalette(st) {
    const pal = st.palette || {};
    const dark = !!pal.dark || (st.settings && st.settings.theme === 'dark');
    document.body.dataset.theme = dark ? 'dark' : 'light';
    const root = document.body.style;
    if (pal.strip) root.setProperty('--strip', pal.strip);
    if (pal.tb) root.setProperty('--tb', pal.tb);
    if (pal.omni) root.setProperty('--omni', pal.omni);
    if (pal.fg) root.setProperty('--fg', pal.fg);
    if (pal.fg2) root.setProperty('--fg2', pal.fg2);
    if (pal.border) root.setProperty('--bord', pal.border);
    if (pal.hover) root.setProperty('--hover', pal.hover);
    if (pal.tab_hover) root.setProperty('--tab-hov', pal.tab_hover);
    if (pal.accent) root.setProperty('--accent', pal.accent);
    if (pal.accent_fg) root.setProperty('--accent-fg', pal.accent_fg);
    if (pal.accent_soft) root.setProperty('--accent-soft', pal.accent_soft);
    if (pal.warn_bg) root.setProperty('--warn-bg', pal.warn_bg);
    if (pal.warn_fg) root.setProperty('--warn-fg', pal.warn_fg);
    if (pal.danger) root.setProperty('--danger', pal.danger);
    if (pal.ok_bg) root.setProperty('--ok-bg', pal.ok_bg);
    if (pal.ok_fg) root.setProperty('--ok-fg', pal.ok_fg);
  }
  // The strip is rebuilt on every state sync, so open/close animations are restarted from
  // wherever they were (negative delay) instead of from the beginning each time.
  function animateTabChanges(prevEls, prevIds) {
    const now = performance.now();
    const tabEls = Array.from(strip.querySelectorAll(':scope > .tab'));
    const nowIds = new Set(tabEls.map(e => e.dataset.id));
    const added = tabEls.filter(e => !prevIds.has(e.dataset.id)).length;
    const removed = prevEls.filter(e => !nowIds.has(e.dataset.id)).length;
    // Only a single tab opening or a few closing is worth animating; a bulk change (switching
    // window, restoring a session, expanding a group) should just appear.
    const animate = !tabReduceMotion.matches && prevEls.length > 0
      && performance.now() > TAB_ANIM_GRACE_MS && added <= 2 && removed <= 3;
    if (animate) {
      for (const el of tabEls) {
        if (!prevIds.has(el.dataset.id) && !tabsEntering.has(el.dataset.id)) tabsEntering.set(el.dataset.id, now);
      }
      let prevId = null;
      for (const old of prevEls) {
        const id = old.dataset.id;
        if (nowIds.has(id)) { prevId = id; continue; }
        old.classList.remove('active', 'entering');
        old.style.animationDelay = '';
        old.classList.add('leaving');
        const ghost = { el: old, prevId, start: now };
        tabGhosts.push(ghost);
        setTimeout(() => {
          old.remove();
          const i = tabGhosts.indexOf(ghost);
          if (i >= 0) tabGhosts.splice(i, 1);
        }, TAB_LEAVE_MS + 40);
      }
    }
    for (const el of tabEls) {
      const start = tabsEntering.get(el.dataset.id);
      if (start === undefined) continue;
      const elapsed = now - start;
      if (elapsed >= TAB_ENTER_MS) { tabsEntering.delete(el.dataset.id); continue; }
      el.classList.add('entering');
      el.style.animationDelay = (-elapsed) + 'ms';
    }
    for (const g of tabGhosts) {
      const ref = g.prevId == null ? null : strip.querySelector(':scope > .tab[data-id="' + g.prevId + '"]');
      g.el.style.animationDelay = (-(now - g.start)) + 'ms';
      if (ref) ref.after(g.el); else strip.prepend(g.el);
    }
  }

  function renderTabs() {
    const prevEls = Array.from(strip.querySelectorAll(':scope > .tab:not(.leaving)'));
    const prevIds = new Set(prevEls.map(e => e.dataset.id));
    strip.innerHTML = '';
    const activeGroup = gkey((state.tabs.find(t => t.id === state.activeId) || {}).group);
    let lastKey = '';
    let groupCount = 0;
    for (const t of state.tabs) {
      const gk = gkey(t.group);
      if (gk !== lastKey) {
        if (lastKey) strip.appendChild(buildChip(lastKey, groupCount));
        lastKey = gk;
        groupCount = 0;
      }
      if (gk) groupCount++;
      if (gk && gk !== activeGroup && collapsedGroups.has(gk)) continue;
      strip.appendChild(buildTab(t));
      lastKey = !gk ? '' : gk;
    }
    if (lastKey) strip.appendChild(buildChip(lastKey, groupCount));
    animateTabChanges(prevEls, prevIds);
    updateTabScrollBtns();
    if (state.activeId !== lastActiveTabId) {
      lastActiveTabId = state.activeId;
      const cur = strip.querySelector('.tab.active');
      if (cur && cur.scrollIntoView) cur.scrollIntoView({ block: 'nearest', inline: 'nearest' });
    }
    if (document.activeElement !== omni) {
      omni.value = state.url === 'rustchrome://newtab' ? '' : (state.url || '');
    }
  }
  function updateTabScrollBtns() {
    const overflow = strip.scrollWidth > strip.clientWidth + 2;
    const prevBtn = document.getElementById('tabs-prev');
    const nextBtn = document.getElementById('tabs-next');
    if (!prevBtn || !nextBtn) return;
    prevBtn.classList.toggle('show', overflow && strip.scrollLeft > 2);
    nextBtn.classList.toggle('show', overflow && (strip.scrollLeft + strip.clientWidth < strip.scrollWidth - 2));
  }
  strip.addEventListener('scroll', updateTabScrollBtns);
  window.addEventListener('resize', () => {
    updateTabScrollBtns();
    if (omniDrop.classList.contains('open')) renderSuggestionsList();
  });
  function parseGroup(k) {
    if (!k) return null;
    const i = k.lastIndexOf('|');
    if (i < 0) return { name: k, color: 0 };
    return { name: k.slice(0, i), color: parseInt(k.slice(i + 1), 10) || 0 };
  }
  function buildChip(gk, count) {
    const g = parseGroup(gk);
    const collapsed = collapsedGroups.has(gk);
    const label = document.createElement('div');
    label.className = 'chip ' + (collapsed ? 'collapsed' : 'expanded');
    label.dataset.gk = gk;
    const dot = document.createElement('span');
    dot.className = 'gd';
    dot.style.background = GRP_COLORS[Math.min(g.color, 8)] || GRP_COLORS[0];
    label.appendChild(dot);
    if (g.name) {
      const n = document.createElement('span');
      n.className = 'gn';
      n.textContent = g.name;
      label.appendChild(n);
    }
    const ct = document.createElement('span');
    ct.className = 'gct';
    ct.textContent = count + ' ' + (count === 1 ? 'tab' : 'tabs');
    label.appendChild(ct);
    label.title = (g.name || 'Unnamed group') + ' — ' + count + (count === 1 ? ' tab' : ' tabs');
    label.onclick = (e) => {
      e.stopPropagation();
      if (collapsedGroups.has(gk)) collapsedGroups.delete(gk);
      else collapsedGroups.add(gk);
      renderTabs();
    renderPinnedExtensions();
    renderBookmarksBar();
    };
    label.addEventListener('contextmenu', (e) => {
      e.stopPropagation();
      e.preventDefault();
      openGroupMenu(e.clientX, e.clientY, g);
    });
    return label;
  }
  function makeTabIcon(t) {
    const box = document.createElement('span');
    box.className = 'tfav';
    if (t.loading) {
      const sp = document.createElement('span');
      sp.className = 'throbber';
      box.appendChild(sp);
      return box;
    }
    if (t.sleeping) {
      box.innerHTML = SVG.sleep;
      return box;
    }
    if (t.favicon) {
      const img = document.createElement('img');
      img.className = 'fav-img';
      img.alt = '';
      img.referrerPolicy = 'no-referrer';
      img.onerror = () => { box.innerHTML = fallbackFavSvg(t.url, t.incognito); };
      img.src = t.favicon;
      box.appendChild(img);
      return box;
    }
    box.innerHTML = fallbackFavSvg(t.url, t.incognito);
    return box;
  }
  let hoverTimer = null;
  let hoverHideTimer = null;
  let hoverTabId = 0;
  const tabPreviewCache = new Map();
  function rememberTabPreview(id, dataUrl) {
    if (!dataUrl || typeof dataUrl !== 'string' || !dataUrl.startsWith('data:image/')) return;
    tabPreviewCache.delete(id);
    tabPreviewCache.set(id, dataUrl);
    if (tabPreviewCache.size > 16) {
      const oldest = tabPreviewCache.keys().next().value;
      if (oldest !== undefined) tabPreviewCache.delete(oldest);
    }
  }
  function renderHoverThumb(t, box) {
    if (!box) return;
    if (t && t.sleeping) {
      box.innerHTML = '<div class="th-ph">' + SVG.sleep + '<span>Sleeping to save memory</span></div>';
      return;
    }
    const cached = t ? tabPreviewCache.get(t.id) : null;
    if (cached) {
      const img = document.createElement('img');
      img.className = 'th-img';
      img.alt = '';
      img.src = cached;
      box.innerHTML = '';
      box.appendChild(img);
    } else {
      box.innerHTML = '<div class="th-ph">' + SVG.globe + '<span>' + (t && t.loading ? 'Loading preview\u2026' : 'Live preview') + '</span></div>';
    }
  }
  window.setTabHoverPreview = (id, dataUrl) => {
    rememberTabPreview(id, dataUrl);
    if (tabHover.classList.contains('open') && hoverTabId === id) {
      const box = tabHover.querySelector('.th-thumb');
      const curTab = (state.tabs || []).find(x => x.id === id);
      if (box && (!curTab || !curTab.sleeping)) renderHoverThumb({ id, sleeping: false }, box);
    }
  };
  function fmtMemKb(kb) {
    if (!kb || kb <= 0) return '';
    if (kb < 1024) return kb + ' KB';
    const mb = kb / 1024;
    return (mb >= 100 ? Math.round(mb) : mb.toFixed(0)) + ' MB';
  }
  function hideTabHover(skipSync) {
    if (hoverTimer) { clearTimeout(hoverTimer); hoverTimer = null; }
    if (hoverHideTimer) { clearTimeout(hoverHideTimer); hoverHideTimer = null; }
    hoverTabId = 0;
    if (tabHover.classList.contains('open')) {
      tabHover.classList.remove('open');
      if (!skipSync) syncOverlay();
    }
  }
  function displayHost(u) {
    const raw = (u || '').trim();
    if (!raw || raw === 'about:blank') return 'rustchrome://newtab';
    if (raw.startsWith('rustchrome://') || raw.startsWith('chrome-extension://')) return raw.split(/[?#]/)[0];
    try { return new URL(raw).host || raw; } catch (_) { return raw; }
  }
  function showTabHover(t, el) {
    if (!t || !el || overlayOtherOpen()) return;
    const prevHovered = hoverTabId;
    hoverTabId = t.id;
    const isSplit = state.splitTabId && t.id === state.splitTabId;
    const grpHtml = t.group
      ? '<div class="th-grp"><span class="th-gdot" style="background:' + (GRP_COLORS[Math.min(t.group.color, 8)] || GRP_COLORS[0]) + '"></span><span>' + esc(t.group.name || 'Tab group') + '</span></div>'
      : '';
    const badges = [];
    if (t.inPip) badges.push('<span class="th-pill">PiP</span>');
    else if (t.audible && !t.muted) badges.push('<span class="th-pill">Playing audio</span>');
    if (t.muted) badges.push('<span class="th-pill warn">' + (t.siteMuted ? 'Site muted' : 'Muted') + '</span>');
    if (isSplit) badges.push('<span class="th-pill">Split view</span>');
    let footLeft = '';
    let footRight = '';
    if (t.sleeping) {
      footLeft = 'Memory Saver \u00b7 Inactive tab';
    } else if (t.memKb > 0) {
      footLeft = 'Memory usage: ' + fmtMemKb(t.memKb);
      if (t.memKb >= 400 * 1024) footRight = '<span class="th-pill warn">High memory</span>';
    } else if (t.loading) {
      footLeft = 'Loading\u2026';
    } else {
      footLeft = 'Active tab process';
    }
    tabHover.innerHTML = '<div class="th-body">'
      + grpHtml
      + '<div class="th-title">' + esc(t.title || 'New Tab') + '</div>'
      + '<div class="th-url"><span style="overflow:hidden;text-overflow:ellipsis;">' + esc(displayHost(t.url)) + '</span>' + badges.join('') + '</div>'
      + '<div class="th-foot"><span>' + esc(footLeft) + '</span>' + footRight + '</div>'
      + '</div><div class="th-thumb"></div>';
    renderHoverThumb(t, tabHover.querySelector('.th-thumb'));
    const r = el.getBoundingClientRect();
    tabHover.style.left = Math.min(Math.max(8, r.left), Math.max(8, window.innerWidth - 266)) + 'px';
    const wasOpen = tabHover.classList.contains('open');
    tabHover.classList.add('open');
    if (!wasOpen) {
      send({ c: 'tab_hover_mem' });
      syncOverlay();
    }
    if (!wasOpen || prevHovered !== t.id) {
      if (!t.sleeping) send({ c: 'tab_hover_preview', i: t.id });
    }
  }
  function overlayOtherOpen() {
    return panel.classList.contains('open')
      || profilePop.classList.contains('open')
      || siteInfo.classList.contains('open')
      || shieldPop.classList.contains('open')
      || starPop.classList.contains('open')
      || extDrop.classList.contains('open')
      || mediaPop.classList.contains('open')
      || dlDrop.classList.contains('open')
      || tabMenu.classList.contains('open')
      || navMenu.classList.contains('open')
      || omniDrop.classList.contains('open')
      || tabSearchEl.classList.contains('open');
  }
  strip.addEventListener('mouseleave', () => {
    if (hoverTimer) { clearTimeout(hoverTimer); hoverTimer = null; }
    if (hoverHideTimer) clearTimeout(hoverHideTimer);
    hoverHideTimer = setTimeout(() => hideTabHover(false), 70);
  });
  document.addEventListener('pointermove', (ev) => {
    if (tabHover.classList.contains('open') && ev.clientY > 40) hideTabHover(false);
  });
  document.addEventListener('pointerdown', () => hideTabHover(false));
  document.addEventListener('mouseleave', () => hideTabHover(false));
  window.addEventListener('blur', () => hideTabHover(false));

  function buildTab(t) {
    const isSplit = state.splitTabId && t.id === state.splitTabId;
    const d = document.createElement('div');
    d.className = 'tab' + (t.id === state.activeId ? ' active' : '') + (isSplit ? ' split-pane' : '') + (t.incognito ? ' inco' : '') + (t.pinned ? ' pin' : '') + (t.group ? ' grp' : '') + (t.sleeping ? ' sleep' : '');
    if (t.group) d.style.setProperty('--gc', GRP_COLORS[Math.min(t.group.color, 8)] || GRP_COLORS[0]);
    d.dataset.id = t.id;
    d.appendChild(makeTabIcon(t));
    if (!t.pinned) {
      const label = document.createElement('span');
      label.className = 't';
      label.textContent = (isSplit ? '\u25EB ' : '') + (t.title || 'New Tab');
      d.appendChild(label);
    }
    if (t.audible || t.muted) {
      const aud = document.createElement('span');
      aud.className = 'aud';
      aud.innerHTML = t.muted ? SVG.volOff : SVG.volOn;
      aud.title = t.siteMuted ? 'Site muted (click to unmute tab)' : (t.muted ? 'Unmute tab' : 'Mute tab');
      aud.onclick = (ev) => { ev.stopPropagation(); send({ c: 'mute', i: t.id }); };
      d.appendChild(aud);
    }
    if (!t.pinned) {
      const x = document.createElement('span');
      x.className = 'x'; x.innerHTML = SVG.closeX;
      x.title = 'Close tab (Ctrl+W)';
      x.onclick = (ev) => { ev.stopPropagation(); hideTabHover(false); send({ c: 'close', i: t.id }); };
      d.appendChild(x);
    }
    d.addEventListener('mouseenter', () => {
      if (tabDrag && tabDrag.active) return;
      if (hoverHideTimer) { clearTimeout(hoverHideTimer); hoverHideTimer = null; }
      if (hoverTimer) { clearTimeout(hoverTimer); hoverTimer = null; }
      if (tabHover.classList.contains('open')) showTabHover(t, d);
      else hoverTimer = setTimeout(() => { hoverTimer = null; showTabHover(t, d); }, 320);
    });
    d.addEventListener('auxclick', (ev) => {
      if (ev.button === 1) { ev.preventDefault(); hideTabHover(false); send({ c: 'close', i: t.id }); }
    });
    d.addEventListener('pointerdown', (ev) => {
      hideTabHover(false);
      if (ev.button !== 0 || ev.target.closest('.x') || ev.target.closest('.aud')) return;
      tabDrag = {
        tabId: t.id,
        pinned: !!t.pinned,
        startX: ev.clientX,
        startY: ev.clientY,
        active: false,
        drop: null,
        el: d
      };
    });
    d.onclick = () => {
      hideTabHover(false);
      if (suppressTabClick) { suppressTabClick = false; return; }
      send({ c: 'activate', i: t.id });
    };
    return d;
  }
  document.addEventListener('pointermove', (ev) => {
    if (!tabDrag) return;
    if (!tabDrag.active) {
      if (Math.hypot(ev.clientX - tabDrag.startX, ev.clientY - tabDrag.startY) < 6) return;
      tabDrag.active = true;
      suppressTabClick = true;
      tabDrag.el.classList.add('dragging');
    }
    clearTabDragUI();
    tabDrag.el.classList.add('dragging');
    const tearOff = (ev.clientY > 52 || ev.clientY < -14) && Math.abs(ev.clientY - tabDrag.startY) > 30;
    tabDrag.tearOff = tearOff;
    tabDrag.el.classList.toggle('tear', tearOff);
    if (tearOff) {
      tabDrag.drop = null;
      return;
    }
    const drop = computeHorizontalDrop(ev.clientX, tabDrag.pinned);
    tabDrag.drop = drop;
    if (!drop) return;
    if (drop.isChip) drop.el.classList.add('drop-target');
    else drop.el.classList.add(drop.before ? 'drop-before' : 'drop-after');
  });
  function finishTabDrag(ev) {
    if (!tabDrag) return;
    const d = tabDrag;
    tabDrag = null;
    clearTabDragUI();
    d.el.classList.remove('tear');
    if (d.active && d.tearOff && ev && ev.type === 'pointerup') {
      send({
        c: 'tear_off_tab',
        i: d.tabId,
        x: Math.round(ev.screenX || 0),
        y: Math.round(ev.screenY || 0)
      });
      setTimeout(() => { suppressTabClick = false; }, 0);
      return;
    }
    if (d.active && d.drop) {
      const fromIdx = (state.tabs || []).findIndex(x => x.id === d.tabId);
      if (fromIdx >= 0) {
        let to = d.drop.slot;
        if (fromIdx < to) to = Math.max(0, to - 1);
        const g = d.drop.group;
        send({
          c: 'move_tab',
          i: d.tabId,
          to,
          ug: !!d.drop.updateGroup,
          has_g: !!g,
          name: g ? g.name : '',
          color: g ? g.color : 0
        });
      }
      setTimeout(() => { suppressTabClick = false; }, 0);
    }
  }
  document.addEventListener('pointerup', finishTabDrag);
  document.addEventListener('pointercancel', finishTabDrag);
  function renderDownloadsDrop() {
    const items = (state.downloads || []).slice().reverse().slice(0, 12);
    let h = '<div class="dl-head"><b>Downloads</b>'
      + '<div style="display:flex;gap:6px;">'
      + '<button class="btn" id="dl-clear-pop">Clear all</button>'
      + '<button class="btn pri" id="dl-full" title="Show full download history in a new tab">Full page</button>'
      + '</div></div>';
    if (!items.length) {
      h += '<div class="ext-sub" style="padding:18px 14px;text-align:center;">Files you download appear here</div>';
    } else {
      for (const d of items) {
        const inProg = d.status === 'in_progress';
        const pct = (d.total_bytes > 0) ? Math.min(100, Math.round(d.bytes_received * 100 / d.total_bytes)) : (d.status === 'completed' ? 100 : 0);
        const stCls = inProg ? (d.paused ? '' : 'prog') : (d.status === 'completed' ? 'ok' : 'err');
        const stTxt = inProg ? (d.paused ? 'Paused' : (d.total_bytes > 0 ? pct + '%' : 'Downloading\u2026')) : (d.status === 'completed' ? 'Done' : 'Failed');
        const sizeTxt = d.total_bytes > 0
          ? fmtBytes(d.bytes_received) + ' / ' + fmtBytes(d.total_bytes)
          : (d.bytes_received > 0 ? fmtBytes(d.bytes_received) : '');
        const spdTxt = (inProg && !d.paused && d.speed_bps > 0) ? fmtBytes(d.speed_bps) + '/s' : (d.dangerous ? 'Executable' : '');
        h += '<div class="dl-item">'
          + '<div class="dl-top"><span class="dl-name" title="' + esc(d.filename) + '">' + esc(d.filename || 'download') + '</span><span class="dl-st ' + stCls + '">' + stTxt + '</span></div>';
        if (sizeTxt || spdTxt) {
          h += '<div class="dl-meta"><span>' + esc(sizeTxt) + '</span><span>' + esc(spdTxt) + '</span></div>';
        }
        if (inProg) {
          const w = d.total_bytes > 0 ? pct : 35;
          h += '<div class="dl-prog"><div class="dl-bar" style="width:' + w + '%;' + (d.paused ? 'opacity:.45;' : '') + '"></div></div>';
        }
        h += '<div class="dl-acts">';
        if (inProg) {
          if (d.paused) h += '<button class="btn pri" data-dl-act="resume_download" data-dl-id="' + d.id + '">Resume</button>';
          else h += '<button class="btn" data-dl-act="pause_download" data-dl-id="' + d.id + '">Pause</button>';
          h += '<button class="btn danger" data-dl-act="cancel_download" data-dl-id="' + d.id + '">Cancel</button>';
        } else if (d.status === 'completed') {
          if (d.dangerous && !d.danger_kept) {
            h += '<button class="btn" data-dl-act="keep_download" data-dl-id="' + d.id + '">Keep</button>';
            h += '<button class="btn danger" data-dl-act="discard_download" data-dl-id="' + d.id + '">Discard</button>';
          } else if (!d.dangerous) {
            h += '<button class="btn pri" data-dl-act="open_download" data-dl-id="' + d.id + '">Open</button>';
          }
          h += '<button class="btn" data-dl-act="reveal_download" data-dl-id="' + d.id + '" title="Show in folder">Show in folder</button>';
          h += '<button class="btn" data-dl-act="remove_download" data-dl-id="' + d.id + '" title="Remove from list">&times;</button>';
        } else {
          h += '<button class="btn pri" data-dl-act="retry_download" data-dl-id="' + d.id + '">Retry</button>';
          h += '<button class="btn" data-dl-act="remove_download" data-dl-id="' + d.id + '" title="Remove from list">&times;</button>';
        }
        h += '</div></div>';
      }
    }
    dlDrop.innerHTML = h;
    document.getElementById('dl-full').onclick = () => { closeAllOverlays(); send({ c: 'downloads' }); };
    document.getElementById('dl-clear-pop').onclick = () => send({ c: 'clear_downloads' });
    dlDrop.querySelectorAll('[data-dl-act]').forEach(b => {
      b.onclick = (ev) => {
        ev.stopPropagation();
        send({ c: b.getAttribute('data-dl-act'), i: +b.getAttribute('data-dl-id') });
      };
    });
  }
  function renderExtensionsDrop() {
    const activeExts = (state.extensions || []).filter(x => x.enabled);
    let h = '<h4>Extensions</h4>';
    if (!activeExts.length) {
      h += '<div class="ext-sub">No active extensions yet. Sync your installed Chrome extensions or load an unpacked folder.</div>';
    } else {
      activeExts.forEach((ex, idx) => {
        h += '<div class="row">'
          + '<span class="ext-ic">' + SVG.ext + '</span><span class="grow" title="' + esc(ex.source || ex.name) + '">' + esc(ex.name) + '</span>'
          + (ex.popup_path ? '<button class="btn" data-pop-ext="' + idx + '">Popup</button>' : '')
          + (!ex.popup_path && ex.path ? '<button class="btn" data-act-ext="' + idx + '">Action</button>' : '')
          + (ex.options_path ? '<button class="btn" data-opt-ext="' + idx + '">Opts</button>' : '')
          + (!ex.popup_path && !ex.options_path && !ex.path ? '<span style="font-size:11px;color:var(--fg2);" title="Active in background">Bg</span>' : '')
          + '<button class="btn ext-pin-btn' + (ex.pinned ? ' on' : '') + '" data-pin-ext="' + idx + '" title="' + (ex.pinned ? 'Unpin from toolbar' : 'Pin to toolbar') + '">' + SVG.pin + '</button>'
          + '</div>';
      });
    }
    h += '<div class="sep"></div>';
    h += '<div class="menu-item" id="ed-sync"><span style="display:inline-flex;align-items:center;gap:8px;"><span class="mi-ic">' + SVG.sync + '</span><span>Sync from Chrome</span></span></div>';
    h += '<div class="menu-item" id="ed-manage"><span style="display:inline-flex;align-items:center;gap:8px;"><span class="mi-ic">' + SVG.settings + '</span><span>Manage extensions</span></span></div>';
    extDrop.innerHTML = h;
    extDrop.querySelectorAll('[data-pin-ext]').forEach(el => {
      el.onclick = (ev) => {
        ev.stopPropagation();
        const ex = activeExts[+el.getAttribute('data-pin-ext')];
        if (ex) send({ c: 'ext_pin', s: ex.id });
      };
    });
    extDrop.querySelectorAll('[data-pop-ext]').forEach(el => {
      el.onclick = () => {
        const ex = activeExts[+el.getAttribute('data-pop-ext')];
        if (ex && ex.popup_path) { closeAllOverlays(); send({ c: 'ext_open', s: ex.id, u: ex.popup_path, b: true }); }
      };
    });
    extDrop.querySelectorAll('[data-act-ext]').forEach(el => {
      el.onclick = () => {
        const ex = activeExts[+el.getAttribute('data-act-ext')];
        if (ex) { closeAllOverlays(); send({ c: 'ext_action', s: ex.id }); }
      };
    });
    extDrop.querySelectorAll('[data-opt-ext]').forEach(el => {
      el.onclick = () => {
        const ex = activeExts[+el.getAttribute('data-opt-ext')];
        if (ex && ex.options_path) { closeAllOverlays(); send({ c: 'ext_open', s: ex.id, u: ex.options_path, b: false }); }
      };
    });
    document.getElementById('ed-sync').onclick = () => { closeAllOverlays(); send({ c: 'ext_sync_chrome', s: '' }); send({ c: 'extensions' }); };
    document.getElementById('ed-manage').onclick = () => { closeAllOverlays(); send({ c: 'extensions' }); };
  }
  const pinnedExtsEl = document.getElementById('pinned-exts');
  function renderPinnedExtensions() {
    if (!pinnedExtsEl) return;
    if (state.incognito || state.guest) {
      pinnedExtsEl.classList.remove('show');
      pinnedExtsEl.innerHTML = '';
      return;
    }
    const list = (state.extensions || []).filter(x => x.enabled && x.pinned).slice(0, 8);
    if (!list.length) {
      pinnedExtsEl.classList.remove('show');
      pinnedExtsEl.innerHTML = '';
      return;
    }
    pinnedExtsEl.classList.add('show');
    let h = '';
    list.forEach((ex, i) => {
      const ch = ((ex.name || 'E').trim()[0] || 'E').toUpperCase();
      h += '<button class="ext-pin-item" data-pext="' + i + '" title="' + esc(ex.name) + '"><span class="ext-mono">' + esc(ch) + '</span></button>';
    });
    pinnedExtsEl.innerHTML = h;
    pinnedExtsEl.querySelectorAll('[data-pext]').forEach(el => {
      el.onclick = () => {
        const ex = list[+el.getAttribute('data-pext')];
        if (!ex) return;
        closeAllOverlays();
        if (ex.popup_path) send({ c: 'ext_open', s: ex.id, u: ex.popup_path, b: true });
        else if (ex.path) send({ c: 'ext_action', s: ex.id });
        else if (ex.options_path) send({ c: 'ext_open', s: ex.id, u: ex.options_path, b: false });
        else send({ c: 'extensions' });
      };
      el.oncontextmenu = (ev) => {
        ev.preventDefault();
        const ex = list[+el.getAttribute('data-pext')];
        if (ex) send({ c: 'ext_pin', s: ex.id });
      };
    });
  }
  const PERM_DEFS = [
    ['location', SVG.pinLoc, 'Location'],
    ['camera', SVG.cam, 'Camera'],
    ['microphone', SVG.mic, 'Microphone'],
    ['notifications', SVG.bell, 'Notifications'],
    ['clipboard', SVG.clip, 'Clipboard'],
    ['sensors', SVG.sensor, 'Motion sensors'],
  ];
  function renderSiteInfo() {
    const host = state.host || '';
    const sch = state.urlScheme || '';
    const sec = state.sec || 'neutral';
    const perms = state.permissions || {};
    const headerTitle = host || (sch === 'rustchrome' ? 'rust-chrome page' : sch === 'file' ? 'Local file' : sch === 'chrome-extension' ? 'Extension page' : 'rust-chrome');
    let h = '<div class="si-head"><span class="si-host" title="' + esc(state.url || host) + '">' + esc(headerTitle) + '</span>'
      + '<button class="btn" id="si-close" style="padding:3px 7px;display:inline-flex;align-items:center;" title="Close">' + SVG.closeX + '</button></div>';
    h += '<div class="si-conn">';
    if (sch === 'rustchrome') {
      h += '<div class="si-title ok">' + SVG.info + '<span>Viewing a secure rust-chrome page</span></div>'
        + '<div class="si-desc">This built-in internal page runs on an isolated <code>rustchrome://</code> origin without external network trackers or third-party cookies.</div>';
    } else if (sch === 'file') {
      h += '<div class="si-title">' + SVG.file + '<span>Viewing a local or shared file</span></div>'
        + '<div class="si-desc">You are viewing a local or shared file stored on your device.</div>';
    } else if (sch === 'chrome-extension') {
      h += '<div class="si-title ok">' + SVG.ext + '<span>Viewing a Chrome extension page</span></div>'
        + '<div class="si-desc">This page belongs to a locally installed WebView2 Chrome extension.</div>';
    } else if (sec === 'secure') {
      h += '<div class="si-title ok">' + SVG.lock + '<span>Connection is secure</span></div>'
        + '<details class="si-cert"><summary>Certificate is valid</summary>'
        + '<div class="si-desc" style="margin-top:4px;"><b>Certificate information</b><br>'
        + 'Your information (for example, passwords or credit card numbers) is private when it is sent to this site.<br>'
        + 'Issued to: ' + esc(host) + '<br>'
        + 'Protocol: TLS / HTTPS (encrypted transport)</div></details>';
    } else if (sec === 'dangerous') {
      h += '<div class="si-title bad">' + SVG.ban + '<span>Dangerous</span></div>'
        + '<div class="si-desc">Dangerous site. Avoid entering passwords or personal details here.</div>';
    } else {
      h += '<div class="si-title warn">' + SVG.warn + '<span>Your connection to this site is not secure</span></div>'
        + '<div class="si-desc">You should not enter any sensitive information on this site (for example, passwords or credit cards), because it could be stolen by attackers.</div>';
    }
    h += '</div>';
    if (host) {
      if (siteDataClearedHost && siteDataClearedHost !== host) siteDataClearedHost = '';
      const isCleared = siteDataClearedHost === host;
      const hasCustom = PERM_DEFS.some(([k]) => (perms[k] || 'ask') !== 'ask');
      h += '<div class="sep"></div>'
        + '<div class="si-perm-head"><h4>Permissions</h4>'
        + (hasCustom ? '<button class="btn" id="si-reset" style="padding:2px 8px;font-size:11px;">Reset permissions</button>' : '')
        + '</div>';
      for (const [k, ico, label] of PERM_DEFS) {
        const val = perms[k] || 'ask';
        h += '<div class="si-perm-row"><span class="si-perm-lbl"><span class="mi-ic">' + ico + '</span><span>' + label + '</span></span>'
          + '<select class="btn si-sel" data-si-kind="' + k + '">'
          + '<option value="ask"' + (val === 'ask' ? ' selected' : '') + '>Ask (default)</option>'
          + '<option value="allow"' + (val === 'allow' ? ' selected' : '') + '>Allow</option>'
          + '<option value="block"' + (val === 'block' ? ' selected' : '') + '>Block</option>'
          + '</select></div>';
      }
      h += '<div class="sep"></div>'
        + '<div class="menu-item" id="si-cookies"><span style="display:inline-flex;align-items:center;gap:8px;"><span class="mi-ic">' + SVG.cookie + '</span><span>Cookies and site data</span></span><span class="kbd">' + (isCleared ? 'Cleared' : 'Clear') + '</span></div>';
    } else {
      siteDataClearedHost = '';
      h += '<div class="sep"></div>';
    }
    h += '<div class="menu-item" id="si-settings"><span style="display:inline-flex;align-items:center;gap:8px;"><span class="mi-ic">' + SVG.settings + '</span><span>Site settings</span></span><span class="kbd">\u2197</span></div>';
    h += '<div class="menu-item" id="si-whats-new"><span style="display:inline-flex;align-items:center;gap:8px;"><span class="mi-ic">' + SVG.sparkle + '</span><span>What\'s new</span></span><span class="kbd">\u2197</span></div>';
    siteInfo.innerHTML = h;
    document.getElementById('si-close').onclick = () => { siteInfo.classList.remove('open'); syncOverlay(); };
    const rst = document.getElementById('si-reset');
    if (rst) rst.onclick = () => send({ c: 'reset_perms', u: host });
    siteInfo.querySelectorAll('[data-si-kind]').forEach(sel => {
      sel.onchange = () => send({ c: 'set_perm', u: host, k: sel.getAttribute('data-si-kind'), s: sel.value });
    });
    const ck = document.getElementById('si-cookies');
    if (ck) {
      ck.onclick = () => {
        siteDataClearedHost = host;
        send({ c: 'clear_site_data', u: host });
        const badge = ck.querySelector('.kbd');
        if (badge) badge.textContent = 'Cleared';
      };
    }
    document.getElementById('si-settings').onclick = () => { closeAllOverlays(); send({ c: 'site_settings' }); };
    document.getElementById('si-whats-new').onclick = () => { closeAllOverlays(); send({ c: 'help' }); };
  }
  function openTabMenuAt(id, x, y) {
    const t = state.tabs.find(x => x.id === id);
    if (!t) return;
    panel.classList.remove('open');
    siteInfo.classList.remove('open');
    extDrop.classList.remove('open');
    mediaPop.classList.remove('open');
    stopMediaPoll();
    hideTabHover(true);
    dlDrop.classList.remove('open');
    omniDrop.classList.remove('open');
    const isWeb = (t.url || '').startsWith('http://') || (t.url || '').startsWith('https://');
    const canSleepMenu = t.sleeping || (t.id !== state.activeId && !t.pinned && !t.audible && isWeb);
    const vtabsOn = !!(state.settings && state.settings.vertical_tabs);
    tabMenu.innerHTML = ''
      + '<div class="mi" data-m="newtab">New tab to the right</div>'
      + (state.canReopen ? '<div class="mi" data-m="reopen">Reopen closed tab</div>' : '')
      + '<div class="sep"></div>'
      + '<div class="mi" data-m="reload">Reload</div>'
      + '<div class="mi" data-m="duplicate">Duplicate</div>'
      + '<div class="mi" data-m="pin">' + (t.pinned ? 'Unpin' : 'Pin') + '</div>'
      + '<div class="mi" data-m="' + (isWeb ? 'mute_site' : 'mute') + '">'
      + (isWeb ? (t.siteMuted ? 'Unmute site' : 'Mute site') : (t.muted ? 'Unmute tab' : 'Mute tab')) + '</div>'
      + (t.hasMedia ? '<div class="mi" data-m="pip">' + (t.inPip ? 'Exit Picture-in-Picture' : 'Picture-in-Picture') + '</div>' : '')
      + (canSleepMenu ? '<div class="mi" data-m="' + (t.sleeping ? 'wake' : 'sleep') + '">' + (t.sleeping ? 'Wake tab' : 'Sleep this tab') + '</div>' : '')
      + '<div class="sep"></div>'
      + (t.group ? '<div class="mi" data-m="group_remove">Remove from group</div>' : '')
      + '<div class="mi" data-m="group_new">' + (t.group ? 'Move to new group' : 'Add tab to new group') + '</div>'
      + existingGroups(t).map(gk => {
          const g = parseGroup(gk);
          return '<div class="mi" data-m="group_add" data-gk="' + esc(gk) + '" style="padding-left:26px;">'
            + '<span style="display:inline-block;width:8px;height:8px;border-radius:50%;background:' + (GRP_COLORS[Math.min(g.color, 8)] || GRP_COLORS[0]) + ';margin-right:7px;"></span>'
            + esc(g.name || 'Unnamed group') + '</div>';
        }).join('')
      + '<div class="sep"></div>'
      + '<div class="mi" data-m="move_new_win">Move tab to new window</div>'
      + ((Array.isArray(state.otherWindows) && state.otherWindows.length)
          ? '<div class="mi" style="font-size:11px;color:var(--fg2);padding:4px 14px 2px;pointer-events:none;">Move tab to another window</div>'
            + state.otherWindows.slice(0, 5).map(ow =>
              '<div class="mi" data-m="move_to_win" data-wtok="' + ow.token + '" style="padding-left:22px;">'
              + esc(ow.title || 'Window') + ' <span style="color:var(--fg2);font-size:11px;">(' + (ow.tabCount || 1) + ')</span></div>'
            ).join('')
          : '')
      + '<div class="sep"></div>'
      + (t.id !== state.activeId && state.splitTabId !== t.id
          ? '<div class="mi" data-m="split_with">Open in split view (right pane)</div>'
          : (t.id === state.activeId && !state.splitTabId
              ? '<div class="mi" data-m="split_new">Split view with new tab</div>'
              : ''))
      + (state.splitTabId
          ? '<div class="mi" data-m="split_swap">Swap split panes</div><div class="mi" data-m="split_close">Close split view</div>'
          : '')
      + '<div class="mi" data-m="vertical_tabs">' + (vtabsOn ? 'Turn off vertical tabs' : 'Turn on vertical tabs') + '</div>'
      + '<div class="sep"></div>'
      + '<div class="mi" data-m="close">Close</div>'
      + '<div class="mi" data-m="close_others">Close other tabs</div>'
      + (countDuplicateTabs() > 0 ? '<div class="mi" data-m="close_dups">Close duplicate tabs (' + countDuplicateTabs() + ')</div>' : '')
      + '<div class="mi" data-m="close_left">Close tabs to the left</div>'
      + '<div class="mi" data-m="close_right">Close tabs to the right</div>';
    tabMenu.style.left = Math.min(Math.max(6, x), Math.max(6, window.innerWidth - 220)) + 'px';
    tabMenu.style.top = Math.min(Math.max(6, y), Math.max(6, window.innerHeight - 380)) + 'px';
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
        else if (m === 'mute_site') send({ c: 'mute_site', i: id });
        else if (m === 'pip') send({ c: 'pip', i: id });
        else if (m === 'sleep') send({ c: 'sleep_tab', i: id });
        else if (m === 'wake') send({ c: 'wake_tab', i: id });
        else if (m === 'group_new') send({ c: 'group_new', i: id });
        else if (m === 'group_remove') send({ c: 'group_remove', i: id });
        else if (m === 'group_add') {
          const g = parseGroup(mi.getAttribute('data-gk'));
          send({ c: 'group_add', i: id, name: g.name, color: g.color });
        }
        else if (m === 'move_new_win') send({ c: 'move_tab_new_window', i: id });
        else if (m === 'move_to_win') send({ c: 'move_tab_to_window', i: id, to: +mi.getAttribute('data-wtok') });
        else if (m === 'split_with') send({ c: 'split_with', i: id });
        else if (m === 'split_new') send({ c: 'split_new_tab' });
        else if (m === 'split_swap') send({ c: 'split_swap' });
        else if (m === 'split_close') send({ c: 'split_close' });
        else if (m === 'vertical_tabs') send({ c: 'vertical_tabs' });
        else if (m === 'close') send({ c: 'close', i: id });
        else if (m === 'close_others') send({ c: 'close_others', i: id });
        else if (m === 'close_dups') send({ c: 'close_duplicates' });
        else if (m === 'close_left') send({ c: 'close_left', i: id });
        else if (m === 'close_right') send({ c: 'close_right', i: id });
        tabMenu.classList.remove('open');
        syncOverlay();
      };
    });
  }
  window.openTabMenuAt = openTabMenuAt;
  strip.addEventListener('contextmenu', (e) => {
    const el = e.target.closest('.tab');
    if (!el) return;
    e.preventDefault();
    openTabMenuAt(+el.dataset.id, e.clientX, 38);
  });
  function countDuplicateTabs() {
    const seen = new Set();
    let dups = 0;
    (state.tabs || []).forEach(t => {
      const raw = String(t.url || '').trim().split('#')[0];
      if (!raw || raw === 'about:blank' || raw === 'rustchrome://newtab') return;
      if (seen.has(raw)) dups++;
      else seen.add(raw);
    });
    return dups;
  }
  function existingGroups(currentTab) {
    const seen = [];
    (state.tabs || []).forEach(t => {
      if (!t.group) return;
      const gk = gkey(t.group);
      if (seen.includes(gk)) return;
      if (currentTab && currentTab.group && gk === gkey(currentTab.group)) return;
      seen.push(gk);
    });
    return seen;
  }
  function openGroupMenu(x, y, g) {
    panel.classList.remove('open');
    siteInfo.classList.remove('open');
    extDrop.classList.remove('open');
    mediaPop.classList.remove('open');
    stopMediaPoll();
    hideTabHover(true);
    dlDrop.classList.remove('open');
    omniDrop.classList.remove('open');
    tabSearchEl.classList.remove('open');
    const gk = gkey(g);
    const savedMatch = (state.savedGroups || []).find(sg => sg.name === g.name && sg.color === g.color);
    tabMenu.innerHTML = ''
      + '<div style="padding:6px 14px 2px;color:var(--fg2);font-size:11px;text-transform:uppercase;letter-spacing:.4px;">Name this group</div>'
      + '<input class="gname" id="g-rename" placeholder="Group name" value="' + esc(g.name) + '">'
      + '<div class="sw-row">'
      + GRP_COLORS.map((hex, i) => '<button class="swatch-mini' + (i === g.color ? ' on' : '') + '" data-gc="' + i + '" title="' + GRP_NAMES[i] + '" style="background:' + hex + ';"></button>').join('')
      + '</div>'
      + '<div class="sep"></div>'
      + (state.incognito ? '' : '<div class="mi" data-gm="save_grp">' + (savedMatch ? '&#10003; Saved on bookmarks bar (update)' : 'Save group') + '</div>')
      + (savedMatch ? '<div class="mi" data-gm="unsave_grp">Delete saved group</div>' : '')
      + '<div class="mi" data-gm="new_tab">New tab in group</div>'
      + '<div class="mi" data-gm="move_new_win">Move group to new window</div>'
      + '<div class="mi" data-gm="ungroup">Ungroup</div>'
      + '<div class="mi" data-gm="close">Close group</div>';
    tabMenu.style.left = Math.min(Math.max(6, x), Math.max(6, window.innerWidth - 240)) + 'px';
    tabMenu.style.top = Math.min(Math.max(6, y), Math.max(6, window.innerHeight - 280)) + 'px';
    tabMenu.classList.add('open');
    syncOverlay();
    const rename = document.getElementById('g-rename');
    const applyRename = () => send({ c: 'group_update', g_name: g.name, g_color: g.color, name: rename.value, color: g.color });
    rename.onkeydown = (e) => { if (e.key === 'Enter') { applyRename(); tabMenu.classList.remove('open'); syncOverlay(); } };
    rename.onblur = applyRename;
    tabMenu.querySelectorAll('.swatch-mini').forEach(sw => {
      sw.onclick = () => send({ c: 'group_update', g_name: g.name, g_color: g.color, name: g.name, color: +sw.getAttribute('data-gc') });
    });
    tabMenu.querySelectorAll('.mi[data-gm]').forEach(mi => {
      mi.onclick = () => {
        const m = mi.getAttribute('data-gm');
        if (m === 'save_grp') send({ c: 'saved_group_save', name: g.name, color: g.color, b: true });
        else if (m === 'unsave_grp' && savedMatch) send({ c: 'saved_group_del', i: savedMatch.id });
        else if (m === 'new_tab') send({ c: 'group_new_tab', name: g.name, color: g.color });
        else if (m === 'move_new_win') send({ c: 'move_group_new_window', name: g.name, color: g.color });
        else if (m === 'ungroup') send({ c: 'group_ungroup', name: g.name, color: g.color });
        else if (m === 'close') send({ c: 'group_close', name: g.name, color: g.color });
        tabMenu.classList.remove('open');
        syncOverlay();
      };
    });
  }
  window.openGroupMenuAt = (g, x, y) => openGroupMenu(x, y, g);
  document.body.addEventListener('contextmenu', (e) => {
    if (!e.target.closest('#strip')) { tabMenu.classList.remove('open'); syncOverlay(); }
  });
  let paletteMode = false;
  function paletteCommands() {
    const s = state.settings || {};
    return [
      { id: 'newtab', icon: SVG.plus, title: 'New tab', sub: 'Ctrl+T', run: () => send({ c: 'newtab' }) },
      { id: 'newwin', icon: SVG.win, title: 'New window', sub: 'Ctrl+N', run: () => send({ c: 'new_window' }) },
      { id: 'inco', icon: SVG.inco, title: 'New Incognito window', sub: 'Ctrl+Shift+N', run: () => send({ c: 'incognito' }) },
      { id: 'guest', icon: SVG.guest, title: 'Open Guest window', sub: 'Temporary browsing session', run: () => send({ c: 'guest' }) },
      { id: 'splitnew', icon: SVG.split, title: state.splitTabId ? 'Close split view' : 'Split view with new tab', sub: 'Side-by-side panes', run: () => send({ c: state.splitTabId ? 'split_close' : 'split_new_tab' }) },
      ...(state.splitTabId ? [{ id: 'splitswap', icon: SVG.swap, title: 'Swap split panes', sub: 'Left \u2194 Right', run: () => send({ c: 'split_swap' }) }] : []),
      { id: 'reader', icon: SVG.book, title: 'Open in reading mode', sub: 'Clean article view', run: () => send({ c: 'reading_mode' }) },
      { id: 'qr', icon: SVG.qr, title: 'Create QR Code for this page', sub: 'Local SVG generator', run: () => send({ c: 'qr_code', u: state.url || '' }) },
      ...((state.urlScheme === 'http' || state.urlScheme === 'https') && !state.appMode ? [{ id: 'install_app', icon: SVG.app, title: 'Install page as app\u2026', sub: 'Open in standalone app window', run: () => send({ c: 'install_app' }) }] : []),
      ...(state.appMode ? [{ id: 'open_in_browser', icon: SVG.win, title: 'Open in rust-chrome', sub: 'Move app tab to browser window', run: () => send({ c: 'open_in_browser' }) }] : []),
      { id: 'bmbar', icon: SVG.starFill, title: s.show_bookmarks_bar ? 'Hide bookmarks bar' : 'Show bookmarks bar', sub: 'Ctrl+Shift+B', run: () => send({ c: 'bookmarks_bar' }) },
      { id: 'vtabs', icon: SVG.split, title: s.vertical_tabs ? 'Turn off vertical tabs' : 'Switch to vertical tabs', sub: 'Sidebar layout', run: () => send({ c: 'vertical_tabs' }) },
      { id: 'sp_toggle', icon: SVG.split, title: state.sidePanelOpen ? 'Hide side panel' : 'Show side panel', sub: 'Bookmarks, Reading list, History', run: () => send({ c: 'side_panel_toggle' }) },
      { id: 'sp_rl', icon: SVG.book, title: 'Show reading list', sub: 'Side panel', run: () => send({ c: 'side_panel_open', s: 'reading' }) },
      { id: 'rl_add', icon: SVG.plus, title: 'Add tab to reading list', sub: 'Read later', run: () => send({ c: 'rl_add_current' }) },
      { id: 'theme', icon: SVG.moon, title: s.theme === 'dark' ? 'Switch to light theme' : 'Switch to dark theme', sub: 'Appearance', run: () => send({ c: 'theme' }) },
      { id: 'bm', icon: SVG.starOutline, title: 'Open bookmark manager', sub: 'Ctrl+Shift+O', run: () => send({ c: 'bookmarks' }) },
      { id: 'hist', icon: SVG.hist, title: 'History', sub: 'Ctrl+H', run: () => send({ c: 'history' }) },
      { id: 'dl', icon: SVG.dl, title: 'Downloads', sub: 'Ctrl+J', run: () => send({ c: 'downloads' }) },
      { id: 'ext', icon: SVG.ext, title: 'Extensions', sub: 'Manage Chrome extensions', run: () => send({ c: 'extensions' }) },
      { id: 'tasks', icon: SVG.chart, title: 'Task manager', sub: 'Shift+Esc', run: () => send({ c: 'tasks' }) },
      { id: 'set', icon: SVG.settings, title: 'Settings', sub: 'rustchrome://settings', run: () => send({ c: 'settings' }) },
      { id: 'safety', icon: SVG.shield, title: 'Safety check', sub: 'Passwords, Privacy Shield & Extensions', run: () => send({ c: 'nav', u: 'rustchrome://settings#sec-safety' }) },
      { id: 'translate', icon: SVG.translate, title: 'Translate this page', sub: 'Google Translate', run: () => send({ c: 'translate_page', s: '', b: false }) },
      ...((state.urlScheme === 'http' || state.urlScheme === 'https') ? [
        { id: 'viewsrc', icon: SVG.info, title: 'View page source', sub: 'Ctrl+U', run: () => send({ c: 'view_source' }) },
        { id: 'copyhl', icon: SVG.clip, title: 'Copy link to highlight', sub: '#:~:text= selected text', run: () => send({ c: 'copy_highlight' }) },
        { id: 'copyclean', icon: SVG.shield, title: 'Copy clean link', sub: 'Strip utm/tracking query params', run: () => send({ c: 'copy_clean_link' }) },
        { id: 'shotvis', icon: SVG.cam, title: 'Capture screenshot (Visible)', sub: 'Save PNG + copy to clipboard', run: () => send({ c: 'screenshot', b: false, k: 'copy' }) },
        { id: 'shotfull', icon: SVG.cam, title: 'Capture full page screenshot', sub: 'Full scrolling PNG to Downloads', run: () => send({ c: 'screenshot', b: true, k: '' }) }
      ] : []),
      ...(countDuplicateTabs() > 0 ? [{
        id: 'closedups',
        icon: SVG.trash,
        title: 'Close duplicate tabs (' + countDuplicateTabs() + ')',
        sub: 'Keep active/pinned/first per URL',
        run: () => send({ c: 'close_duplicates' })
      }] : []),
      ...((!state.incognito && !state.guest && !state.appMode && Array.isArray(state.workspaces)) ? state.workspaces.map(w => ({
        id: 'ws_' + w.id,
        icon: SVG.win,
        title: 'Workspace: ' + w.name,
        sub: w.id === state.activeWorkspaceId ? 'Current workspace' : 'Switch workspace (' + (w.tabCount || 0) + ' tabs)',
        run: () => { if (w.id !== state.activeWorkspaceId) send({ c: 'ws_switch', s: w.id }); }
      })) : []),
      ...((Array.isArray(state.savedAddresses) && state.savedAddresses.length && (state.urlScheme === 'http' || state.urlScheme === 'https')) ? [{
        id: 'autofill_addr',
        icon: SVG.pinLoc,
        title: 'Autofill saved address',
        sub: state.savedAddresses[0].name || 'Fill form',
        run: () => send({ c: 'addr_fill_exec', i: state.savedAddresses[0].id })
      }] : []),
      { id: 'clear', icon: SVG.trash, title: 'Delete browsing data\u2026', sub: 'Ctrl+Shift+Del', run: () => send({ c: 'cleardata' }) },
      { id: 'reload', icon: SVG.reload, title: 'Reload page', sub: 'Ctrl+R', run: () => send({ c: 'reload' }) },
      { id: 'hard_reload', icon: SVG.reload, title: 'Hard reload (bypass cache)', sub: 'Ctrl+Shift+R', run: () => send({ c: 'reload_mode', i: 1 }) },
      { id: 'find', icon: SVG.search, title: 'Find in page', sub: 'Ctrl+F', run: () => send({ c: 'find' }) },
      { id: 'print', icon: SVG.print, title: 'Print\u2026', sub: 'Ctrl+P', run: () => send({ c: 'print' }) },
    ];
  }
  function openSearchOrPalette(isPalette) {
    if (tabSearchEl.classList.contains('open') && paletteMode === isPalette) {
      tabSearchEl.classList.remove('open');
      syncOverlay();
      return;
    }
    closeAllOverlays();
    paletteMode = !!isPalette;
    tsQuery = '';
    tsSel = 0;
    tabSearchEl.classList.add('open');
    renderTabSearch();
    syncOverlay();
    const inp = tabSearchEl.querySelector('.ts-input');
    if (inp) inp.focus();
  }
  function toggleTabSearch() { openSearchOrPalette(false); }
  function toggleCommandPalette() { openSearchOrPalette(true); }
  window.toggleTabSearch = toggleTabSearch;
  window.toggleCommandPalette = toggleCommandPalette;
  function paletteEntries() {
    const raw = tsQuery.trim();
    const q = (raw.startsWith('>') ? raw.slice(1) : raw).trim().toLowerCase();
    const wantCmds = paletteMode || raw.startsWith('>');
    const out = [];
    if (wantCmds) {
      for (const cmd of paletteCommands()) {
        if (!q || cmd.title.toLowerCase().includes(q) || cmd.sub.toLowerCase().includes(q)) {
          out.push({ kind: 'cmd', icon: cmd.icon, title: cmd.title, sub: cmd.sub, run: cmd.run });
        }
      }
    }
    for (const t of (state.tabs || [])) {
      if (!q || (t.title || '').toLowerCase().includes(q) || (t.url || '').toLowerCase().includes(q)) {
        out.push({ kind: 'tab', id: t.id, icon: t.pinned ? SVG.pin : SVG.tabSwitch, title: t.title || 'New Tab', sub: t.url || '', group: t.group });
      }
    }
    if (wantCmds && q) {
      for (const b of (state.bookmarks || [])) {
        if ((b.title || '').toLowerCase().includes(q) || (b.url || '').toLowerCase().includes(q)) {
          out.push({ kind: 'bm', icon: SVG.starFill, title: b.title || b.url, sub: b.url, url: b.url });
        }
      }
    }
    return out;
  }
  function renderTabSearch() {
    if (!tabSearchEl.classList.contains('open')) return;
    const entries = paletteEntries();
    const raw = tsQuery.trim();
    const q = (raw.startsWith('>') ? raw.slice(1) : raw).trim().toLowerCase();
    const closed = (paletteMode || raw.startsWith('>')) ? [] : (state.closedTabs || [])
      .map((c, origIdx) => ({ c, origIdx }))
      .filter(x => !q
        || (x.c.title || '').toLowerCase().includes(q)
        || (x.c.url || '').toLowerCase().includes(q));
    if (tsSel >= entries.length) tsSel = Math.max(0, entries.length - 1);
    const ph = paletteMode ? 'Command palette (actions, tabs, bookmarks)\u2026' : 'Search tabs (or type > for commands)';
    let h = '<div class="ts-head"><input class="ts-input" placeholder="' + esc(ph) + '" value="' + esc(tsQuery) + '"></div>';
    const dupTabs = (!paletteMode && !raw.startsWith('>')) ? countDuplicateTabs() : 0;
    if (dupTabs > 0) {
      h += '<div class="ts-item" id="ts-close-dups"><span class="ts-ic">' + SVG.trash + '</span><span class="grow"><div class="ti">Close duplicate tabs (' + dupTabs + ')</div><div class="tu">Keep active/pinned/first tab per URL</div></span></div>';
    }
    if (!entries.length) {
      h += '<div class="ts-empty">' + (paletteMode ? 'No matching commands or tabs' : 'No matching tabs') + '</div>';
    } else {
      h += entries.map((it, i) => '<div class="ts-item' + (i === tsSel ? ' sel' : '') + '" data-pidx="' + i + '">'
        + '<span class="ts-ic">' + it.icon + '</span>'
        + '<span class="grow"><div class="ti">' + esc(it.title) + '</div>'
        + '<div class="tu">' + esc(it.sub) + '</div></span>'
        + (it.group ? '<span style="display:inline-block;width:8px;height:8px;border-radius:50%;background:' + (GRP_COLORS[Math.min(it.group.color, 8)] || GRP_COLORS[0]) + ';"></span>' : '')
        + '</div>').join('');
    }
    if (closed.length) {
      h += '<div class="ts-sec">Recently closed</div>';
      h += closed.map(x => '<div class="ts-item" data-creopen="' + x.origIdx + '">'
        + '<span class="ts-ic">' + SVG.reopen + '</span><span class="grow"><div class="ti">' + esc(x.c.title || x.c.url) + '</div>'
        + '<div class="tu">' + esc(x.c.url) + '</div></span></div>').join('');
    }
    tabSearchEl.innerHTML = h;
    const runEntry = (it) => {
      if (!it) return;
      tabSearchEl.classList.remove('open');
      syncOverlay();
      if (it.kind === 'cmd') it.run();
      else if (it.kind === 'tab') send({ c: 'activate', i: it.id });
      else if (it.kind === 'bm') send({ c: 'nav', u: it.url });
    };
    const inp = tabSearchEl.querySelector('.ts-input');
    inp.oninput = () => {
      tsQuery = inp.value;
      tsSel = 0;
      renderTabSearch();
      const again = tabSearchEl.querySelector('.ts-input');
      if (again) { again.focus(); again.setSelectionRange(again.value.length, again.value.length); }
    };
    inp.onkeydown = (e) => {
      if (e.key === 'ArrowDown') { e.preventDefault(); tsSel = Math.min(tsSel + 1, Math.max(entries.length - 1, 0)); renderTabSearch(); tabSearchEl.querySelector('.ts-input').focus(); }
      else if (e.key === 'ArrowUp') { e.preventDefault(); tsSel = Math.max(tsSel - 1, 0); renderTabSearch(); tabSearchEl.querySelector('.ts-input').focus(); }
      else if (e.key === 'Enter') { e.preventDefault(); runEntry(entries[tsSel]); }
      else if (e.key === 'Escape') { e.preventDefault(); closeAllOverlays(); }
    };
    tabSearchEl.querySelectorAll('[data-pidx]').forEach(el => {
      el.onclick = () => runEntry(entries[+el.getAttribute('data-pidx')]);
    });
    tabSearchEl.querySelectorAll('[data-creopen]').forEach(el => {
      el.onclick = () => {
        send({ c: 'reopen_closed_at', i: +el.getAttribute('data-creopen') });
        closeAllOverlays();
      };
    });
    const dupEl = document.getElementById('ts-close-dups');
    if (dupEl) dupEl.onclick = () => { closeAllOverlays(); send({ c: 'close_duplicates' }); };
  }
  window.openQrModal = (url, svg) => {
    const existingWrap = document.getElementById('qr-svg-wrap');
    if (qrPop.classList.contains('open') && existingWrap) {
      existingWrap.innerHTML = svg || '<span style="color:#5f6368;font-size:12px;">Enter URL or text</span>';
      const qrDl = document.getElementById('qr-dl');
      if (qrDl) {
        qrDl.disabled = !svg;
        qrDl.onclick = !svg ? null : () => {
          const blob = new Blob([svg], { type: 'image/svg+xml' });
          const a = document.createElement('a');
          a.href = URL.createObjectURL(blob);
          a.download = 'rust-chrome-qr.svg';
          a.click();
          setTimeout(() => URL.revokeObjectURL(a.href), 1500);
        };
      }
      return;
    }
    closeAllOverlays();
    qrPop.innerHTML = ''
      + '<div class="si-head" style="padding:0 0 8px;"><b>Create QR Code</b>'
      + '<button class="btn" id="qr-close" style="padding:1px 7px;">&times;</button></div>'
      + '<div class="qr-box" id="qr-svg-wrap">' + (svg || '<span style="color:#5f6368;font-size:12px;">Enter URL or text</span>') + '</div>'
      + '<input class="inline-input" id="qr-inp" style="width:100%;" value="' + esc(url || '') + '" placeholder="URL or text">'
      + '<div class="bp-acts">'
      + '  <button class="btn" id="qr-dl"' + (svg ? '' : ' disabled') + '>Download SVG</button>'
      + '</div>';
    qrPop.classList.add('open');
    syncOverlay();
    document.getElementById('qr-close').onclick = () => { qrPop.classList.remove('open'); syncOverlay(); };
    const qrInp = document.getElementById('qr-inp');
    let qrDebounce = null;
    qrInp.oninput = () => {
      clearTimeout(qrDebounce);
      qrDebounce = setTimeout(() => send({ c: 'qr_code', u: qrInp.value }), 120);
    };
    const qrDl = document.getElementById('qr-dl');
    if (qrDl && svg) {
      qrDl.onclick = () => {
        const blob = new Blob([svg], { type: 'image/svg+xml' });
        const a = document.createElement('a');
        a.href = URL.createObjectURL(blob);
        a.download = 'rust-chrome-qr.svg';
        a.click();
        setTimeout(() => URL.revokeObjectURL(a.href), 1500);
      };
    }
  };
  window.openDownloadSafetyModal = (dl) => {
    if (!dl) return;
    closeAllOverlays();
    dlDangerModal.innerHTML = ''
      + '<div class="dlm-card">'
      + '  <div class="dlm-title">' + SVG.warn + '<span>Dangerous file blocked</span></div>'
      + '  <div class="dlm-file">' + esc(dl.filename || 'download') + '</div>'
      + '  <div class="dlm-desc">Executable files or scripts can harm your device. Only keep files from sources you trust.<br><span style="opacity:.8;">' + esc(dl.url || '') + '</span></div>'
      + '  <div class="dlm-acts">'
      + '    <button class="btn" id="dlm-keep">Keep anyway</button>'
      + '    <button class="btn pri" id="dlm-discard">Discard file</button>'
      + '  </div>'
      + '</div>';
    dlDangerModal.classList.add('open');
    syncOverlay();
    document.getElementById('dlm-keep').onclick = () => {
      dlDangerModal.classList.remove('open');
      syncOverlay();
      send({ c: 'keep_download', i: dl.id });
    };
    document.getElementById('dlm-discard').onclick = () => {
      dlDangerModal.classList.remove('open');
      syncOverlay();
      send({ c: 'discard_download', i: dl.id });
    };
  };
  window.openClearDataModal = () => {
    closeAllOverlays();
    clearModal.innerHTML = ''
      + '<div class="cd-card">'
      + '  <div class="cd-head"><span>Delete browsing data</span><button class="btn" id="cd-x" style="padding:1px 8px;">&times;</button></div>'
      + '  <div class="bp-row"><label style="width:84px;">Time range</label>'
      + '    <select class="inline-input" id="cd-range">'
      + '      <option value="hour">Last hour</option>'
      + '      <option value="day" selected>Last 24 hours</option>'
      + '      <option value="week">Last 7 days</option>'
      + '      <option value="month">Last 4 weeks</option>'
      + '      <option value="all">All time</option>'
      + '    </select>'
      + '  </div>'
      + '  <label class="cd-chk"><input type="checkbox" id="cd-hist" checked><div><b>Browsing history</b><span>Clears history and omnibox suggestions</span></div></label>'
      + '  <label class="cd-chk"><input type="checkbox" id="cd-cook" checked><div><b>Cookies and other site data</b><span>Signs you out of most sites</span></div></label>'
      + '  <label class="cd-chk"><input type="checkbox" id="cd-cach" checked><div><b>Cached images and files</b><span>Frees up space; sites reload fresh assets</span></div></label>'
      + '  <div class="dlm-acts">'
      + '    <button class="btn" id="cd-cancel">Cancel</button>'
      + '    <button class="btn pri" id="cd-go">Delete data</button>'
      + '  </div>'
      + '</div>';
    clearModal.classList.add('open');
    syncOverlay();
    const closeCd = () => { clearModal.classList.remove('open'); syncOverlay(); };
    document.getElementById('cd-x').onclick = closeCd;
    document.getElementById('cd-cancel').onclick = closeCd;
    document.getElementById('cd-go').onclick = () => {
      const range = document.getElementById('cd-range').value || 'all';
      const history = !!document.getElementById('cd-hist').checked;
      const cookies = !!document.getElementById('cd-cook').checked;
      const cache = !!document.getElementById('cd-cach').checked;
      closeCd();
      if (history || cookies || cache) {
        send({ c: 'clear_data_exec', s: range, history, cookies, cache });
      }
    };
  };
  function openBmEditPop(mode, opts, anchorX, anchorY) {
    closeAllOverlays();
    const folders = [''].concat(Array.isArray(state.bookmarkFolders) ? state.bookmarkFolders : []);
    if (opts && opts.folder && !folders.includes(opts.folder)) folders.push(opts.folder);
    const fOpts = folders.map(f => {
      const sel = (opts && opts.folder === f) ? ' selected' : '';
      return '<option value="' + esc(f) + '"' + sel + '>' + esc(f || 'Bookmarks bar') + '</option>';
    }).join('');
    if (mode === 'add_folder' || mode === 'rename_folder') {
      const isRen = mode === 'rename_folder';
      bmEditPop.innerHTML = ''
        + '<div class="bp-title">' + (isRen ? 'Rename folder' : 'New folder') + '</div>'
        + '<div class="bp-row"><label>Name</label><input class="inline-input" id="bme-name" value="' + esc((opts && opts.folder) || '') + '" placeholder="Folder name"></div>'
        + '<div class="bp-acts"><button class="btn" id="bme-can">Cancel</button><button class="btn pri" id="bme-ok">Save</button></div>';
    } else {
      const isEdit = mode === 'edit_bm';
      bmEditPop.innerHTML = ''
        + '<div class="bp-title">' + (isEdit ? 'Edit bookmark' : 'Add page') + '</div>'
        + '<div class="bp-row"><label>Name</label><input class="inline-input" id="bme-name" value="' + esc((opts && opts.title) || '') + '" placeholder="Name"></div>'
        + '<div class="bp-row"><label>URL</label><input class="inline-input" id="bme-url" value="' + esc((opts && opts.url) || '') + '" placeholder="https://example.com"></div>'
        + '<div class="bp-row"><label>Folder</label><select class="inline-input" id="bme-folder">' + fOpts + '</select></div>'
        + '<div class="bp-acts"><button class="btn" id="bme-can">Cancel</button><button class="btn pri" id="bme-ok">Save</button></div>';
    }
    bmEditPop.style.left = Math.min(Math.max(8, anchorX || 120), Math.max(8, window.innerWidth - 325)) + 'px';
    bmEditPop.style.top = Math.min(Math.max(8, anchorY || 118), Math.max(8, window.innerHeight - 220)) + 'px';
    bmEditPop.classList.add('open');
    syncOverlay();
    document.getElementById('bme-can').onclick = () => { bmEditPop.classList.remove('open'); syncOverlay(); };
    const nameEl = document.getElementById('bme-name');
    const saveFn = () => {
      const n = (nameEl.value || '').trim();
      if (mode === 'add_folder') {
        if (n) send({ c: 'bookmark_add_folder', name: n });
      } else if (mode === 'rename_folder') {
        if (n && opts && opts.folder) send({ c: 'bookmark_rename_folder', g_name: opts.folder, name: n });
      } else if (mode === 'edit_bm' && opts) {
        const u = (document.getElementById('bme-url').value || '').trim();
        const f = document.getElementById('bme-folder').value || '';
        if (u) send({ c: 'bookmark_rename', i: opts.idx, s: n, u, f });
      } else {
        const u = (document.getElementById('bme-url').value || '').trim();
        const f = document.getElementById('bme-folder').value || '';
        if (u) send({ c: 'bookmark_add_entry', name: n || u, u, s: f });
      }
      bmEditPop.classList.remove('open');
      syncOverlay();
    };
    document.getElementById('bme-ok').onclick = saveFn;
    nameEl.onkeydown = (e) => { if (e.key === 'Enter') saveFn(); };
    nameEl.focus(); nameEl.select();
  }
  function openBmFolderDrop(folderName, btn) {
    const isSame = bmFolderDrop.classList.contains('open') && bmFolderDrop.dataset.folder === folderName;
    closeAllOverlays();
    if (isSame) return;
    const items = (state.bookmarks || []).filter(b => b.folder === folderName);
    const urls = items.map(b => b.url);
    let h = '<div class="si-head"><b>' + esc(folderName) + '</b><span class="kbd">' + items.length + '</span></div>';
    if (!items.length) {
      h += '<div class="ext-sub">Folder is empty</div>';
    } else {
      items.forEach(b => {
        h += '<div class="mi" data-bmf-u="' + esc(b.url) + '" title="' + esc(b.url) + '">' + esc(b.title || b.url) + '</div>';
      });
      h += '<div class="sep"></div>'
        + '<div class="mi" id="bmf-open-all">Open all (' + items.length + ')</div>'
        + '<div class="mi" id="bmf-open-win">Open all in new window</div>';
    }
    const r = btn.getBoundingClientRect();
    bmFolderDrop.dataset.folder = folderName;
    bmFolderDrop.innerHTML = h;
    bmFolderDrop.style.left = Math.min(Math.max(8, r.left), Math.max(8, window.innerWidth - 260)) + 'px';
    bmFolderDrop.style.top = (r.bottom + 4) + 'px';
    bmFolderDrop.classList.add('open');
    syncOverlay();
    bmFolderDrop.querySelectorAll('[data-bmf-u]').forEach(el => {
      el.onclick = () => { closeAllOverlays(); send({ c: 'nav', u: el.getAttribute('data-bmf-u') }); };
      el.onauxclick = (ev) => {
        if (ev.button === 1) {
          ev.preventDefault();
          closeAllOverlays();
          send({ c: 'nav_new_tab', u: el.getAttribute('data-bmf-u') });
        }
      };
    });
    const oa = document.getElementById('bmf-open-all');
    if (oa) oa.onclick = () => {
      closeAllOverlays();
      urls.forEach(u => send({ c: 'nav_new_tab', u }));
    };
    const ow = document.getElementById('bmf-open-win');
    if (ow) ow.onclick = () => {
      closeAllOverlays();
      send({ c: 'open_urls_new_window', urls });
    };
  }
  function openBmContextMenu(x, y, ctx) {
    closeAllOverlays();
    let h = '';
    if (ctx.kind === 'bm') {
      h += '<div class="mi" data-bma="open_tab">Open in new tab</div>'
        + '<div class="mi" data-bma="open_win">Open in new window</div>'
        + '<div class="mi" data-bma="open_inco">Open in Incognito window</div>'
        + '<div class="sep"></div>'
        + '<div class="mi" data-bma="edit_bm">Edit\u2026</div>'
        + '<div class="mi" data-bma="del_bm">Delete</div>'
        + '<div class="sep"></div>';
    } else if (ctx.kind === 'folder') {
      h += '<div class="mi" data-bma="open_all">Open all</div>'
        + '<div class="mi" data-bma="open_all_win">Open all in new window</div>'
        + '<div class="sep"></div>'
        + '<div class="mi" data-bma="ren_folder">Rename\u2026</div>'
        + '<div class="mi" data-bma="del_folder">Delete folder</div>'
        + '<div class="sep"></div>';
    } else if (ctx.kind === 'sgrp' && ctx.sg) {
      h += '<div class="mi" data-bma="sg_open">Open group</div>'
        + '<div class="mi" data-bma="sg_win">Open all in new window</div>'
        + '<div class="sep"></div>'
        + '<div class="mi" data-bma="sg_unpin">Hide from bookmarks bar</div>'
        + '<div class="mi" data-bma="sg_del">Delete saved group</div>'
        + '<div class="sep"></div>';
    }
    h += '<div class="mi" data-bma="add_page">Add page\u2026</div>'
      + '<div class="mi" data-bma="add_folder">Add folder\u2026</div>'
      + '<div class="sep"></div>'
      + '<div class="mi" data-bma="toggle_bar">&#10003; Show bookmarks bar</div>'
      + '<div class="mi" data-bma="mgr">Bookmark manager</div>';
    bmMenu.innerHTML = h;
    bmMenu.style.left = Math.min(Math.max(8, x), Math.max(8, window.innerWidth - 230)) + 'px';
    bmMenu.style.top = Math.min(Math.max(8, y), Math.max(8, window.innerHeight - 320)) + 'px';
    bmMenu.classList.add('open');
    syncOverlay();
    bmMenu.querySelectorAll('[data-bma]').forEach(el => {
      el.onclick = () => {
        const a = el.getAttribute('data-bma');
        bmMenu.classList.remove('open');
        syncOverlay();
        if (a === 'open_tab' && ctx.bm) send({ c: 'nav_new_tab', u: ctx.bm.url });
        else if (a === 'open_win' && ctx.bm) send({ c: 'open_urls_new_window', urls: [ctx.bm.url] });
        else if (a === 'open_inco' && ctx.bm) send({ c: 'open_incognito_url', u: ctx.bm.url });
        else if (a === 'edit_bm' && ctx.bm) openBmEditPop('edit_bm', ctx.bm, x, y);
        else if (a === 'del_bm' && ctx.bm) send({ c: 'bookmark_del', i: ctx.bm.idx });
        else if (a === 'open_all') ctx.folderUrls.forEach(u => send({ c: 'nav_new_tab', u }));
        else if (a === 'open_all_win' && ctx.folderUrls.length) send({ c: 'open_urls_new_window', urls: ctx.folderUrls });
        else if (a === 'ren_folder') openBmEditPop('rename_folder', { folder: ctx.folder }, x, y);
        else if (a === 'del_folder') send({ c: 'bookmark_delete_folder', name: ctx.folder });
        else if (a === 'sg_open' && ctx.sg) send({ c: 'saved_group_open', i: ctx.sg.id, b: false });
        else if (a === 'sg_win' && ctx.sg) send({ c: 'saved_group_open', i: ctx.sg.id, b: true });
        else if (a === 'sg_unpin' && ctx.sg) send({ c: 'saved_group_pin', i: ctx.sg.id });
        else if (a === 'sg_del' && ctx.sg) send({ c: 'saved_group_del', i: ctx.sg.id });
        else if (a === 'add_page') openBmEditPop('add_bm', { title: '', url: state.url && state.url.startsWith('http') ? state.url : '', folder: ctx.folder || '' }, x, y);
        else if (a === 'add_folder') openBmEditPop('add_folder', { folder: '' }, x, y);
        else if (a === 'toggle_bar') send({ c: 'bookmarks_bar' });
        else if (a === 'mgr') send({ c: 'bookmarks' });
      };
    });
  }
  bmbar.addEventListener('contextmenu', (e) => {
    if (e.target === bmbar || !e.target.closest('.bm-chip')) {
      e.preventDefault();
      e.stopPropagation();
      openBmContextMenu(e.clientX, e.clientY, { kind: 'bar' });
    }
  });
  function renderBookmarksBar() {
    const show = !state.guest && !!(state.settings && state.settings.show_bookmarks_bar);
    document.body.classList.toggle('has-bmbar', show);
    if (!show) return;
    const all = state.bookmarks || [];
    const folderSet = [];
    (Array.isArray(state.bookmarkFolders) ? state.bookmarkFolders : []).forEach(f => {
      if (f && !folderSet.includes(f)) folderSet.push(f);
    });
    all.forEach(b => {
      if (b.folder && !folderSet.includes(b.folder)) folderSet.push(b.folder);
    });
    const savedBar = (Array.isArray(state.savedGroups) ? state.savedGroups : []).filter(sg => sg.pinned_to_bar !== false);
    const rootItems = all.filter(b => !b.folder).slice(0, 16);
    let h = '';
    savedBar.slice(0, 6).forEach(sg => {
      const hex = GRP_COLORS[Math.min(sg.color || 0, 8)] || GRP_COLORS[0];
      const cnt = (sg.tabs && sg.tabs.length) || 0;
      h += '<button class="bm-chip bm-sgrp" data-bm-sg="' + sg.id + '" title="Saved tab group (' + cnt + ' tabs)">'
        + '<span class="sgd" style="background:' + hex + ';"></span><span>' + esc(sg.name || 'Group') + '</span></button>';
    });
    folderSet.slice(0, 8).forEach(f => {
      h += '<button class="bm-chip bm-folder" data-bm-folder="' + esc(f) + '" title="' + esc(f) + '">' + SVG.folder + '<span>' + esc(f) + '</span></button>';
    });
    if (!savedBar.length && !folderSet.length && !rootItems.length) {
      h += '<span style="color:var(--fg2);font-size:11.5px;padding:0 6px;">Bookmarks you add appear here (Ctrl+D)</span>';
    } else {
      for (const b of rootItems) {
        h += '<button class="bm-chip" data-bmbar-u="' + esc(b.url) + '" data-bm-idx="' + b.idx + '" title="' + esc((b.title || b.url) + '\n' + b.url) + '">' + SVG.starOutline + '<span>' + esc(b.title || b.url) + '</span></button>';
      }
    }
    h += '<button class="bm-chip more" id="bmbar-mgr" title="Open bookmark manager (Ctrl+Shift+O)">Bookmarks &raquo;</button>';
    bmbar.innerHTML = h;
    bmbar.querySelectorAll('[data-bm-sg]').forEach(btn => {
      const id = +btn.getAttribute('data-bm-sg');
      const sg = savedBar.find(x => x.id === id);
      btn.onclick = () => send({ c: 'saved_group_open', i: id, b: false });
      btn.onauxclick = (ev) => { if (ev.button === 1) { ev.preventDefault(); send({ c: 'saved_group_open', i: id, b: true }); } };
      btn.oncontextmenu = (e) => {
        e.preventDefault(); e.stopPropagation();
        if (sg) openBmContextMenu(e.clientX, e.clientY, { kind: 'sgrp', sg });
      };
    });
    bmbar.querySelectorAll('[data-bm-folder]').forEach(btn => {
      const fname = btn.getAttribute('data-bm-folder');
      btn.onclick = (e) => { e.stopPropagation(); openBmFolderDrop(fname, btn); };
      btn.oncontextmenu = (e) => {
        e.preventDefault(); e.stopPropagation();
        const fUrls = all.filter(b => b.folder === fname).map(b => b.url);
        openBmContextMenu(e.clientX, e.clientY, { kind: 'folder', folder: fname, folderUrls: fUrls });
      };
    });
    bmbar.querySelectorAll('[data-bmbar-u]').forEach(btn => {
      const u = btn.getAttribute('data-bmbar-u');
      const idx = +btn.getAttribute('data-bm-idx');
      btn.onclick = () => send({ c: 'nav', u });
      btn.onauxclick = (ev) => { if (ev.button === 1) { ev.preventDefault(); send({ c: 'nav_new_tab', u }); } };
      btn.oncontextmenu = (e) => {
        e.preventDefault(); e.stopPropagation();
        const bm = all.find(x => x.idx === idx);
        if (bm) openBmContextMenu(e.clientX, e.clientY, { kind: 'bm', bm });
      };
    });
    const mgr = document.getElementById('bmbar-mgr');
    if (mgr) mgr.onclick = () => send({ c: 'bookmarks' });
  }
  function openBookmarkPop(justAdded) {
    const bm = (state.bookmarks || []).find(b => b.url === state.url);
    if (!bm) return;
    panel.classList.remove('open');
    siteInfo.classList.remove('open');
    extDrop.classList.remove('open');
    mediaPop.classList.remove('open');
    stopMediaPoll();
    hideTabHover(true);
    dlDrop.classList.remove('open');
    tabMenu.classList.remove('open');
    omniDrop.classList.remove('open');
    tabSearchEl.classList.remove('open');
    const folders = [''].concat(Array.isArray(state.bookmarkFolders) ? state.bookmarkFolders : []);
    if (bm.folder && !folders.includes(bm.folder)) folders.push(bm.folder);
    const fOpts = folders.map(f => {
      const sel = (bm.folder || '') === f ? ' selected' : '';
      return '<option value="' + esc(f) + '"' + sel + '>' + esc(f || 'Bookmarks bar') + '</option>';
    }).join('');
    starPop.innerHTML = ''
      + '<div class="bp-title">' + (justAdded ? 'Bookmark added' : 'Edit bookmark') + '</div>'
      + '<div class="bp-row"><label>Name</label><input class="inline-input" id="bp-name" value="' + esc(bm.title || '') + '"></div>'
      + '<div class="bp-row"><label>Folder</label><select class="inline-input" id="bp-folder">' + fOpts + '</select></div>'
      + '<div class="bp-acts">'
      + '  <button class="btn" id="bp-remove">Remove</button>'
      + '  <button class="btn pri" id="bp-done">Done</button>'
      + '</div>';
    starPop.classList.add('open');
    syncOverlay();
    const nameEl = document.getElementById('bp-name');
    const folderEl = document.getElementById('bp-folder');
    const saveBm = () => {
      send({ c: 'bookmark_rename', i: bm.idx, s: nameEl.value, u: bm.url, f: folderEl.value });
      starPop.classList.remove('open');
      syncOverlay();
    };
    document.getElementById('bp-done').onclick = saveBm;
    nameEl.onkeydown = (e) => { if (e.key === 'Enter') saveBm(); };
    document.getElementById('bp-remove').onclick = () => {
      send({ c: 'bookmark_del', i: bm.idx });
      starPop.classList.remove('open');
      syncOverlay();
    };
    nameEl.focus();
    nameEl.select();
  }
  window.openBookmarkPop = openBookmarkPop;
  function renderProfilePop() {
    const s = state.settings || {};
    const isGuest = !!state.guest;
    if (isGuest) {
      profilePop.innerHTML = '<div class="pp-hero">'
        + '<div class="pp-hero-top">'
        + '<span class="avatar-dot" style="width:36px;height:36px;font-size:15px;flex:0 0 auto;">' + SVG.guest + '</span>'
        + '<div style="min-width:0;flex:1 1 auto;"><div style="font-weight:600;font-size:13.5px;">Guest</div>'
        + '<div style="font-size:11.5px;color:var(--fg2);">You\u2019re browsing as a Guest</div></div></div>'
        + '<div style="display:flex;gap:6px;"><button class="btn pri" id="pp-exit-guest" style="flex:1 1 auto;">Exit Guest</button></div>'
        + '</div>';
      const exBtn = document.getElementById('pp-exit-guest');
      if (exBtn) exBtn.onclick = () => { closeAllOverlays(); send({ c: 'exit_guest' }); };
      return;
    }
    const isInco = !!state.incognito;
    const activeAcct = (state.accounts || []).find(a => a.active);
    const activeName = isInco ? 'Incognito' : ((activeAcct && activeAcct.name) || 'Default');
    const linkedDir = s.linked_chrome_profile || '';
    const linkedProf = (state.chromeProfiles || []).find(p => p.dir_name === linkedDir);
    const linkedLabel = linkedProf ? (linkedProf.display_name + ' (' + linkedProf.dir_name + ')') : linkedDir;
    let h = '<div class="pp-hero">'
      + '<div class="pp-hero-top">'
      + '<span class="avatar-dot" style="width:36px;height:36px;font-size:15px;flex:0 0 auto;">' + (isInco ? SVG.inco : esc(activeName[0].toUpperCase())) + '</span>'
      + '<div style="min-width:0;flex:1 1 auto;"><div style="font-weight:600;font-size:13.5px;overflow:hidden;text-overflow:ellipsis;white-space:nowrap;">' + esc(activeName) + '</div>'
      + '<div style="font-size:11.5px;color:var(--fg2);">' + (isInco ? 'Private browsing window' : (linkedDir ? 'Mirrored: ' + esc(linkedLabel) : 'Local rust-chrome profile')) + '</div></div></div>';
    if (!isInco) {
      h += '<div style="display:flex;gap:6px;">'
        + '<button class="btn pri" id="pp-google" style="flex:1 1 auto;">Sign in to Google</button>'
        + '<button class="btn" id="pp-sync">' + (linkedDir ? 'Sync Now' : 'Link Chrome') + '</button>'
        + '</div>';
    }
    h += '</div>';
    h += '<h4>Profiles</h4>';
    const nonIncoCount = (state.accounts || []).filter(a => !a.incognito).length;
    for (const a of state.accounts) {
      h += '<div class="row' + (a.active ? ' current' : '') + '" data-pp-acct="' + esc(a.name) + '">'
        + '<span class="avatar-dot" style="width:22px;height:22px;font-size:11px;">' + esc((a.name || 'P')[0].toUpperCase()) + '</span>'
        + '<span class="grow acct-lbl">' + esc(a.name) + '</span>'
        + (a.active ? '<span class="act" title="Active">' + SVG.check + '</span>' : '')
        + '<button class="acct-act" data-pp-ren="' + esc(a.name) + '" title="Rename profile">' + SVG.edit + '</button>'
        + (nonIncoCount > 1 ? '<button class="acct-act del" data-pp-del="' + esc(a.name) + '" title="Delete profile">' + SVG.trash + '</button>' : '')
        + '</div>';
    }
    h += '<div class="panel-foot" style="flex-wrap:wrap;">'
      + '<input class="inline-input" id="pp-name" placeholder="New profile" style="width:84px">'
      + '<button class="btn" id="pp-add">Add</button>'
      + '<button class="btn" id="pp-guest">Guest</button>'
      + '<button class="btn" id="pp-inco">Incognito</button>'
      + '<button class="btn" id="pp-picker" title="Open startup profile picker">Picker</button>'
      + '</div>';
    profilePop.innerHTML = h;
    const gg = document.getElementById('pp-google');
    if (gg) gg.onclick = () => { closeAllOverlays(); send({ c: 'nav', u: 'https://accounts.google.com' }); };
    const sy = document.getElementById('pp-sync');
    if (sy) sy.onclick = () => { closeAllOverlays(); if (s.linked_chrome_profile) send({ c: 'sync_linked_chrome' }); else send({ c: 'settings' }); };
    profilePop.querySelectorAll('[data-pp-acct]').forEach(el => {
      el.onclick = (e) => {
        if (e.target.closest('.acct-act') || e.target.closest('.acct-edit')) return;
        closeAllOverlays();
        send({ c: 'account', s: el.getAttribute('data-pp-acct') });
      };
    });
    profilePop.querySelectorAll('[data-pp-ren]').forEach(btn => {
      btn.onclick = (e) => {
        e.stopPropagation();
        const oldName = btn.getAttribute('data-pp-ren');
        const row = btn.closest('.row');
        const lbl = row && row.querySelector('.acct-lbl');
        if (!lbl) return;
        const inp = document.createElement('input');
        inp.className = 'inline-input acct-edit';
        inp.value = oldName;
        inp.style.width = '110px';
        lbl.replaceWith(inp);
        inp.focus(); inp.select();
        const commit = () => {
          const next = (inp.value || '').trim();
          if (next && next !== oldName) { closeAllOverlays(); send({ c: 'account_rename', g_name: oldName, s: next }); }
          else renderProfilePop();
        };
        inp.onkeydown = (ev) => { if (ev.key === 'Enter') commit(); else if (ev.key === 'Escape') renderProfilePop(); };
        inp.onblur = commit;
      };
    });
    profilePop.querySelectorAll('[data-pp-del]').forEach(btn => {
      btn.onclick = (e) => {
        e.stopPropagation();
        if (!btn.dataset.armed) { btn.dataset.armed = '1'; btn.textContent = 'Delete?'; return; }
        closeAllOverlays();
        send({ c: 'account_delete', s: btn.getAttribute('data-pp-del') });
      };
    });
    const ppName = document.getElementById('pp-name');
    const sub = () => { const n = (ppName.value || '').trim(); if (n) { closeAllOverlays(); send({ c: 'account_new', s: n }); } };
    document.getElementById('pp-add').onclick = sub;
    ppName.addEventListener('keydown', (e) => { if (e.key === 'Enter') sub(); });
    document.getElementById('pp-guest').onclick = () => { closeAllOverlays(); send({ c: 'guest' }); };
    document.getElementById('pp-inco').onclick = () => { closeAllOverlays(); send({ c: 'incognito' }); };
    const pkBtn = document.getElementById('pp-picker');
    if (pkBtn) pkBtn.onclick = () => { closeAllOverlays(); send({ c: 'open_profile_picker' }); };
  }
  function renderPanel() {
    const s = state.settings || {};
    const zoomPct = Math.round(((state.activeZoom != null ? state.activeZoom : s.zoom) || 1) * 100);
    const bmbarOn = !!s.show_bookmarks_bar;
    const vtabsOn = !!s.vertical_tabs;
    let h = '';
    h += '<div class="menu-item" id="m-newtab"><span>New tab</span><span class="kbd">Ctrl+T</span></div>';
    h += '<div class="menu-item" id="m-newwin"><span>New window</span><span class="kbd">Ctrl+N</span></div>';
    h += '<div class="menu-item" id="m-inco"><span>New Incognito window</span><span class="kbd">Ctrl+Shift+N</span></div>';
    h += '<div class="menu-item" id="m-guest"><span>New Guest window</span></div>';
    h += '<div class="menu-item" id="m-split"><span>' + (state.splitTabId ? 'Close split view' : 'Split view with new tab') + '</span></div>';
    if (state.splitTabId) {
      h += '<div class="menu-item" id="m-splitswap"><span>Swap split panes</span></div>';
    }
    h += '<div class="sep"></div>';
    h += '<div class="menu-item has-sub" data-sub="bookmarks"><span>Bookmarks and lists</span><span class="menu-sub-arr">&rsaquo;</span></div>';
    h += '<div class="menu-item has-sub" data-sub="history"><span>History</span><span class="menu-sub-arr">&rsaquo;</span></div>';
    h += '<div class="menu-item" id="m-downloads"><span>Downloads</span><span class="kbd">Ctrl+J</span></div>';
    h += '<div class="menu-item has-sub" data-sub="passwords"><span>Passwords and autofill</span><span class="menu-sub-arr">&rsaquo;</span></div>';
    h += '<div class="menu-item has-sub" data-sub="extensions"><span>Extensions</span><span class="menu-sub-arr">&rsaquo;</span></div>';
    h += '<div class="menu-item" id="m-cleardata"><span>Delete browsing data\u2026</span><span class="kbd">Ctrl+Shift+Del</span></div>';
    h += '<div class="sep"></div>';
    h += '<div class="zoomrow">'
      + '<span style="font-size:12px;margin-right:auto;">Zoom</span>'
      + '<button class="zbtn" id="z-out" title="Zoom out">&#8722;</button>'
      + '<button class="zval" id="z-val" title="Reset zoom">' + zoomPct + '%</button>'
      + '<button class="zbtn" id="z-in" title="Zoom in">+</button>'
      + '<span class="zsep"></span>'
      + '<button class="zbtn" id="m-full" title="Full screen (F11)">' + SVG.full + '</button>'
      + '</div>';
    h += '<div class="menu-item" id="m-print"><span>Print\u2026</span><span class="kbd">Ctrl+P</span></div>';
    h += '<div class="menu-item has-sub" data-sub="findedit"><span>Find and edit</span><span class="menu-sub-arr">&rsaquo;</span></div>';
    h += '<div class="menu-item has-sub" data-sub="castshare"><span>Cast, save, and share</span><span class="menu-sub-arr">&rsaquo;</span></div>';
    h += '<div class="menu-item has-sub" data-sub="moretools"><span>More tools</span><span class="menu-sub-arr">&rsaquo;</span></div>';
    h += '<div class="sep"></div>';
    h += '<div class="menu-item" id="m-settings"><span>Settings</span></div>';
    h += '<div class="menu-item has-sub" data-sub="help"><span>Help</span><span class="menu-sub-arr">&rsaquo;</span></div>';
    h += '<div class="menu-item" id="m-exit"><span>Exit</span></div>';
    panel.innerHTML = h;
    menuSub.classList.remove('open');

    function openSubMenu(kind, rowEl) {
      panel.querySelectorAll('.sub-on').forEach(x => x.classList.remove('sub-on'));
      rowEl.classList.add('sub-on');
      let sh = '';
      if (kind === 'bookmarks') {
        sh += '<div class="menu-item" id="ms-bmbar"><span>' + (bmbarOn ? '&#10003; ' : '') + 'Show bookmarks bar</span><span class="kbd">Ctrl+Shift+B</span></div>';
        sh += '<div class="menu-item" id="ms-spbm"><span>Show all bookmarks (Side panel)</span></div>';
        sh += '<div class="menu-item" id="ms-bookmarks"><span>Open bookmark manager</span><span class="kbd">Ctrl+Shift+O</span></div>';
        sh += '<div class="menu-item" id="ms-bmadd"><span>Bookmark this tab\u2026</span><span class="kbd">Ctrl+D</span></div>';
        sh += '<div class="menu-item" id="ms-bmall"><span>Bookmark all tabs\u2026</span><span class="kbd">Ctrl+Shift+D</span></div>';
        sh += '<div class="sep"></div><h4>Reading list</h4>';
        sh += '<div class="menu-item" id="ms-rladd"><span>Add tab to reading list</span></div>';
        sh += '<div class="menu-item" id="ms-rlopen"><span>Show reading list</span></div>';
        if (state.savedGroups && state.savedGroups.length) {
          sh += '<div class="sep"></div><h4>Saved tab groups</h4>';
          state.savedGroups.slice(0, 6).forEach(sg => {
            const dot = '<span style="display:inline-block;width:8px;height:8px;border-radius:50%;background:' + (GRP_COLORS[Math.min(sg.color || 0, 8)] || GRP_COLORS[0]) + ';margin-right:7px;flex:0 0 auto;"></span>';
            sh += '<div class="menu-item" data-sub-sg="' + sg.id + '">' + dot + '<span style="overflow:hidden;text-overflow:ellipsis;white-space:nowrap;">' + esc(sg.name || 'Group') + ' (' + ((sg.tabs && sg.tabs.length) || 0) + ')</span></div>';
          });
        }
        if (state.bookmarks && state.bookmarks.length) {
          sh += '<div class="sep"></div>';
          state.bookmarks.slice(0, 10).forEach((b, i) => {
            sh += '<div class="menu-item" data-sub-bm="' + i + '"><span style="overflow:hidden;text-overflow:ellipsis;white-space:nowrap;">' + esc(b.title || b.url) + '</span></div>';
          });
        }
      } else if (kind === 'history') {
        sh += '<div class="menu-item" id="ms-history"><span>History</span><span class="kbd">Ctrl+H</span></div>';
        if (state.canReopen) {
          sh += '<div class="menu-item" id="ms-reopen"><span>Reopen closed tab or group</span><span class="kbd">Ctrl+Shift+T</span></div>';
        }
        const hasClosedGroups = state.closedGroups && state.closedGroups.length;
        const hasClosedTabs = state.closedTabs && state.closedTabs.length;
        if (hasClosedGroups || hasClosedTabs) {
          sh += '<div class="sep"></div><h4>Recently closed</h4>';
          if (hasClosedGroups) {
            state.closedGroups.slice(0, 6).forEach((cg, idx) => {
              const dot = '<span style="display:inline-block;width:8px;height:8px;border-radius:50%;background:' + esc(cg.hex || '#5f6368') + ';margin-right:7px;flex:0 0 auto;"></span>';
              const lbl = esc((cg.name || (cg.isWindow ? 'Window' : 'Group')) + ' (' + cg.count + ' tabs)');
              sh += '<div class="menu-item" data-sub-reopen-grp="' + idx + '">' + dot + '<span style="overflow:hidden;text-overflow:ellipsis;white-space:nowrap;">' + lbl + '</span></div>';
            });
          }
          if (hasClosedTabs) {
            state.closedTabs.slice(0, 8).forEach((c, idx) => {
              sh += '<div class="menu-item" data-sub-reopen="' + idx + '"><span style="overflow:hidden;text-overflow:ellipsis;white-space:nowrap;">' + esc(c.title || c.url) + '</span></div>';
            });
          }
        }
      } else if (kind === 'passwords') {
        sh += '<div class="menu-item" id="ms-passwords"><span>Password Manager</span></div>';
        sh += '<div class="menu-item" id="ms-addresses"><span>Addresses and more</span></div>';
        const addrs = Array.isArray(state.savedAddresses) ? state.savedAddresses : [];
        if (addrs.length && (state.urlScheme === 'http' || state.urlScheme === 'https')) {
          sh += '<div class="sep"></div><h4>Fill address</h4>';
          addrs.slice(0, 4).forEach(a => {
            sh += '<div class="menu-item" data-sub-addr="' + a.id + '"><span style="overflow:hidden;text-overflow:ellipsis;white-space:nowrap;">' + esc((a.name || 'Address') + (a.street ? ' — ' + a.street : '')) + '</span></div>';
          });
        }
      } else if (kind === 'extensions') {
        sh += '<div class="menu-item" id="ms-extensions"><span>Manage extensions</span></div>';
        sh += '<div class="menu-item" id="ms-extsync"><span>Sync from Chrome</span></div>';
      } else if (kind === 'findedit') {
        sh += '<div class="menu-item" id="ms-find"><span>Find\u2026</span><span class="kbd">Ctrl+F</span></div>';
        sh += '<div class="menu-item" id="ms-translate"><span>Translate\u2026</span></div>';
        sh += '<div class="sep"></div>';
        sh += '<div class="menu-item" id="ms-copy"><span>Copy link</span></div>';
        sh += '<div class="menu-item" id="ms-copy-clean"><span>Copy clean link</span></div>';
        sh += '<div class="menu-item" id="ms-copy-hl"><span>Copy link to highlight</span></div>';
      } else if (kind === 'castshare') {
        const canInstall = (state.urlScheme === 'http' || state.urlScheme === 'https') && !state.appMode;
        if (state.appMode) {
          sh += '<div class="menu-item" id="ms-open-browser"><span>Open in rust-chrome</span></div>';
        } else {
          sh += '<div class="menu-item' + (canInstall ? '' : ' disabled') + '" id="ms-install-app"><span>Install page as app\u2026</span></div>';
        }
        sh += '<div class="menu-item" id="ms-shot-vis"><span>Capture screenshot</span></div>';
        sh += '<div class="menu-item" id="ms-shot-full"><span>Capture full page screenshot</span></div>';
        sh += '<div class="menu-item" id="ms-pip"><span>Picture-in-Picture</span></div>';
        sh += '<div class="menu-item" id="ms-savepage"><span>Save page as\u2026</span><span class="kbd">Ctrl+S</span></div>';
        sh += '<div class="menu-item" id="ms-qr"><span>Create QR Code for this page</span></div>';
        sh += '<div class="menu-item" id="ms-reader"><span>Open in reading mode</span></div>';
      } else if (kind === 'moretools') {
        sh += '<div class="menu-item" id="ms-devtools"><span>Developer tools</span><span class="kbd">F12</span></div>';
        sh += '<div class="menu-item" id="ms-viewsource"><span>View page source</span><span class="kbd">Ctrl+U</span></div>';
        sh += '<div class="menu-item" id="ms-tasks"><span>Task manager</span><span class="kbd">Shift+Esc</span></div>';
        sh += '<div class="menu-item" id="ms-safety"><span>Safety check</span></div>';
        sh += '<div class="menu-item" id="ms-palette"><span>Command palette</span><span class="kbd">Ctrl+K</span></div>';
        sh += '<div class="menu-item" id="ms-vtabs"><span>' + (vtabsOn ? 'Turn off vertical tabs' : 'Turn on vertical tabs') + '</span></div>';
      } else if (kind === 'help') {
        sh += '<div class="menu-item" id="ms-help"><span>Help</span></div>';
        sh += '<div class="menu-item" id="ms-shortcuts"><span>Keyboard shortcuts</span></div>';
      }
      menuSub.innerHTML = sh;
      const pr = panel.getBoundingClientRect();
      const rr = rowEl.getBoundingClientRect();
      menuSub.style.left = Math.max(8, pr.left - 256) + 'px';
      menuSub.style.top = Math.min(Math.max(8, rr.top - 4), Math.max(8, window.innerHeight - 360)) + 'px';
      menuSub.classList.add('open');
      syncOverlay();
      const bindClick = (sel, fn) => { const x = document.getElementById(sel); if (x) x.onclick = () => { closeAllOverlays(); fn(); }; };
      bindClick('ms-bmbar', () => send({ c: 'bookmarks_bar' }));
      bindClick('ms-spbm', () => send({ c: 'side_panel_open', s: 'bookmarks' }));
      bindClick('ms-bookmarks', () => send({ c: 'bookmarks' }));
      bindClick('ms-bmadd', () => send({ c: 'bookmark' }));
      bindClick('ms-bmall', () => send({ c: 'bookmark_all' }));
      bindClick('ms-rladd', () => send({ c: 'rl_add_current' }));
      bindClick('ms-rlopen', () => send({ c: 'side_panel_open', s: 'reading' }));
      menuSub.querySelectorAll('[data-sub-sg]').forEach(el => {
        el.onclick = () => {
          closeAllOverlays();
          send({ c: 'saved_group_open', i: +el.getAttribute('data-sub-sg'), b: false });
        };
      });
      bindClick('ms-history', () => send({ c: 'history' }));
      bindClick('ms-reopen', () => send({ c: 'reopen_closed' }));
      bindClick('ms-passwords', () => send({ c: 'passwords' }));
      bindClick('ms-addresses', () => send({ c: 'nav', u: 'rustchrome://settings#sec-autofill' }));
      menuSub.querySelectorAll('[data-sub-addr]').forEach(el => {
        el.onclick = () => {
          closeAllOverlays();
          send({ c: 'addr_fill_exec', i: +el.getAttribute('data-sub-addr') });
        };
      });
      bindClick('ms-extensions', () => send({ c: 'extensions' }));
      bindClick('ms-extsync', () => { send({ c: 'ext_sync_chrome', s: '' }); send({ c: 'extensions' }); });
      bindClick('ms-find', () => send({ c: 'find' }));
      bindClick('ms-copy-hl', () => send({ c: 'copy_highlight' }));
      bindClick('ms-viewsource', () => send({ c: 'view_source' }));
      bindClick('ms-translate', () => {
        const sch = state.urlScheme || '';
        if (sch === 'http' || sch === 'https') {
          renderTranslatePop();
          translatePop.classList.add('open');
          syncOverlay();
        }
      });
      bindClick('ms-safety', () => send({ c: 'nav', u: 'rustchrome://settings#sec-safety' }));
      bindClick('ms-copy', () => { const u = state.url || ''; if (u && navigator.clipboard) navigator.clipboard.writeText(u).catch(() => {}); });
      bindClick('ms-copy-clean', () => send({ c: 'copy_clean_link' }));
      bindClick('ms-shot-vis', () => send({ c: 'screenshot', b: false, k: 'copy' }));
      bindClick('ms-shot-full', () => send({ c: 'screenshot', b: true, k: '' }));
      bindClick('ms-install-app', () => {
        if ((state.urlScheme === 'http' || state.urlScheme === 'https') && !state.appMode) send({ c: 'install_app' });
      });
      bindClick('ms-open-browser', () => send({ c: 'open_in_browser' }));
      bindClick('ms-pip', () => send({ c: 'pip', i: state.activeId || 0 }));
      bindClick('ms-savepage', () => send({ c: 'save_page' }));
      bindClick('ms-qr', () => send({ c: 'qr_code', u: state.url || '' }));
      bindClick('ms-reader', () => send({ c: 'reading_mode' }));
      bindClick('ms-devtools', () => send({ c: 'key', k: 'devtools' }));
      bindClick('ms-tasks', () => send({ c: 'tasks' }));
      bindClick('ms-palette', () => toggleCommandPalette());
      bindClick('ms-vtabs', () => send({ c: 'vertical_tabs' }));
      bindClick('ms-help', () => send({ c: 'help' }));
      bindClick('ms-shortcuts', () => send({ c: 'shortcuts' }));
      menuSub.querySelectorAll('[data-sub-bm]').forEach(el => {
        el.onclick = () => {
          const b = state.bookmarks[+el.getAttribute('data-sub-bm')];
          if (b) { closeAllOverlays(); send({ c: 'nav', u: b.url }); }
        };
      });
      menuSub.querySelectorAll('[data-sub-reopen]').forEach(el => {
        el.onclick = () => {
          closeAllOverlays();
          send({ c: 'reopen_closed_at', i: +el.getAttribute('data-sub-reopen') });
        };
      });
      menuSub.querySelectorAll('[data-sub-reopen-grp]').forEach(el => {
        el.onclick = () => {
          closeAllOverlays();
          send({ c: 'reopen_closed_group', i: +el.getAttribute('data-sub-reopen-grp') });
        };
      });
    }

    let subTimer = null;
    panel.querySelectorAll('.has-sub').forEach(el => {
      const k = el.getAttribute('data-sub');
      el.onmouseenter = () => { clearTimeout(subTimer); openSubMenu(k, el); };
      el.onclick = (e) => { e.stopPropagation(); clearTimeout(subTimer); openSubMenu(k, el); };
    });
    panel.querySelectorAll('.menu-item:not(.has-sub)').forEach(el => {
      el.onmouseenter = () => {
        clearTimeout(subTimer);
        subTimer = setTimeout(() => {
          if (!menuSub.matches(':hover')) {
            menuSub.classList.remove('open');
            panel.querySelectorAll('.sub-on').forEach(x => x.classList.remove('sub-on'));
          }
        }, 120);
      };
    });
    menuSub.onmouseenter = () => clearTimeout(subTimer);

    document.getElementById('z-out').onclick = () => send({ c: 'zoom_step', s: '-0.1' });
    document.getElementById('z-in').onclick = () => send({ c: 'zoom_step', s: '0.1' });
    document.getElementById('z-val').onclick = () => send({ c: 'key', k: 'zoom_reset' });
    document.getElementById('m-full').onclick = () => { closeAllOverlays(); send({ c: 'fullscreen' }); };
    document.getElementById('m-newtab').onclick = () => { closeAllOverlays(); send({ c: 'newtab' }); };
    document.getElementById('m-newwin').onclick = () => { closeAllOverlays(); send({ c: 'new_window' }); };
    document.getElementById('m-inco').onclick = () => { closeAllOverlays(); send({ c: 'incognito' }); };
    document.getElementById('m-guest').onclick = () => { closeAllOverlays(); send({ c: 'guest' }); };
    document.getElementById('m-split').onclick = () => { closeAllOverlays(); send({ c: state.splitTabId ? 'split_close' : 'split_new_tab' }); };
    const spSwapEl = document.getElementById('m-splitswap');
    if (spSwapEl) spSwapEl.onclick = () => { closeAllOverlays(); send({ c: 'split_swap' }); };
    document.getElementById('m-downloads').onclick = () => { closeAllOverlays(); send({ c: 'downloads' }); };
    document.getElementById('m-cleardata').onclick = () => { closeAllOverlays(); send({ c: 'cleardata' }); };
    document.getElementById('m-print').onclick = () => { closeAllOverlays(); send({ c: 'print' }); };
    document.getElementById('m-settings').onclick = () => { closeAllOverlays(); send({ c: 'settings' }); };
    document.getElementById('m-exit').onclick = () => send({ c: 'exit' });
  }
  function esc(s) {
    return String(s == null ? '' : s).replace(/[&<>"']/g, c => ({'&':'&amp;','<':'&lt;','>':'&gt;','"':'&quot;',"'":'&#39;'}[c]));
  }
  const SUG_ICON = { visit: SVG.globe, search: SVG.search, tab: SVG.tabSwitch, bookmark: SVG.starFill, history: SVG.hist, calc: SVG.calc };
  function hl(s, q) {
    if (!q) return esc(s);
    const idx = s.toLowerCase().indexOf(q.toLowerCase());
    if (idx < 0) return esc(s);
    return esc(s.slice(0, idx)) + '<mark>' + esc(s.slice(idx, idx + q.length)) + '</mark>'
      + esc(s.slice(idx + q.length));
  }
  function copyCalcResult(val) {
    if (!val) return;
    omni.value = val;
    if (navigator.clipboard) navigator.clipboard.writeText(val).catch(() => {});
  }
  function pickSuggestion(ev) {
    const sel = (sugIdx >= 0 && sugItems[sugIdx]) ? sugItems[sugIdx] : null;
    closeAllOverlays();
    if (sel && sel.kind === 'calc') {
      copyCalcResult(sel.calcValue || '');
      omni.select();
      return;
    }
    if (sel && sel.kind === 'tab' && sel.id != null && !ev.altKey) {
      send({ c: 'activate', i: sel.id });
      omni.blur();
      return;
    }
    const target = sel ? sel.url : omni.value;
    send(ev.altKey ? { c: 'nav_new_tab', u: target } : { c: 'nav', u: target });
    omni.blur();
  }
  function renderSuggestionsList() {
    if (!sugItems.length || document.activeElement !== omni) {
      omniDrop.classList.remove('open');
      omniDrop.innerHTML = '';
      syncOverlay();
      return;
    }
    const r = omniWrap.getBoundingClientRect();
    omniDrop.style.left = Math.max(8, r.left) + 'px';
    omniDrop.style.top = (r.bottom + 4) + 'px';
    omniDrop.style.width = Math.max(280, r.width) + 'px';
    const q = (omni.value || '').trim();
    omniDrop.innerHTML = sugItems.map((it, idx) =>
      '<div class="sug-item' + (idx === sugIdx ? ' sel' : '') + '" data-sug-idx="' + idx + '">'
      + '<span class="sug-kind">' + (SUG_ICON[it.kind] || SVG.globe) + '</span>'
      + '<span class="sug-title">' + (it.kind === 'calc' ? esc('= ' + (it.calcValue || it.title || '')) : hl(it.title || it.url, q)) + '</span>'
      + (it.kind === 'calc'
        ? '<span class="sug-hint">Calculator &middot; Click to copy</span>'
        : it.kind === 'tab'
        ? '<span class="sug-hint">Switch to this tab</span>'
        : '<span class="sug-url">' + hl(it.url, q) + '</span>')
      + '</div>'
    ).join('');
    omniDrop.classList.add('open');
    syncOverlay();
    omniDrop.querySelectorAll('[data-sug-idx]').forEach(el => {
      el.onmousedown = (ev) => {
        ev.preventDefault();
        const it = sugItems[+el.getAttribute('data-sug-idx')];
        if (!it) return;
        closeAllOverlays();
        if (it.kind === 'calc') {
          copyCalcResult(it.calcValue || '');
          omni.select();
          return;
        }
        if (it.kind === 'tab' && it.id != null) {
          send({ c: 'activate', i: it.id });
        } else {
          send({ c: 'nav', u: it.url });
        }
        omni.blur();
      };
    });
  }
  window.renderSuggestions = (items) => {
    sugItems = Array.isArray(items) ? items : [];
    sugIdx = -1;
    renderSuggestionsList();
  };
  function dlRingSvg(progress) {
    const c = 62.83;
    const ind = progress < 0;
    const pct = ind ? 0.35 : Math.max(0.05, Math.min(1, progress || 0.05));
    const off = (c * (1 - pct)).toFixed(2);
    return '<svg class="dl-ring" width="22" height="22" viewBox="0 0 24 24" fill="none">'
      + '<circle cx="12" cy="12" r="10" stroke="var(--bord)" stroke-width="2"/>'
      + '<circle class="' + (ind ? 'dl-ring-ind' : '') + '" cx="12" cy="12" r="10" stroke="var(--accent)" stroke-width="2" stroke-linecap="round"'
      + ' stroke-dasharray="' + c + '" stroke-dashoffset="' + off + '"' + (ind ? '' : ' transform="rotate(-90 12 12)"') + '/>'
      + '<path d="M12 7v7M9 11.5L12 14.5l3-3M8.5 17h7" stroke="currentColor" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round"/>'
      + '</svg>';
  }
  window.updateDownloads = (list, activeCount, autoOpen, progress) => {
    state.downloads = Array.isArray(list) ? list : [];
    state.dlProgress = typeof progress === 'number' ? progress : 0;
    window.updateBadges(state.adBlocked || 0, activeCount || 0, !!state.adPaused, null, state.dlProgress);
    if (autoOpen) {
      closeAllOverlays();
      dlDrop.classList.add('open');
      syncOverlay();
    }
    if (dlDrop.classList.contains('open')) renderDownloadsDrop();
  };
  window.updateBadges = (adBlocked, dlActive, adPaused, blockedDomains, dlProgress) => {
    state.adBlocked = adBlocked;
    state.adPaused = adPaused;
    if (typeof dlProgress === 'number') state.dlProgress = dlProgress;
    if (Array.isArray(blockedDomains)) state.blockedDomains = blockedDomains;
    const ab = document.getElementById('ad-badge');
    const s = state.settings || {};
    const shieldGlobal = s.adblock !== false;
    const hasWebHost = !!(state.host && (state.urlScheme === 'http' || state.urlScheme === 'https'));
    if (!shieldGlobal) {
      ab.innerHTML = SVG.shield + '<span>Off</span>';
      ab.classList.add('on', 'paused');
      ab.title = 'Privacy Shield is off globally — click to inspect';
    } else if (adPaused) {
      ab.innerHTML = SVG.shield + '<span>Down</span>';
      ab.classList.add('on', 'paused');
      ab.title = 'Shields down for ' + (state.host || 'this site') + ' — click to manage';
    } else if (adBlocked > 0) {
      ab.innerHTML = SVG.shield + '<span>' + adBlocked + '</span>';
      ab.classList.remove('paused');
      ab.classList.add('on');
      ab.title = 'Shields Up: blocked ' + adBlocked + ' ads/trackers — click for breakdown';
    } else if (hasWebHost) {
      ab.innerHTML = SVG.shield;
      ab.classList.remove('paused');
      ab.classList.add('on');
      ab.title = 'Shields Up on ' + state.host + ' — click to manage';
    } else {
      ab.innerHTML = '';
      ab.classList.remove('on', 'paused');
    }
    if (shieldPop.classList.contains('open')) renderShieldPop();
    const dl = document.getElementById('downloads');
    if (dlActive > 0) {
      dl.innerHTML = dlRingSvg(state.dlProgress) + '<span>' + dlActive + '</span>';
      dl.classList.add('has-dl');
      dl.title = dlActive === 1 ? '1 download in progress' : (dlActive + ' downloads in progress');
    } else {
      dl.innerHTML = SVG.dl;
      dl.classList.remove('has-dl');
      dl.title = 'Downloads';
    }
  };
  function renderShieldPop() {
    const host = state.host || 'this site';
    const s = state.settings || {};
    const shieldGlobal = s.adblock !== false;
    const siteUp = shieldGlobal && !state.adPaused;
    const count = state.adBlocked || 0;
    const doms = Array.isArray(state.blockedDomains) ? state.blockedDomains : [];
    const rules = state.filterCount || 0;
    let h = '<div class="sh-head"><span class="si-host" style="display:inline-flex;align-items:center;gap:6px;" title="' + esc(host) + '">' + SVG.shield + '<span>Privacy Shield &middot; ' + esc(host) + '</span></span>'
      + '<button class="btn" id="sh-close" style="padding:3px 7px;display:inline-flex;align-items:center;" title="Close">' + SVG.closeX + '</button></div>';
    if (state.host) {
      h += '<div class="row" style="padding:8px 0 4px;"><span><b>Shields ' + (siteUp ? 'Up' : 'Down') + '</b> for this site</span>'
        + '<label class="switch"><input type="checkbox" id="sh-site-toggle"' + (siteUp ? ' checked' : '') + '></label></div>';
    }
    h += '<div class="sh-stat">' + count + '</div>'
      + '<div class="sh-sub">' + (siteUp ? 'Trackers &amp; ads blocked on this tab' : 'Shields down — ads &amp; trackers allowed on this site') + (rules ? (' &middot; ' + rules + ' rules loaded') : '') + '</div>';
    if (doms.length) {
      h += '<div class="sh-doms">' + doms.map(d =>
        '<div class="sh-dom"><span>' + esc(d.domain) + '</span><span>&times;' + (d.count || 1) + '</span></div>'
      ).join('') + '</div>';
    } else {
      h += '<div class="sh-sub" style="padding:6px 0;">No tracker domains blocked on this page yet.</div>';
    }
    h += '<div class="sep"></div>';
    h += '<div class="row" style="padding:5px 0;"><span>Global Privacy Control (Sec-GPC)</span><label class="switch"><input type="checkbox" id="sh-gpc"' + (s.send_gpc !== false ? ' checked' : '') + '></label></div>';
    h += '<div class="row" style="padding:5px 0;"><span>Strict tracker prevention</span><label class="switch"><input type="checkbox" id="sh-tp"' + (s.block_third_party_trackers !== false ? ' checked' : '') + '></label></div>';
    h += '<div class="row" style="padding:5px 0;"><span>Hide cookie banners</span><label class="switch"><input type="checkbox" id="sh-cb"' + (s.block_cookie_banners !== false ? ' checked' : '') + '></label></div>';
    h += '<div class="menu-item" id="sh-settings" style="padding:7px 2px;"><span>Filter lists &amp; privacy settings</span><span class="kbd">\u2197</span></div>';
    shieldPop.innerHTML = h;
    document.getElementById('sh-close').onclick = () => { shieldPop.classList.remove('open'); syncOverlay(); };
    const stog = document.getElementById('sh-site-toggle');
    if (stog) stog.onchange = () => {
      if (!shieldGlobal) send({ c: 'adblock' });
      else send({ c: 'adblock_site' });
    };
    document.getElementById('sh-gpc').onchange = () => send({ c: 'toggle_gpc' });
    document.getElementById('sh-tp').onchange = () => send({ c: 'toggle_tp_block' });
    const shCb = document.getElementById('sh-cb');
    if (shCb) shCb.onchange = () => send({ c: 'toggle_cookie_banners' });
    document.getElementById('sh-settings').onclick = () => { closeAllOverlays(); send({ c: 'site_settings' }); };
  }
  window.showStatus = (t) => {
    const b = document.getElementById('status-bubble');
    const s = (t == null ? '' : String(t)).trim();
    if (!s) { b.classList.remove('on'); b.textContent = ''; return; }
    b.textContent = s;
    b.classList.add('on');
  };
  function fmtMediaSecs(sec) {
    const s = Math.max(0, Math.floor(sec || 0));
    const h = Math.floor(s / 3600);
    const m = Math.floor((s % 3600) / 60);
    const r = s % 60;
    const mm = h > 0 ? String(m).padStart(2, '0') : String(m);
    const rr = String(r).padStart(2, '0');
    return h > 0 ? (h + ':' + mm + ':' + rr) : (mm + ':' + rr);
  }
  function renderMediaPop() {
    if (mediaBtn) {
      const br = mediaBtn.getBoundingClientRect();
      mediaPop.style.right = Math.max(8, Math.round(window.innerWidth - br.right)) + 'px';
    }
    const items = Array.isArray(state.mediaTabs) ? state.mediaTabs : [];
    let h = '<div class="mc-head"><h4>Control your music, videos, and more</h4>'
      + '<button class="si-btn" id="mc-ref" title="Refresh media status" style="padding:2px 8px;height:24px;">Refresh</button></div>';
    if (!items.length) {
      h += '<div style="padding:14px 4px;text-align:center;color:var(--fg2);font-size:12px;">No media playing in open tabs</div>';
    } else {
      items.forEach(m => {
        const ico = m.favicon
          ? '<img src="' + esc(m.favicon) + '" alt="" onerror="this.remove()">'
          : SVG.mediaNote;
        const pct = m.duration > 0 ? Math.min(100, Math.max(0, (m.currentTime / m.duration) * 100)) : 0;
        const barHtml = m.duration > 0
          ? '<div class="mc-bar"><i style="width:' + pct.toFixed(1) + '%"></i></div>'
            + '<div class="mc-time"><span>' + fmtMediaSecs(m.currentTime) + '</span><span>' + fmtMediaSecs(m.duration) + '</span></div>'
          : '';
        h += '<div class="mc-card">'
          + '<div class="mc-top" data-mc-go="' + m.id + '" title="Switch to tab">'
          + '  <div class="mc-ico">' + ico + '</div>'
          + '  <div class="mc-meta"><div class="mc-title">' + esc(m.mediaTitle || m.title || 'Playing media') + '</div>'
          + '  <div class="mc-sub">' + esc(m.mediaArtist || m.host || '') + '</div></div>'
          + '</div>'
          + barHtml
          + '<div class="mc-ctrls">'
          + '  <button class="mc-btn" data-mc-act="back10" data-mc-id="' + m.id + '" title="Seek back 10s">' + SVG.back10 + '<span>10s</span></button>'
          + '  <button class="mc-btn pri" data-mc-act="toggle" data-mc-id="' + m.id + '" title="' + (m.playing ? 'Pause' : 'Play') + '">' + (m.playing ? SVG.pause : SVG.play) + '</button>'
          + '  <button class="mc-btn" data-mc-act="fwd10" data-mc-id="' + m.id + '" title="Seek forward 10s"><span>10s</span>' + SVG.fwd10 + '</button>'
          + '  <span style="flex:1"></span>'
          + '  <button class="mc-btn' + (m.muted ? ' on' : '') + '" data-mc-mute="' + m.id + '" title="' + (m.muted ? 'Unmute tab' : 'Mute tab') + '">' + (m.muted ? SVG.volOff : SVG.volOn) + '</button>'
          + (m.hasVideo || m.inPip
              ? '<button class="mc-btn' + (m.inPip ? ' on' : '') + '" data-mc-pip="' + m.id + '" title="' + (m.inPip ? 'Exit Picture-in-Picture' : 'Enter Picture-in-Picture') + '">' + SVG.pip + '</button>'
              : '')
          + '</div>'
          + '</div>';
      });
    }
    mediaPop.innerHTML = h;
    const refBtn = document.getElementById('mc-ref');
    if (refBtn) refBtn.onclick = (ev) => { ev.stopPropagation(); send({ c: 'media_refresh' }); };
    mediaPop.querySelectorAll('[data-mc-go]').forEach(el => {
      el.onclick = () => {
        const id = +el.getAttribute('data-mc-go');
        closeAllOverlays();
        send({ c: 'activate', i: id });
      };
    });
    mediaPop.querySelectorAll('[data-mc-act]').forEach(btn => {
      btn.onclick = (ev) => {
        ev.stopPropagation();
        send({ c: 'media_ctl', i: +btn.getAttribute('data-mc-id'), s: btn.getAttribute('data-mc-act') });
      };
    });
    mediaPop.querySelectorAll('[data-mc-mute]').forEach(btn => {
      btn.onclick = (ev) => {
        ev.stopPropagation();
        send({ c: 'mute', i: +btn.getAttribute('data-mc-mute') });
      };
    });
    mediaPop.querySelectorAll('[data-mc-pip]').forEach(btn => {
      btn.onclick = (ev) => {
        ev.stopPropagation();
        send({ c: 'pip', i: +btn.getAttribute('data-mc-pip') });
      };
    });
  }

  function renderTranslatePop() {
    const langs = (Array.isArray(state.translateLanguages) && state.translateLanguages.length)
      ? state.translateLanguages
      : [{ code: 'en', label: 'English' }, { code: 'id', label: 'Indonesian' }];
    const prefRaw = String((state.settings && state.settings.language) || 'en').toLowerCase();
    const defCode = (langs.find(l => prefRaw === l.code.toLowerCase() || prefRaw.startsWith(l.code.toLowerCase() + '-')) || langs[0]).code;
    const opts = langs.map(l =>
      '<option value="' + esc(l.code) + '"' + (l.code === defCode ? ' selected' : '') + '>' + esc(l.label) + '</option>'
    ).join('');
    const orig = state.translateOriginal || '';
    translatePop.innerHTML = ''
      + '<div class="bp-title" style="display:flex;align-items:center;gap:6px;">' + SVG.translate + '<span>Translate this page</span></div>'
      + (orig ? '<div style="font-size:11.5px;color:var(--fg2);margin-bottom:8px;word-break:break-all;">Showing translated view for <b>' + esc(displayHost(orig)) + '</b></div>' : '')
      + '<div class="bp-row"><label style="width:74px;">Language</label><select class="inline-input" id="tr-lang">' + opts + '</select></div>'
      + '<div class="bp-acts">'
      + (orig ? '<button class="btn" id="tr-orig">Show original</button>' : '')
      + '  <button class="btn" id="tr-new">New tab</button>'
      + '  <button class="btn pri" id="tr-go">Translate</button>'
      + '</div>';
    if (translateBtn && translateBtn.classList.contains('on')) {
      const r = translateBtn.getBoundingClientRect();
      translatePop.style.right = Math.max(8, Math.round(window.innerWidth - r.right)) + 'px';
    }
    const sel = document.getElementById('tr-lang');
    document.getElementById('tr-go').onclick = () => {
      const lang = sel ? sel.value : '';
      closeAllOverlays();
      send({ c: 'translate_page', s: lang, b: false });
    };
    document.getElementById('tr-new').onclick = () => {
      const lang = sel ? sel.value : '';
      closeAllOverlays();
      send({ c: 'translate_page', s: lang, b: true });
    };
    const origBtn = document.getElementById('tr-orig');
    if (origBtn) origBtn.onclick = () => {
      closeAllOverlays();
      send({ c: 'translate_page', s: 'original', b: false });
    };
  }

  window.render = (st) => {
    if (st.accounts === undefined) st.accounts = state.accounts || [];
    if (st.bookmarks === undefined) st.bookmarks = state.bookmarks || [];
    if (st.bookmarkFolders === undefined) st.bookmarkFolders = state.bookmarkFolders || [];
    if (st.readingList === undefined) st.readingList = state.readingList || [];
    if (st.savedGroups === undefined) st.savedGroups = state.savedGroups || [];
    if (st.extensions === undefined) st.extensions = state.extensions || [];
    if (st.themePresets === undefined) st.themePresets = state.themePresets || [];
    if (st.chromeProfiles === undefined) st.chromeProfiles = state.chromeProfiles || [];
    if (st.translateLanguages === undefined) st.translateLanguages = state.translateLanguages || [];
    if (st.savedAddresses === undefined) st.savedAddresses = state.savedAddresses || [];
    if (st.workspaces === undefined) st.workspaces = state.workspaces || [];
    if (st.activeWorkspaceId === undefined) st.activeWorkspaceId = state.activeWorkspaceId || '';
    if (st.settings === undefined) st.settings = state.settings || {};
    if (st.palette === undefined) st.palette = state.palette || null;
    state = st;
    applyPalette(st);
    const engName = searchEngineName(st.settings && st.settings.search_url);
    if (omni) omni.placeholder = 'Search ' + engName + ' or type a URL';
    document.body.classList.toggle('maximized', !!st.maximized);
    updateWinControls(!!st.maximized);
    const vtabsOn = !!(st.settings && st.settings.vertical_tabs) && !st.appMode;
    document.body.classList.toggle('vtabs', vtabsOn);
    document.body.classList.toggle('app-mode', !!st.appMode);
    document.body.classList.toggle('incognito', !!st.incognito);
    document.body.classList.toggle('guest', !!st.guest);
    const wsList = Array.isArray(st.workspaces) ? st.workspaces : [];
    const curWs = wsList.find(w => w.id === st.activeWorkspaceId) || wsList[0] || { name: 'General', color: 1 };
    const wsCol = GRP_COLORS[Math.min(curWs.color || 1, 8)] || GRP_COLORS[1];
    const wsLbl = document.getElementById('ws-lbl');
    const wsDot = document.getElementById('ws-dot');
    const wsLblV = document.getElementById('ws-lbl-v');
    const wsDotV = document.getElementById('ws-dot-v');
    if (wsLbl) wsLbl.textContent = curWs.name || 'General';
    if (wsDot) wsDot.style.background = wsCol;
    if (wsLblV) wsLblV.textContent = curWs.name || 'General';
    if (wsDotV) wsDotV.style.background = wsCol;
    if (wsPop && wsPop.classList.contains('open')) renderWorkspacePop();
    if (st.appMode) {
      const actTab = (st.tabs || []).find(t => t.id === st.activeId) || (st.tabs || [])[0] || {};
      const appTitle = document.getElementById('app-title');
      const appHost = document.getElementById('app-host');
      const appFav = document.getElementById('app-fav');
      if (appTitle) appTitle.textContent = actTab.title || st.host || 'App';
      if (appHost) appHost.textContent = st.host || '';
      if (appFav) {
        if (actTab.favicon) {
          appFav.innerHTML = '';
          const im = document.createElement('img');
          im.src = actTab.favicon;
          im.alt = '';
          appFav.appendChild(im);
        } else {
          appFav.innerHTML = fallbackFavSvg(actTab.url || st.url, !!st.incognito);
        }
      }
    }
    const vtabsBtn = document.getElementById('vtabs-btn');
    if (vtabsBtn) {
      vtabsBtn.classList.toggle('active-ext', vtabsOn);
      vtabsBtn.title = vtabsOn ? 'Switch to horizontal tabs' : 'Turn on vertical tabs';
    }
    renderTabs();
    renderPinnedExtensions();
    renderBookmarksBar();
    if (siteInfo.classList.contains('open')) renderSiteInfo();
    if (translatePop.classList.contains('open')) renderTranslatePop();
    if (extDrop.classList.contains('open')) renderExtensionsDrop();
    if (mediaPop.classList.contains('open')) renderMediaPop();
    if (tabHover.classList.contains('open') && hoverTabId) {
      const ht = (st.tabs || []).find(x => x.id === hoverTabId);
      const hel = strip.querySelector('.tab[data-id="' + hoverTabId + '"]');
      if (ht && hel) showTabHover(ht, hel);
      else hideTabHover(false);
    }
    if (dlDrop.classList.contains('open')) renderDownloadsDrop();
    if (profilePop.classList.contains('open')) renderProfilePop();
    if (panel.classList.contains('open')) renderPanel();
    const pendingPw = st.pendingPwSave || null;
    if (pendingPw) {
      const heading = pendingPw.isUpdate ? 'Update password?' : 'Save password?';
      pwSavePop.innerHTML =
        '<h3>' + heading + '</h3>'
        + '<div class="si-row" style="margin-bottom:8px;">' + SVG.key + '<div style="overflow:hidden;"><div style="font-weight:600;white-space:nowrap;overflow:hidden;text-overflow:ellipsis;">' + esc(pendingPw.name || pendingPw.origin) + '</div><div style="font-size:11.5px;color:var(--fg2);white-space:nowrap;overflow:hidden;text-overflow:ellipsis;">' + esc(pendingPw.username) + ' &middot; &bull;&bull;&bull;&bull;&bull;&bull;&bull;&bull;</div></div></div>'
        + '<div style="display:flex;gap:8px;justify-content:flex-end;">'
        + '<button class="si-btn" id="pw-pop-dismiss">Never / Close</button>'
        + '<button class="si-btn pri" id="pw-pop-save">Save</button>'
        + '</div>';
      const starRect = document.getElementById('star').getBoundingClientRect();
      pwSavePop.style.left = Math.max(8, Math.min(window.innerWidth - 310, starRect.right - 290)) + 'px';
      pwSavePop.style.top = (starRect.bottom + 6) + 'px';
      pwSavePop.classList.add('open');
      syncOverlay();
      document.getElementById('pw-pop-save').onclick = () => { pwSavePop.classList.remove('open'); syncOverlay(); send({ c: 'pw_save_confirm' }); };
      document.getElementById('pw-pop-dismiss').onclick = () => { pwSavePop.classList.remove('open'); syncOverlay(); send({ c: 'pw_save_dismiss' }); };
    } else if (pwSavePop.classList.contains('open')) {
      pwSavePop.classList.remove('open');
      syncOverlay();
    }
    const pendingAddr = st.pendingAddrFill || null;
    if (pendingAddr && Array.isArray(pendingAddr.addresses) && pendingAddr.addresses.length) {
      let ah = '<div class="bp-title" style="display:flex;align-items:center;gap:6px;">' + SVG.pinLoc + '<span>Use saved address?</span></div>';
      pendingAddr.addresses.slice(0, 4).forEach(a => {
        ah += '<div class="row" style="cursor:pointer;padding:7px 8px;" data-fill-addr="' + a.id + '">'
          + '<div class="grow"><div style="font-weight:600;overflow:hidden;text-overflow:ellipsis;">' + esc(a.name || a.email || 'Saved address') + '</div>'
          + '<div style="font-size:11px;color:var(--fg2);overflow:hidden;text-overflow:ellipsis;">' + esc([a.street, a.city, a.postal].filter(Boolean).join(', ')) + '</div></div>'
          + '<span class="btn pri" style="padding:3px 8px;font-size:11px;">Fill</span></div>';
      });
      ah += '<div style="display:flex;justify-content:flex-end;margin-top:6px;"><button class="btn" id="addr-pop-dismiss">Dismiss</button></div>';
      addrFillPop.innerHTML = ah;
      const omniRect = omniWrap.getBoundingClientRect();
      addrFillPop.style.left = Math.max(8, Math.min(window.innerWidth - 330, omniRect.left)) + 'px';
      addrFillPop.style.top = (omniRect.bottom + 6) + 'px';
      addrFillPop.style.width = '316px';
      addrFillPop.style.padding = '12px 14px';
      addrFillPop.classList.add('open');
      syncOverlay();
      addrFillPop.querySelectorAll('[data-fill-addr]').forEach(row => {
        row.onclick = () => {
          addrFillPop.classList.remove('open');
          syncOverlay();
          send({ c: 'addr_fill_exec', i: +row.getAttribute('data-fill-addr') });
        };
      });
      const dBtn = document.getElementById('addr-pop-dismiss');
      if (dBtn) dBtn.onclick = () => {
        addrFillPop.classList.remove('open');
        syncOverlay();
        send({ c: 'addr_fill_dismiss' });
      };
    } else if (addrFillPop.classList.contains('open')) {
      addrFillPop.classList.remove('open');
      syncOverlay();
    }
    const profBtn = document.getElementById('profile-btn');
    if (profBtn) {
      const activeAcct = (st.accounts || []).find(a => a.active);
      const profName = st.incognito ? 'Incognito' : ((activeAcct && activeAcct.name) || 'Default');
      if (st.guest) {
        profBtn.classList.add('inco');
        profBtn.innerHTML = SVG.guest + '<span>Guest</span>';
        profBtn.title = 'You\u2019re browsing as a Guest';
      } else if (st.incognito) {
        profBtn.classList.add('inco');
        profBtn.innerHTML = SVG.inco + '<span>Incognito</span>';
        profBtn.title = 'Incognito mode — click to manage profiles';
      } else {
        profBtn.classList.remove('inco');
        profBtn.innerHTML = '<span class="avatar-dot">' + esc(profName[0].toUpperCase()) + '</span>';
        profBtn.title = 'Profile: ' + profName;
      }
    }
    const zoomPill = document.getElementById('zoom-pill');
    if (zoomPill) {
      const zPct = Math.round(((st.activeZoom != null ? st.activeZoom : (st.settings && st.settings.zoom)) || 1) * 100);
      if (zPct !== 100) {
        zoomPill.innerHTML = SVG.search + '<span>' + zPct + '%</span>';
        zoomPill.classList.add('on');
        zoomPill.title = 'Zoom ' + zPct + '% (click to reset)';
      } else {
        zoomPill.innerHTML = '';
        zoomPill.classList.remove('on');
      }
    }
    window.updateBadges(st.adBlocked || 0, st.downloadsActive || 0, !!st.adPaused, st.blockedDomains, st.dlProgress);
    if (tabSearchEl.classList.contains('open')) renderTabSearch();
    if (mediaBtn) {
      const mList = Array.isArray(st.mediaTabs) ? st.mediaTabs : [];
      const hasAny = mList.length > 0 || mediaPop.classList.contains('open');
      const pipOn = mList.some(x => x.inPip);
      mediaBtn.classList.toggle('show', hasAny);
      mediaBtn.classList.toggle('pip-on', pipOn);
      mediaBtn.title = pipOn
        ? 'Picture-in-Picture active \u2014 Control your music, videos, and more'
        : 'Control your music, videos, and more';
    }
    const extBtn = document.getElementById('extensions');
    const enExt = (st.extensions || []).filter(x => x.enabled).length;
    extBtn.title = enExt ? ('Chrome Extensions (' + enExt + ' active)') : 'Chrome Extensions';
    extBtn.classList.toggle('active-ext', enExt > 0);
    const splitBtn = document.getElementById('split-btn');
    if (splitBtn) {
      const splitOn = !!st.splitTabId;
      splitBtn.classList.toggle('active-ext', splitOn);
      splitBtn.title = splitOn ? 'Close split view' : 'Split view with new tab';
    }
    const spBtn = document.getElementById('side-panel-btn');
    if (spBtn) {
      const spOpen = !!st.sidePanelOpen;
      spBtn.classList.toggle('active-ext', spOpen);
      spBtn.title = spOpen ? 'Hide side panel' : 'Show side panel';
    }
    document.getElementById('back').disabled = !st.canBack;
    document.getElementById('forward').disabled = !st.canFwd;
    const activeTab = (st.tabs || []).find(t => t.id === st.activeId);
    activeLoading = !!(activeTab && activeTab.loading);
    const reloadBtn = document.getElementById('reload');
    if (reloadBtn) {
      reloadBtn.innerHTML = activeLoading ? SVG.stop : SVG.reload;
      reloadBtn.title = activeLoading ? 'Stop loading this page' : 'Reload (Ctrl+R)';
    }
    const homeBtn = document.getElementById('home');
    if (homeBtn) homeBtn.style.display = (st.settings && st.settings.show_home_button === false) ? 'none' : 'flex';
    const star = document.getElementById('star');
    star.innerHTML = st.bookmarked ? SVG.starFill : SVG.starOutline;
    star.style.color = st.bookmarked ? 'var(--accent)' : '';
    star.title = st.bookmarked ? 'Edit bookmark for this tab' : 'Bookmark this tab';
    const lock = document.getElementById('lock');
    const sec = st.sec || 'neutral';
    const sch = st.urlScheme || '';
    if (translateBtn) {
      const isWeb = sch === 'http' || sch === 'https';
      const isTranslated = !!st.translateOriginal;
      translateBtn.innerHTML = SVG.translate + (isTranslated ? '<span>Translated</span>' : '');
      translateBtn.classList.toggle('on', isWeb);
      translateBtn.style.opacity = isTranslated ? '1' : '';
      translateBtn.title = isTranslated ? 'Translated page — click for original or change language' : 'Translate this page';
    }
    if (sec === 'secure') { lock.innerHTML = SVG.tune; lock.className = 'ok'; }
    else if (sec === 'insecure') { lock.innerHTML = SVG.warn + '<span>Not secure</span>'; lock.className = 'warn'; }
    else if (sec === 'dangerous') { lock.innerHTML = SVG.warn + '<span>Dangerous</span>'; lock.className = 'bad'; }
    else if (sch === 'rustchrome') { lock.innerHTML = SVG.info + '<span>rust-chrome</span>'; lock.className = 'ok-pill'; }
    else if (sch === 'file') { lock.innerHTML = SVG.file + '<span>File</span>'; lock.className = 'ok-pill'; }
    else if (sch === 'chrome-extension') { lock.innerHTML = SVG.ext + '<span>Extension</span>'; lock.className = 'ok-pill'; }
    else { lock.innerHTML = ''; lock.className = 'empty'; }
    const hasInfo = !!st.host || sch === 'rustchrome' || sch === 'file' || sch === 'chrome-extension';
    lock.title = hasInfo ? 'View site information' : '';
    if (!hasInfo && siteInfo.classList.contains('open')) {
      siteInfo.classList.remove('open');
      syncOverlay();
    }
  };
  function updateWinControls(isMax) {
    document.querySelectorAll('.win-btn[data-wc="min"]').forEach(b => { b.innerHTML = SVG.winMin; });
    document.querySelectorAll('.win-btn[data-wc="max"]').forEach(b => {
      b.innerHTML = isMax ? SVG.winRestore : SVG.winMax;
      b.title = isMax ? 'Restore down' : 'Maximize';
    });
    document.querySelectorAll('.win-btn[data-wc="close"]').forEach(b => { b.innerHTML = SVG.winClose; });
  }
  updateWinControls(false);
  document.querySelectorAll('.win-btn').forEach(b => {
    b.onclick = (ev) => {
      ev.stopPropagation();
      const act = b.getAttribute('data-wc');
      if (act === 'min') send({ c: 'win_min' });
      else if (act === 'max') send({ c: 'win_max' });
      else if (act === 'close') send({ c: 'win_close' });
    };
  });
  document.querySelectorAll('.win-rz').forEach(el => {
    el.addEventListener('mousedown', (ev) => {
      if (ev.button !== 0 || document.body.classList.contains('maximized')) return;
      ev.preventDefault();
      ev.stopPropagation();
      send({ c: 'win_resize', s: el.getAttribute('data-rz') });
    });
  });
  let winDragArm = null;
  function isWinDragTarget(ev) {
    const t = ev.target;
    if (t.closest && t.closest('.tab,.chip,button,input,.pop,.win-ctrls,.win-rz,#pinned-exts,.omni-wrap')) return false;
    const inTabs = !!(t.closest && t.closest('#tabs'));
    const inVBar = document.body.classList.contains('vtabs') && !!(t.closest && t.closest('#bar'));
    const inAppBar = document.body.classList.contains('app-mode') && !!(t.closest && t.closest('#bar'));
    return inTabs || inVBar || inAppBar;
  }
  window.addEventListener('mousedown', (ev) => {
    if (ev.button === 3) { ev.preventDefault(); send({ c: 'back' }); return; }
    if (ev.button === 4) { ev.preventDefault(); send({ c: 'forward' }); return; }
    if (ev.button === 0 && isWinDragTarget(ev)) {
      winDragArm = { x: ev.clientX, y: ev.clientY };
    }
  });
  window.addEventListener('mousemove', (ev) => {
    if (!winDragArm) return;
    if (Math.hypot(ev.clientX - winDragArm.x, ev.clientY - winDragArm.y) >= 3) {
      winDragArm = null;
      send({ c: 'win_drag' });
    }
  });
  window.addEventListener('mouseup', () => { winDragArm = null; });
  window.addEventListener('dblclick', (ev) => {
    if (ev.button !== 0 || !isWinDragTarget(ev)) return;
    winDragArm = null;
    send({ c: 'win_max' });
  });
  window.focusUrl = () => { omni.focus(); omni.select(); };
</script>
</body></html>"#
        .to_string()
}

pub fn sidebar_html() -> String {
    r#"<!doctype html>
<html><head><meta charset="utf-8"><style>
  * { box-sizing:border-box; }
  html, body { margin:0; height:100%; overflow:hidden; user-select:none; background:transparent; }
  body {
    font:12px system-ui,"Segoe UI",Roboto,Arial,sans-serif;
    color-scheme:light;
    --strip:#dee1e6; --tb:#ffffff; --omni:#f1f3f4; --fg:#202124; --fg2:#5f6368;
    --bord:#dadce0; --hover:#e8eaed; --tab-hov:#d3d6da;
    --accent:#1a73e8; --accent-fg:#ffffff; --accent-soft:#e8f0fe;
    --warn-bg:#fef7e0; --warn-fg:#b06000; --danger:#c5221f;
    --ok-bg:#e6f4ea; --ok-fg:#137333;
    color:var(--fg);
  }
  body[data-theme=dark] {
    color-scheme:dark;
    --strip:#202124; --tb:#292a2d; --omni:#1f2023; --fg:#e8eaed; --fg2:#9aa0a6;
    --bord:#3c4043; --hover:#3c4043; --tab-hov:#333539;
    --accent:#8ab4f8; --accent-fg:#202124; --accent-soft:#303a4b;
    --warn-bg:#423315; --warn-fg:#fdd663; --danger:#f28b82;
    --ok-bg:#1e3a29; --ok-fg:#81c995;
  }
  .vs-shell {
    width:244px; height:100%; display:flex; flex-direction:column;
    background:var(--strip); border-right:1px solid var(--bord);
    transition:width .16s cubic-bezier(.2,.8,.2,1), background-color .15s ease;
    overflow:hidden;
  }
  body.collapsed .vs-shell { width:56px; }
  .vs-head {
    display:flex; align-items:center; gap:6px; height:42px; padding:0 8px;
    border-bottom:1px solid var(--bord); flex:0 0 auto;
  }
  body.collapsed .vs-head { justify-content:center; padding:0; }
  .vs-btn {
    width:28px; height:28px; border:0; background:transparent; border-radius:8px;
    color:var(--fg2); font-size:14px; cursor:pointer; display:flex;
    align-items:center; justify-content:center; flex:0 0 auto;
    transition:background-color .12s ease, color .12s ease;
  }
  .vs-btn:hover { background:var(--hover); color:var(--fg); }
  .vs-title {
    font-weight:600; font-size:12.5px; color:var(--fg); flex:1 1 auto;
    display:flex; align-items:center; gap:6px; overflow:hidden; white-space:nowrap;
    transition:opacity .12s ease;
  }
  .vs-cnt {
    font-size:10.5px; font-weight:600; padding:1px 6px; border-radius:10px;
    background:var(--omni); color:var(--fg2);
  }
  body.collapsed .vs-title, body.collapsed #vs-search, body.collapsed #vs-horiz { display:none; }
  #vs-pins {
    display:none; flex-wrap:wrap; gap:5px; padding:7px 8px 6px;
    border-bottom:1px solid var(--bord); flex:0 0 auto;
  }
  #vs-pins.has { display:flex; }
  body.collapsed #vs-pins { justify-content:center; padding:6px 4px; }
  .vpin {
    position:relative; width:36px; height:32px; border-radius:8px; background:var(--omni);
    color:var(--fg2); display:flex; align-items:center; justify-content:center;
    font-weight:600; font-size:12px; cursor:default; border:1px solid transparent;
    transition:background-color .12s ease, border-color .12s ease;
  }
  .vpin:hover { background:var(--tab-hov); color:var(--fg); }
  .vpin.active { background:var(--tb); color:var(--fg); border-color:var(--accent); }
  .vpin.inco { color:var(--accent); }
  .vpin.dragging { opacity:.42; }
  .vpin.drop-before::before, .vpin.drop-after::after {
    content:''; position:absolute; top:3px; bottom:3px; width:3px; border-radius:2px;
    background:var(--accent); z-index:4;
  }
  .vpin.drop-before::before { left:-4px; }
  .vpin.drop-after::after { right:-4px; }
  #vstrip {
    flex:1 1 auto; overflow-y:auto; overflow-x:hidden; padding:6px 6px 10px;
    display:flex; flex-direction:column; gap:3px; scrollbar-width:thin;
  }
  .vgrp {
    border-radius:10px; padding:4px; margin:2px 0;
    border:1px solid transparent; border-left:3px solid var(--gc, var(--accent));
    background:rgba(128,128,128,.07); display:flex; flex-direction:column; gap:2px;
    transition:background-color .12s ease, border-color .12s ease;
  }
  .vgrp.drop-target { background:var(--accent-soft); border-color:var(--accent); }
  body.collapsed .vgrp { padding:3px 2px; border-left-width:2px; }
  .vgrp-head {
    display:flex; align-items:center; gap:6px; padding:4px 6px; border-radius:7px;
    cursor:pointer; font-size:11.5px; color:var(--fg);
  }
  .vgrp-head:hover { background:var(--hover); }
  body.collapsed .vgrp-head { justify-content:center; padding:4px 0; }
  .vgrp-head .gd {
    width:9px; height:9px; border-radius:50%; flex:0 0 auto;
    box-shadow:inset 0 0 0 1px rgba(0,0,0,.15);
  }
  .vgrp-head .gn { font-weight:600; flex:1 1 auto; overflow:hidden; text-overflow:ellipsis; white-space:nowrap; }
  .vgrp-head .gct { color:var(--fg2); font-size:10px; flex:0 0 auto; }
  .vgrp-head .chev { color:var(--fg2); font-size:10px; flex:0 0 auto; }
  body.collapsed .vgrp-head .gn, body.collapsed .vgrp-head .gct, body.collapsed .vgrp-head .chev { display:none; }
  .vgrp-items { display:flex; flex-direction:column; gap:2px; }
  .vtab {
    position:relative; display:flex; align-items:center; gap:8px; height:34px;
    padding:0 7px 0 9px; border-radius:8px; color:var(--fg2); cursor:default;
    flex:0 0 auto; transition:background-color .12s ease, color .12s ease;
  }
  .vtab:hover { background:var(--tab-hov); color:var(--fg); }
  .vtab.active {
    background:var(--tb); color:var(--fg); font-weight:500;
    box-shadow:inset 3px 0 0 var(--accent), 0 1px 2px rgba(0,0,0,.08);
  }
  .vtab.inco { color:var(--accent); }
  .vtab.sleep { opacity:.62; }
  .vtab.split-pane { box-shadow:inset 3px 0 0 var(--fg2); }
  .vtab.sleep .vt { font-style:italic; }
  .vtab.dragging { opacity:.42; }
  .vtab.drop-before::before, .vtab.drop-after::after {
    content:''; position:absolute; left:6px; right:6px; height:3px; border-radius:2px;
    background:var(--accent); z-index:4; pointer-events:none;
  }
  .vtab.drop-before::before { top:-2px; }
  .vtab.drop-after::after { bottom:-2px; }
  .vico {
    width:20px; height:20px; border-radius:6px; background:var(--omni);
    display:flex; align-items:center; justify-content:center;
    font-size:11px; font-weight:600; flex:0 0 auto; color:var(--fg); overflow:hidden;
  }
  .vfav { width:16px; height:16px; border-radius:3px; object-fit:contain; display:block; }
  @keyframes rc-vspin { to { transform:rotate(360deg); } }
  .vspin {
    width:13px; height:13px; border:2px solid var(--bord); border-top-color:var(--accent);
    border-radius:50%; animation:rc-vspin .75s linear infinite; display:inline-block;
  }
  .vtab.active .vico { background:var(--accent-soft); color:var(--accent); }
  .vt { flex:1 1 auto; overflow:hidden; white-space:nowrap; text-overflow:ellipsis; font-size:12px; }
  .vtab .aud {
    width:18px; height:18px; border-radius:50%; display:flex; align-items:center;
    justify-content:center; font-size:11px; flex:0 0 auto; cursor:pointer;
  }
  .vtab .aud:hover { background:var(--hover); }
  .vtab .x {
    width:18px; height:18px; border-radius:50%; display:flex; align-items:center;
    justify-content:center; font-size:14px; color:var(--fg2); flex:0 0 auto; opacity:0;
  }
  .vtab:hover .x, .vtab.active .x { opacity:.9; }
  .vtab .x:hover { background:var(--hover); color:var(--fg); opacity:1; }
  body.collapsed .vtab { padding:0; justify-content:center; height:36px; }
  body.collapsed .vtab .vt, body.collapsed .vtab .x, body.collapsed .vtab .aud { display:none; }
  .vs-tail {
    flex:1 0 28px; min-height:28px; border-radius:8px; margin-top:2px;
    transition:background-color .12s ease;
  }
  .vs-tail.drop-target { background:var(--accent-soft); outline:2px dashed var(--accent); }
  .vs-foot {
    padding:8px; border-top:1px solid var(--bord); flex:0 0 auto;
    display:flex; gap:6px;
  }
  body.collapsed .vs-foot { justify-content:center; padding:8px 6px; }
  #vs-new {
    flex:1 1 auto; height:32px; border:1px solid var(--bord); background:var(--omni);
    color:var(--fg); border-radius:9px; font:12px system-ui,sans-serif; font-weight:500;
    cursor:pointer; display:flex; align-items:center; justify-content:center; gap:6px;
  }
  #vs-new:hover { background:var(--hover); }
  body.collapsed #vs-new { flex:0 0 36px; width:36px; padding:0; }
  body.collapsed #vs-new .vs-nlbl { display:none; }
</style></head>
<body>
  <div class="vs-shell">
    <div class="vs-head">
      <button class="vs-btn" id="vs-col" title="Collapse sidebar"><svg width="16" height="16" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.9" stroke-linecap="round" stroke-linejoin="round"><rect x="3" y="4" width="18" height="16" rx="2"/><path d="M9 4v16"/></svg></button>
      <div class="vs-title"><span>Tabs</span><span class="vs-cnt" id="vs-cnt">0</span></div>
      <button class="vs-btn" id="vs-search" title="Search tabs (Ctrl+Shift+A)"><svg width="15" height="15" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round"><circle cx="11" cy="11" r="7"/><path d="M20 20l-3.5-3.5"/></svg></button>
      <button class="vs-btn" id="vs-horiz" title="Switch to horizontal tabs"><svg width="15" height="15" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.9" stroke-linecap="round" stroke-linejoin="round"><path d="M7 7h12l-3-3M17 17H5l3 3"/></svg></button>
    </div>
    <div id="vs-pins"></div>
    <div id="vstrip"></div>
    <div class="vs-foot">
      <button id="vs-new" title="New tab (Ctrl+T)"><span>+</span><span class="vs-nlbl">New tab</span></button>
    </div>
  </div>
<script>
  const send = (o) => window.ipc.postMessage(JSON.stringify(o));
  const pinsEl = document.getElementById('vs-pins');
  const vstrip = document.getElementById('vstrip');
  const cntEl = document.getElementById('vs-cnt');
  const colBtn = document.getElementById('vs-col');
  const GRP_COLORS = ['#5f6368','#1a73e8','#d93025','#f9ab00','#1e8e3e','#f06292','#a142f4','#00acc1','#fa903e'];
  let state = { tabs: [], activeId: 0, collapsed: false };
  let collapsedGroups = new Set();
  let lastActiveId = -1;
  let suppressClick = false;
  let drag = null;

  document.getElementById('vs-col').onclick = () => send({ c: 'sidebar_collapsed' });
  document.getElementById('vs-search').onclick = () => send({ c: 'tab_search' });
  document.getElementById('vs-horiz').onclick = () => send({ c: 'vertical_tabs' });
  document.getElementById('vs-new').onclick = () => send({ c: 'newtab' });

  function gkey(g) { return g ? (g.name + '|' + (g.color || 0)) : ''; }
  function parseGroup(k) {
    if (!k) return null;
    const i = k.lastIndexOf('|');
    if (i < 0) return { name: k, color: 0 };
    return { name: k.slice(0, i), color: parseInt(k.slice(i + 1), 10) || 0 };
  }
  const VS_SVG = {
    globe: '<svg width="14" height="14" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.9" stroke-linecap="round"><circle cx="12" cy="12" r="9"/><path d="M3 12h18M12 3a14 14 0 0 1 0 18M12 3a14 14 0 0 0 0 18"/></svg>',
    inco: '<svg width="14" height="14" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.9" stroke-linecap="round"><path d="M3 11h18M7 11l1.5-5h7L17 11"/><circle cx="8" cy="16.5" r="2.5"/><circle cx="16" cy="16.5" r="2.5"/><path d="M10.5 16.5h3"/></svg>',
    sleep: '<svg width="13" height="13" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round"><path d="M20 14.5A8 8 0 0 1 9.5 4a7 7 0 1 0 10.5 10.5z"/></svg>',
    volOn: '<svg width="13" height="13" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><path d="M11 5L6 9H3v6h3l5 4V5z"/><path d="M15.5 8.5a5 5 0 0 1 0 7"/></svg>',
    volOff: '<svg width="13" height="13" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><path d="M11 5L6 9H3v6h3l5 4V5z"/><path d="M22 9l-6 6M16 9l6 6"/></svg>',
    closeX: '<svg width="12" height="12" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2.2" stroke-linecap="round"><path d="M6 6l12 12M18 6L6 18"/></svg>',
    split: '<svg width="12" height="12" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.9" stroke-linecap="round"><rect x="3" y="4" width="18" height="16" rx="2"/><path d="M12 4v16"/></svg>',
    plus: '<svg width="14" height="14" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2.1" stroke-linecap="round"><path d="M12 5v14M5 12h14"/></svg>',
  };
  document.getElementById('vs-new').innerHTML = VS_SVG.plus + '<span class="vs-nlbl">New tab</span>';
  function fallbackVIcon(t) {
    if (t.sleeping) return VS_SVG.sleep;
    if (t.incognito) return VS_SVG.inco;
    return VS_SVG.globe;
  }
  function fillVIcon(host, t) {
    host.textContent = '';
    if (t.loading) {
      const sp = document.createElement('span');
      sp.className = 'vspin';
      host.appendChild(sp);
      return;
    }
    if (t.favicon) {
      const img = document.createElement('img');
      img.className = 'vfav';
      img.alt = '';
      img.referrerPolicy = 'no-referrer';
      img.onerror = () => { host.innerHTML = fallbackVIcon(t); };
      img.src = t.favicon;
      host.appendChild(img);
      return;
    }
    host.innerHTML = fallbackVIcon(t);
  }
  function applyPalette(st) {
    document.body.dataset.theme = st.theme === 'dark' ? 'dark' : 'light';
    const pal = st.palette || {};
    const root = document.body.style;
    if (pal.strip) root.setProperty('--strip', pal.strip);
    if (pal.toolbar) root.setProperty('--tb', pal.toolbar);
    if (pal.omni) root.setProperty('--omni', pal.omni);
    if (pal.fg) root.setProperty('--fg', pal.fg);
    if (pal.fg2) root.setProperty('--fg2', pal.fg2);
    if (pal.border) root.setProperty('--bord', pal.border);
    if (pal.hover) root.setProperty('--hover', pal.hover);
    if (pal.tab_hover) root.setProperty('--tab-hov', pal.tab_hover);
    if (pal.accent) root.setProperty('--accent', pal.accent);
    if (pal.accent_fg) root.setProperty('--accent-fg', pal.accent_fg);
    if (pal.accent_soft) root.setProperty('--accent-soft', pal.accent_soft);
  }
  function clearDragUI() {
    document.querySelectorAll('.dragging').forEach(x => x.classList.remove('dragging'));
    document.querySelectorAll('.drop-before,.drop-after').forEach(x => { x.classList.remove('drop-before'); x.classList.remove('drop-after'); });
    document.querySelectorAll('.drop-target').forEach(x => x.classList.remove('drop-target'));
  }
  function attachTabEvents(el, t, pinned) {
    el.addEventListener('contextmenu', (e) => {
      e.preventDefault();
      e.stopPropagation();
      send({ c: 'open_tab_menu', i: t.id, x: e.clientX, y: e.clientY });
    });
    el.addEventListener('auxclick', (e) => {
      if (e.button === 1) { e.preventDefault(); send({ c: 'close', i: t.id }); }
    });
    el.addEventListener('pointerdown', (e) => {
      if (e.button !== 0 || e.target.closest('.x') || e.target.closest('.aud')) return;
      drag = { tabId: t.id, pinned: !!pinned, startX: e.clientX, startY: e.clientY, active: false, drop: null, el };
    });
    el.onclick = () => {
      if (suppressClick) { suppressClick = false; return; }
      send({ c: 'activate', i: t.id });
    };
  }
  function buildPin(t) {
    const d = document.createElement('div');
    d.className = 'vpin' + (t.id === state.activeId ? ' active' : '') + (t.incognito ? ' inco' : '');
    d.dataset.id = t.id;
    d.title = (t.title || 'Pinned tab') + (t.url ? '\n' + t.url : '');
    fillVIcon(d, t);
    attachTabEvents(d, t, true);
    return d;
  }
  function buildVTab(t) {
    const isSplit = state.splitTabId && t.id === state.splitTabId;
    const d = document.createElement('div');
    d.className = 'vtab' + (t.id === state.activeId ? ' active' : '') + (isSplit ? ' split-pane' : '') + (t.incognito ? ' inco' : '') + (t.sleeping ? ' sleep' : '');
    d.dataset.id = t.id;
    d.title = (isSplit ? '[Split view right pane] ' : '') + (t.sleeping ? '[Sleeping to save memory] ' : (t.memKb > 0 ? '[Memory: ' + Math.round(t.memKb / 1024) + ' MB] ' : '')) + (t.title || '') + (t.url ? '\n' + t.url : '');
    const ico = document.createElement('span');
    ico.className = 'vico';
    fillVIcon(ico, t);
    d.appendChild(ico);
    const lbl = document.createElement('span');
    lbl.className = 'vt';
    lbl.textContent = (isSplit ? '\u25EB ' : '') + (t.title || 'New Tab');
    d.appendChild(lbl);
    if (t.audible || t.muted) {
      const aud = document.createElement('span');
      aud.className = 'aud';
      aud.innerHTML = t.muted ? VS_SVG.volOff : VS_SVG.volOn;
      aud.title = t.siteMuted ? 'Site muted (click to unmute tab)' : (t.muted ? 'Unmute tab' : 'Mute tab');
      aud.onclick = (ev) => { ev.stopPropagation(); send({ c: 'mute', i: t.id }); };
      d.appendChild(aud);
    }
    const x = document.createElement('span');
    x.className = 'x';
    x.innerHTML = VS_SVG.closeX;
    x.title = 'Close tab (Ctrl+W)';
    x.onclick = (ev) => { ev.stopPropagation(); send({ c: 'close', i: t.id }); };
    d.appendChild(x);
    attachTabEvents(d, t, false);
    return d;
  }
  function buildGroupBox(gk, items, activeGroup) {
    const g = parseGroup(gk);
    const isCollapsed = collapsedGroups.has(gk);
    const box = document.createElement('div');
    box.className = 'vgrp';
    box.dataset.gk = gk;
    box.style.setProperty('--gc', GRP_COLORS[Math.min(g.color, 8)] || GRP_COLORS[0]);
    const head = document.createElement('div');
    head.className = 'vgrp-head';
    head.title = (g.name || 'Unnamed group') + ' — ' + items.length + (items.length === 1 ? ' tab' : ' tabs');
    const dot = document.createElement('span');
    dot.className = 'gd';
    dot.style.background = GRP_COLORS[Math.min(g.color, 8)] || GRP_COLORS[0];
    head.appendChild(dot);
    const gn = document.createElement('span');
    gn.className = 'gn';
    gn.textContent = g.name || 'Group';
    head.appendChild(gn);
    const ct = document.createElement('span');
    ct.className = 'gct';
    ct.textContent = items.length;
    head.appendChild(ct);
    const ch = document.createElement('span');
    ch.className = 'chev';
    ch.textContent = isCollapsed ? '\u25B8' : '\u25BE';
    head.appendChild(ch);
    head.onclick = (e) => {
      e.stopPropagation();
      if (collapsedGroups.has(gk)) collapsedGroups.delete(gk);
      else collapsedGroups.add(gk);
      renderSidebarTabs();
    };
    head.addEventListener('contextmenu', (e) => {
      e.preventDefault();
      e.stopPropagation();
      send({ c: 'open_group_menu', name: g.name, color: g.color, x: e.clientX, y: e.clientY });
    });
    box.appendChild(head);
    const list = document.createElement('div');
    list.className = 'vgrp-items';
    for (const t of items) {
      if (isCollapsed && gk !== activeGroup && t.id !== state.activeId) continue;
      list.appendChild(buildVTab(t));
    }
    box.appendChild(list);
    return box;
  }
  function renderSidebarTabs() {
    pinsEl.innerHTML = '';
    vstrip.innerHTML = '';
    const all = state.tabs || [];
    cntEl.textContent = all.length;
    const pinned = all.filter(t => t.pinned);
    pinsEl.classList.toggle('has', pinned.length > 0);
    for (const t of pinned) pinsEl.appendChild(buildPin(t));

    const activeGroup = gkey((all.find(t => t.id === state.activeId) || {}).group);
    const unpinned = all.filter(t => !t.pinned);
    let i = 0;
    while (i < unpinned.length) {
      const t = unpinned[i];
      const gk = gkey(t.group);
      if (!gk) {
        vstrip.appendChild(buildVTab(t));
        i++;
      } else {
        const items = [];
        while (i < unpinned.length && gkey(unpinned[i].group) === gk) {
          items.push(unpinned[i]);
          i++;
        }
        vstrip.appendChild(buildGroupBox(gk, items, activeGroup));
      }
    }
    const tail = document.createElement('div');
    tail.className = 'vs-tail';
    tail.id = 'vs-tail';
    vstrip.appendChild(tail);

    if (state.activeId !== lastActiveId) {
      lastActiveId = state.activeId;
      const cur = document.querySelector('.vtab.active, .vpin.active');
      if (cur && cur.scrollIntoView) cur.scrollIntoView({ block: 'nearest' });
    }
  }
  function computeVerticalDrop(ev) {
    if (drag.pinned) {
      const pins = Array.from(pinsEl.querySelectorAll('.vpin'));
      for (let k = 0; k < pins.length; k++) {
        const el = pins[k];
        const r = el.getBoundingClientRect();
        const mid = r.left + r.width / 2;
        const tid = +el.dataset.id;
        const realIdx = (state.tabs || []).findIndex(t => t.id === tid);
        if (ev.clientX < mid || k === pins.length - 1) {
          const before = ev.clientX < mid;
          return { el, before, slot: before ? realIdx : realIdx + 1, updateGroup: false, group: null };
        }
      }
      return null;
    }
    const vtabs = Array.from(vstrip.querySelectorAll('.vtab'));
    const tail = document.getElementById('vs-tail');
    if (tail) {
      const tr = tail.getBoundingClientRect();
      if (ev.clientY >= tr.top && ev.clientY <= tr.bottom + 20) {
        return { el: tail, isZone: true, slot: (state.tabs || []).length, updateGroup: true, group: null };
      }
    }
    const grps = Array.from(vstrip.querySelectorAll('.vgrp'));
    for (const grpEl of grps) {
      const head = grpEl.querySelector('.vgrp-head');
      if (head) {
        const hr = head.getBoundingClientRect();
        if (ev.clientY >= hr.top && ev.clientY <= hr.bottom) {
          const g = parseGroup(grpEl.dataset.gk || '');
          let lastIdx = -1;
          (state.tabs || []).forEach((t, idx) => {
            if (!t.pinned && t.group && gkey(t.group) === gkey(g)) lastIdx = idx;
          });
          if (lastIdx >= 0) return { el: grpEl, isZone: true, slot: lastIdx + 1, updateGroup: true, group: g };
        }
      }
    }
    if (!vtabs.length) return null;
    for (let k = 0; k < vtabs.length; k++) {
      const el = vtabs[k];
      const r = el.getBoundingClientRect();
      const mid = r.top + r.height / 2;
      const tid = +el.dataset.id;
      const realIdx = (state.tabs || []).findIndex(t => t.id === tid);
      const tobj = state.tabs[realIdx];
      if (ev.clientY < mid || k === vtabs.length - 1) {
        const before = ev.clientY < mid;
        return {
          el,
          before,
          isZone: false,
          slot: before ? realIdx : realIdx + 1,
          updateGroup: true,
          group: (tobj && tobj.group) ? tobj.group : null
        };
      }
    }
    return null;
  }
  document.addEventListener('pointermove', (ev) => {
    if (!drag) return;
    if (!drag.active) {
      if (Math.hypot(ev.clientX - drag.startX, ev.clientY - drag.startY) < 6) return;
      drag.active = true;
      suppressClick = true;
      drag.el.classList.add('dragging');
    }
    clearDragUI();
    drag.el.classList.add('dragging');
    const tearOff = (ev.clientX > window.innerWidth + 24 || ev.clientX < -24) && Math.abs(ev.clientX - drag.startX) > 32;
    drag.tearOff = tearOff;
    if (tearOff) {
      drag.drop = null;
      return;
    }
    const drop = computeVerticalDrop(ev);
    drag.drop = drop;
    if (!drop) return;
    if (drop.isZone) drop.el.classList.add('drop-target');
    else drop.el.classList.add(drop.before ? 'drop-before' : 'drop-after');
  });
  function finishDrag(ev) {
    if (!drag) return;
    const d = drag;
    drag = null;
    clearDragUI();
    if (d.active && d.tearOff && ev && ev.type === 'pointerup') {
      send({
        c: 'tear_off_tab',
        i: d.tabId,
        x: Math.round(ev.screenX || 0),
        y: Math.round(ev.screenY || 0)
      });
      setTimeout(() => { suppressClick = false; }, 0);
      return;
    }
    if (d.active && d.drop) {
      const fromIdx = (state.tabs || []).findIndex(x => x.id === d.tabId);
      if (fromIdx >= 0) {
        let to = d.drop.slot;
        if (fromIdx < to) to = Math.max(0, to - 1);
        const g = d.drop.group;
        send({
          c: 'move_tab',
          i: d.tabId,
          to,
          ug: !!d.drop.updateGroup,
          has_g: !!g,
          name: g ? g.name : '',
          color: g ? g.color : 0
        });
      }
      setTimeout(() => { suppressClick = false; }, 0);
    }
  }
  document.addEventListener('pointerup', finishDrag);
  document.addEventListener('pointercancel', finishDrag);
  window.addEventListener('mousedown', (ev) => {
    if (ev.button === 3) { ev.preventDefault(); send({ c: 'back' }); }
    else if (ev.button === 4) { ev.preventDefault(); send({ c: 'forward' }); }
  });

  window.renderSidebar = (st) => {
    state = st;
    applyPalette(st);
    const col = !!st.collapsed;
    document.body.classList.toggle('collapsed', col);
    colBtn.title = col ? 'Expand sidebar' : 'Collapse sidebar';
    renderSidebarTabs();
  };
</script>
</body></html>"#
        .to_string()
}

pub fn side_panel_html() -> String {
    r#"<!doctype html>
<html><head><meta charset="utf-8"><style>
  * { box-sizing:border-box; }
  html, body { margin:0; height:100%; overflow:hidden; background:var(--tb); color:var(--fg); user-select:none; }
  body {
    font:12px system-ui,"Segoe UI",Roboto,Arial,sans-serif;
    color-scheme:light;
    --strip:#dee1e6; --tb:#ffffff; --omni:#f1f3f4; --fg:#202124; --fg2:#5f6368;
    --bord:#dadce0; --hover:#e8eaed;
    --accent:#1a73e8; --accent-fg:#ffffff; --accent-soft:#e8f0fe;
    display:flex; flex-direction:column; border-left:1px solid var(--bord);
  }
  body[data-theme=dark] {
    color-scheme:dark;
    --strip:#202124; --tb:#292a2d; --omni:#1f2023; --fg:#e8eaed; --fg2:#9aa0a6;
    --bord:#3c4043; --hover:#3c4043;
    --accent:#8ab4f8; --accent-fg:#202124; --accent-soft:#303a4b;
  }
  #sp-head {
    display:flex; align-items:center; gap:6px; padding:8px 10px;
    border-bottom:1px solid var(--bord); background:var(--tb); flex:0 0 auto;
  }
  #sp-tabs { display:flex; align-items:center; gap:3px; flex:1 1 auto; min-width:0; }
  .sp-tab {
    border:0; border-radius:14px; padding:5px 10px; background:transparent; color:var(--fg2);
    font:500 12px inherit; cursor:pointer; white-space:nowrap; transition:background-color .12s ease, color .12s ease;
  }
  .sp-tab:hover { background:var(--hover); color:var(--fg); }
  .sp-tab.on { background:var(--accent-soft); color:var(--accent); font-weight:600; }
  #sp-close {
    width:26px; height:26px; border:0; border-radius:50%; background:transparent; color:var(--fg2);
    cursor:pointer; display:flex; align-items:center; justify-content:center; flex:0 0 auto;
  }
  #sp-close:hover { background:var(--hover); color:var(--fg); }
  #sp-tools {
    padding:8px 10px; display:flex; align-items:center; gap:6px;
    border-bottom:1px solid var(--bord); flex:0 0 auto;
  }
  #sp-search {
    flex:1 1 auto; min-width:0; height:28px; border:1px solid var(--bord); border-radius:14px;
    background:var(--omni); color:var(--fg); padding:0 10px; font:12px inherit; outline:none;
  }
  #sp-search:focus { border-color:var(--accent); }
  .sp-btn {
    height:28px; padding:0 10px; border:1px solid var(--bord); border-radius:14px;
    background:var(--omni); color:var(--fg); font:500 11.5px inherit; cursor:pointer;
    display:inline-flex; align-items:center; gap:5px; white-space:nowrap;
  }
  .sp-btn:hover { background:var(--hover); }
  .sp-btn.pri { background:var(--accent); color:var(--accent-fg); border-color:transparent; }
  .sp-btn:disabled { opacity:.45; cursor:default; }
  #sp-body { flex:1 1 auto; overflow:auto; padding:6px 6px 14px; }
  #sp-body::-webkit-scrollbar { width:6px; }
  #sp-body::-webkit-scrollbar-thumb { background:var(--bord); border-radius:3px; }
  .sp-sec {
    margin:10px 6px 4px; font-size:11px; font-weight:600; color:var(--fg2);
    text-transform:uppercase; letter-spacing:.4px;
  }
  .sp-row {
    display:flex; align-items:center; gap:8px; padding:7px 8px; margin:1px 0;
    border-radius:8px; cursor:pointer; transition:background-color .1s ease;
  }
  .sp-row:hover { background:var(--hover); }
  .sp-ic { width:20px; height:20px; border-radius:5px; background:var(--tb); display:inline-flex; align-items:center; justify-content:center; flex:0 0 auto; overflow:hidden; }
  .sp-fav { width:14px; height:14px; border-radius:2px; object-fit:contain; display:block; }
  .sp-fav-ch { width:20px; height:20px; border-radius:5px; background:var(--accent-soft); color:var(--accent); font:600 10px/1 system-ui,sans-serif; display:inline-flex; align-items:center; justify-content:center; }
  .sp-meta { flex:1 1 auto; min-width:0; }
  .sp-title { font-size:12.5px; font-weight:500; white-space:nowrap; overflow:hidden; text-overflow:ellipsis; }
  .sp-sub { font-size:11px; color:var(--fg2); white-space:nowrap; overflow:hidden; text-overflow:ellipsis; }
  .sp-acts { display:none; align-items:center; gap:2px; flex:0 0 auto; }
  .sp-row:hover .sp-acts { display:flex; }
  .sp-act {
    width:22px; height:22px; border:0; border-radius:50%; background:transparent; color:var(--fg2);
    cursor:pointer; display:flex; align-items:center; justify-content:center; font-size:13px;
  }
  .sp-act:hover { background:var(--tb); color:var(--fg); }
  .sp-empty { padding:24px 14px; text-align:center; color:var(--fg2); line-height:1.5; }
  .sp-dot { width:8px; height:8px; border-radius:50%; flex:0 0 auto; }
</style></head>
<body>
  <div id="sp-head">
    <div id="sp-tabs">
      <button class="sp-tab on" data-sptab="reading">Reading list</button>
      <button class="sp-tab" data-sptab="bookmarks">Bookmarks</button>
      <button class="sp-tab" data-sptab="history">History</button>
    </div>
    <button id="sp-close" title="Close side panel"><svg width="14" height="14" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2.2" stroke-linecap="round"><path d="M6 6l12 12M18 6L6 18"/></svg></button>
  </div>
  <div id="sp-tools"></div>
  <div id="sp-body"></div>
<script>
  const send = (o) => window.ipc.postMessage(JSON.stringify(o));
  const GRP_COLORS = ['#5f6368','#1a73e8','#d93025','#f9ab00','#1e8e3e','#f06292','#a142f4','#00acc1','#fa903e'];
  let state = { tab: 'reading', readingList: [], bookmarks: [], savedGroups: [], history: [], url: '' };
  let query = '';
  function esc(s) {
    return String(s == null ? '' : s).replace(/[&<>"']/g, c => ({'&':'&amp;','<':'&lt;','>':'&gt;','"':'&quot;',"'":'&#39;'}[c]));
  }
  function hostOf(u) {
    try { return new URL(u).host || u; } catch (_) { return u || ''; }
  }
  function siteIconHtml(u, title) {
    const h = hostOf(u);
    const ch = esc(((h || title || 'W').trim()[0] || 'W').toUpperCase());
    if (u && (u.startsWith('http://') || u.startsWith('https://')) && h) {
      return '<span class="sp-ic"><img class="sp-fav" src="https://www.google.com/s2/favicons?domain=' + encodeURIComponent(h) + '&sz=32" alt="" referrerpolicy="no-referrer" onerror="this.style.display=\'none\';this.nextElementSibling.style.display=\'inline-flex\';"><span class="sp-fav-ch" style="display:none">' + ch + '</span></span>';
    }
    return '<span class="sp-ic"><span class="sp-fav-ch">' + ch + '</span></span>';
  }
  function applyPalette(st) {
    const dark = (st && st.theme === 'dark') || (st && st.palette && st.palette.dark);
    document.body.dataset.theme = dark ? 'dark' : 'light';
    const p = st && st.palette;
    if (!p) return;
    const s = document.body.style;
    if (p.strip) s.setProperty('--strip', p.strip);
    if (p.toolbar) s.setProperty('--tb', p.toolbar);
    if (p.omni) s.setProperty('--omni', p.omni);
    if (p.fg) s.setProperty('--fg', p.fg);
    if (p.fg2) s.setProperty('--fg2', p.fg2);
    if (p.border) s.setProperty('--bord', p.border);
    if (p.hover) s.setProperty('--hover', p.hover);
    if (p.accent) s.setProperty('--accent', p.accent);
    if (p.accent_fg) s.setProperty('--accent-fg', p.accent_fg);
    if (p.accent_soft) s.setProperty('--accent-soft', p.accent_soft);
  }
  document.getElementById('sp-close').onclick = () => send({ c: 'side_panel_toggle' });
  document.querySelectorAll('.sp-tab').forEach(btn => {
    btn.onclick = () => {
      query = '';
      send({ c: 'side_panel_open', s: btn.getAttribute('data-sptab') });
    };
  });
  window.addEventListener('mousedown', (ev) => {
    if (ev.button === 3) { ev.preventDefault(); send({ c: 'back' }); }
    else if (ev.button === 4) { ev.preventDefault(); send({ c: 'forward' }); }
  });
  function bindNavRows(root) {
    root.querySelectorAll('[data-sp-url]').forEach(el => {
      const u = el.getAttribute('data-sp-url');
      el.onclick = (ev) => {
        if (ev.target.closest('.sp-acts')) return;
        send({ c: 'nav', u });
      };
      el.onauxclick = (ev) => {
        if (ev.button === 1) { ev.preventDefault(); send({ c: 'nav_new_tab', u }); }
      };
    });
  }
  function renderSidePanelView() {
    const tab = state.tab || 'reading';
    document.querySelectorAll('.sp-tab').forEach(b => b.classList.toggle('on', b.getAttribute('data-sptab') === tab));
    const tools = document.getElementById('sp-tools');
    const body = document.getElementById('sp-body');
    const isWeb = !!(state.url && (state.url.startsWith('http://') || state.url.startsWith('https://')));
    if (tab === 'reading') {
      tools.innerHTML = '<button class="sp-btn pri" id="rl-add-cur"' + (isWeb && !state.incognito ? '' : ' disabled') + '>+ Add current tab</button>'
        + '<span style="margin-left:auto;font-size:11px;color:var(--fg2);">' + (state.readingList || []).length + ' saved</span>';
      document.getElementById('rl-add-cur').onclick = () => send({ c: 'rl_add_current' });
      const rl = Array.isArray(state.readingList) ? state.readingList : [];
      if (!rl.length) {
        body.innerHTML = '<div class="sp-empty">Save pages to read later.<br>Click <b>Add current tab</b> above or use <b>Bookmarks and lists</b>.</div>';
        return;
      }
      const unread = rl.filter(x => !x.read);
      const read = rl.filter(x => x.read);
      const rowHtml = (it) => '<div class="sp-row" data-sp-url="' + esc(it.url) + '" title="' + esc(it.url) + '">'
        + siteIconHtml(it.url, it.title)
        + '<div class="sp-meta"><div class="sp-title">' + esc(it.title || it.url) + '</div><div class="sp-sub">' + esc(hostOf(it.url)) + '</div></div>'
        + '<div class="sp-acts">'
        + '  <button class="sp-act" data-rl-read="' + esc(it.url) + '" data-next="' + (it.read ? '0' : '1') + '" title="' + (it.read ? 'Mark as unread' : 'Mark as read') + '">' + (it.read ? '&#8634;' : '&#10003;') + '</button>'
        + '  <button class="sp-act" data-rl-rm="' + esc(it.url) + '" title="Remove from reading list">&times;</button>'
        + '</div></div>';
      let h = '';
      if (unread.length) h += '<div class="sp-sec">Unread (' + unread.length + ')</div>' + unread.map(rowHtml).join('');
      if (read.length) h += '<div class="sp-sec">Pages you\'ve read (' + read.length + ')</div>' + read.map(rowHtml).join('');
      body.innerHTML = h;
      bindNavRows(body);
      body.querySelectorAll('[data-rl-read]').forEach(btn => {
        btn.onclick = (ev) => {
          ev.stopPropagation();
          send({ c: 'rl_set_read', u: btn.getAttribute('data-rl-read'), b: btn.getAttribute('data-next') === '1' });
        };
      });
      body.querySelectorAll('[data-rl-rm]').forEach(btn => {
        btn.onclick = (ev) => {
          ev.stopPropagation();
          send({ c: 'rl_remove', u: btn.getAttribute('data-rl-rm') });
        };
      });
    } else if (tab === 'bookmarks') {
      tools.innerHTML = '<input id="sp-search" placeholder="Search bookmarks" value="' + esc(query) + '">'
        + '<button class="sp-btn" id="sp-bm-mgr" title="Open Bookmark Manager">Manager</button>';
      const inp = document.getElementById('sp-search');
      inp.oninput = () => { query = inp.value; renderBookmarksBody(); };
      document.getElementById('sp-bm-mgr').onclick = () => send({ c: 'bookmarks' });
      renderBookmarksBody();
    } else {
      tools.innerHTML = '<input id="sp-search" placeholder="Search history" value="' + esc(query) + '">'
        + '<button class="sp-btn" id="sp-hist-full" title="Open full History">History</button>';
      const inp = document.getElementById('sp-search');
      inp.oninput = () => { query = inp.value; renderHistoryBody(); };
      document.getElementById('sp-hist-full').onclick = () => send({ c: 'history' });
      renderHistoryBody();
    }
  }
  function renderBookmarksBody() {
    const body = document.getElementById('sp-body');
    const q = (query || '').trim().toLowerCase();
    const sgs = (state.savedGroups || []).filter(sg => !q || (sg.name || '').toLowerCase().includes(q));
    const bms = (state.bookmarks || []).filter(b => !q || (b.title || '').toLowerCase().includes(q) || (b.url || '').toLowerCase().includes(q));
    let h = '';
    if (sgs.length) {
      h += '<div class="sp-sec">Saved tab groups (' + sgs.length + ')</div>';
      sgs.forEach(sg => {
        const hex = GRP_COLORS[Math.min(sg.color || 0, 8)] || GRP_COLORS[0];
        h += '<div class="sp-row" data-sp-sg="' + sg.id + '"><span class="sp-dot" style="background:' + hex + '"></span>'
          + '<div class="sp-meta"><div class="sp-title">' + esc(sg.name || 'Tab group') + '</div><div class="sp-sub">' + ((sg.tabs && sg.tabs.length) || 0) + ' tabs</div></div></div>';
      });
    }
    if (bms.length) {
      h += '<div class="sp-sec">Bookmarks (' + bms.length + ')</div>';
      bms.slice(0, 120).forEach(b => {
        h += '<div class="sp-row" data-sp-url="' + esc(b.url) + '" title="' + esc(b.url) + '">'
          + siteIconHtml(b.url, b.title)
          + '<div class="sp-meta"><div class="sp-title">' + esc(b.title || b.url) + '</div>'
          + '<div class="sp-sub">' + esc((b.folder ? b.folder + ' \u00b7 ' : '') + hostOf(b.url)) + '</div></div></div>';
      });
    }
    if (!sgs.length && !bms.length) {
      h = '<div class="sp-empty">No bookmarks match.</div>';
    }
    body.innerHTML = h;
    body.querySelectorAll('[data-sp-sg]').forEach(el => {
      el.onclick = () => send({ c: 'saved_group_open', i: +el.getAttribute('data-sp-sg'), b: false });
      el.onauxclick = (ev) => { if (ev.button === 1) { ev.preventDefault(); send({ c: 'saved_group_open', i: +el.getAttribute('data-sp-sg'), b: true }); } };
    });
    bindNavRows(body);
  }
  function renderHistoryBody() {
    const body = document.getElementById('sp-body');
    const q = (query || '').trim().toLowerCase();
    const list = (state.history || []).filter(it => !q || (it.title || '').toLowerCase().includes(q) || (it.url || '').toLowerCase().includes(q));
    if (!list.length) {
      body.innerHTML = '<div class="sp-empty">No recent history entries.</div>';
      return;
    }
    body.innerHTML = list.map(it =>
      '<div class="sp-row" data-sp-url="' + esc(it.url) + '" title="' + esc(it.url) + '">'
      + siteIconHtml(it.url, it.title)
      + '<div class="sp-meta"><div class="sp-title">' + esc(it.title || it.url) + '</div><div class="sp-sub">' + esc(hostOf(it.url)) + '</div></div></div>'
    ).join('');
    bindNavRows(body);
  }
  window.renderSidePanel = (st) => {
    state = st || state;
    applyPalette(st);
    renderSidePanelView();
  };
</script>
</body></html>"#
        .to_string()
}

#[cfg(test)]
mod tests {
    use super::{side_panel_html, sidebar_html, ui_html};

    #[test]
    fn status_bubble_and_chrome_download_copy_present() {
        let html = ui_html();
        assert!(html.contains("id=\"status-bubble\""));
        assert!(html.contains("window.showStatus"));
        assert!(html.contains("Files you download appear here"));
        assert!(html.contains("Show in folder"));
        assert!(html.contains("Clear all"));
        assert!(html.contains("Show full download history in a new tab"));
        assert!(html.contains("1 download in progress"));
        assert!(html.contains("Downloading\\u2026"));
        assert!(html.contains("Add tab to new group"));
        assert!(html.contains("Remove from group"));
        assert!(html.contains("Name this group"));
        assert!(html.contains("Ungroup"));
        assert!(html.contains("Close group"));
        assert!(html.contains("window.toggleTabSearch"));
        assert!(html.contains("Search tabs"));
        assert!(html.contains("Recently closed"));
        assert!(html.contains("GRP_COLORS"));
        assert!(html.contains("id=\"site-info\""));
        assert!(html.contains("Connection is secure"));
        assert!(html.contains("Certificate is valid"));
        assert!(html.contains("Cookies and site data"));
        assert!(html.contains("Site settings"));
        assert!(html.contains("Ask (default)"));
        assert!(html.contains("Reset permissions"));
        assert!(html.contains("View site information"));
        assert!(html.contains("Bookmark this tab"));
        assert!(html.contains("Open bookmark manager"));
        assert!(html.contains("Mute site"));
        assert!(html.contains("Close tabs to the left"));
        assert!(html.contains("Normal Reload"));
        assert!(html.contains("Empty Cache and Hard Reload"));
        assert!(html.contains("Save page as\\u2026"));
        assert!(html.contains("Bookmark all tabs\\u2026"));
        assert!(html.contains("openBookmarkPop"));
        assert!(html.contains("tabs-prev"));
        assert!(html.contains("id=\"shield-pop\""));
        assert!(html.contains("Privacy Shield"));
        assert!(html.contains("Global Privacy Control (Sec-GPC)"));
        assert!(html.contains("Sleep this tab"));
        assert!(html.contains("Task manager"));
        assert!(html.contains("id=\"vtabs-btn\""));
        assert!(html.contains("Turn on vertical tabs"));
        assert!(html.contains("computeHorizontalDrop"));
        assert!(html.contains("openTabMenuAt"));
        assert!(html.contains("id=\"media-btn\""));
        assert!(html.contains("id=\"media-pop\""));
        assert!(html.contains("id=\"tab-hover\""));
        assert!(html.contains("Control your music, videos, and more"));
        assert!(html.contains("Picture-in-Picture"));
        assert!(html.contains("mute_site"));
        assert!(html.contains("Memory usage: "));
        assert!(html.contains("id=\"bmbar\""));
        assert!(html.contains("toggleCommandPalette"));
        assert!(html.contains("Open in reading mode"));
        assert!(html.contains("Create QR Code for this page"));
        assert!(html.contains("openQrModal"));
        assert!(html.contains("Paste and go"));
        assert!(html.contains("openDownloadSafetyModal"));
        assert!(html.contains("Discard file"));
        assert!(html.contains("id=\"split-btn\""));
        assert!(html.contains("Move tab to new window"));
        assert!(html.contains("Move group to new window"));
        assert!(html.contains("New window"));
        assert!(html.contains("Open in split view"));
        assert!(html.contains("Close split view"));
        assert!(html.contains("id=\"tab-search-btn\""));
        assert!(html.contains("id=\"zoom-pill\""));
        assert!(html.contains("id=\"profile-btn\""));
        assert!(html.contains("renderProfilePop"));
        assert!(html.contains("makeTabIcon"));
        assert!(html.contains("throbber"));
        assert!(html.contains("id=\"menu-sub\""));
        assert!(html.contains("id=\"clear-modal\""));
        assert!(html.contains("Delete browsing data"));
        assert!(html.contains("Bookmarks and lists"));
        assert!(html.contains("More tools"));
        assert!(html.contains("Cast, save, and share"));
        assert!(html.contains("id=\"bm-folder-drop\""));
        assert!(html.contains("id=\"bm-menu\""));
        assert!(html.contains("Open all in new window"));
        assert!(html.contains("move_tab_to_window"));
        assert!(html.contains("dlRingSvg"));

        let sb = sidebar_html();
        assert!(sb.contains("id=\"vstrip\""));
        assert!(sb.contains("window.renderSidebar"));
        assert!(sb.contains("computeVerticalDrop"));
        assert!(sb.contains("open_tab_menu"));
        assert!(sb.contains("move_tab"));
        assert!(sb.contains("fillVIcon"));

        assert!(html.contains("id=\"side-panel-btn\""));
        assert!(html.contains("saved_group_save"));
        assert!(html.contains("rl_add_current"));
        assert!(html.contains("bm-sgrp"));

        let sp = side_panel_html();
        assert!(sp.contains("window.renderSidePanel"));
        assert!(sp.contains("Reading list"));
        assert!(sp.contains("Bookmarks"));
        assert!(sp.contains("History"));
        assert!(sp.contains("Pages you\\'ve read"));
        assert!(sp.contains("Saved tab groups"));
        assert!(html.contains("id=\"translate-btn\""));
        assert!(html.contains("id=\"translate-pop\""));
        assert!(html.contains("Translate this page"));
        assert!(html.contains("Safety check"));
        assert!(html.contains("id=\"pinned-exts\""));
        assert!(html.contains("ext_pin"));
        assert!(html.contains("Pin to toolbar"));
        assert!(html.contains("New Guest window"));
        assert!(html.contains("Open Guest window"));
        assert!(html.contains("Exit Guest"));
        assert!(html.contains("exit_guest"));
        assert!(html.contains("id=\"win-ctrls\""));
        assert!(html.contains("id=\"win-ctrls-v\""));
        assert!(html.contains("win_drag"));
        assert!(html.contains("win_min"));
        assert!(html.contains("win_max"));
        assert!(html.contains("win_close"));
        assert!(html.contains("win_resize"));
        assert!(html.contains("tear_off_tab"));
        assert!(html.contains("tab_hover_preview"));
        assert!(html.contains("setTabHoverPreview"));
        assert!(html.contains("th-thumb"));
        assert!(sb.contains("tear_off_tab"));
        assert!(html.contains("install_app"));
        assert!(html.contains("Install page as app\\u2026"));
        assert!(html.contains("open_in_browser"));
        assert!(html.contains("body.app-mode"));
        assert!(html.contains("copyCalcResult"));
        assert!(html.contains("activeZoom"));
        assert!(html.contains("id=\"addr-fill-pop\""));
        assert!(html.contains("addr_fill_exec"));
        assert!(html.contains("view_source"));
        assert!(html.contains("View page source"));
        assert!(html.contains("copy_highlight"));
        assert!(html.contains("Copy link to highlight"));
        assert!(html.contains("toggle_cookie_banners"));
        assert!(html.contains("Hide cookie banners"));
        assert!(html.contains("copy_clean_link"));
        assert!(html.contains("Copy clean link"));
        assert!(html.contains("Capture full page screenshot"));
        assert!(html.contains("close_duplicates"));
        assert!(html.contains("Close duplicate tabs"));
        assert!(html.contains("id=\"ws-btn\""));
        assert!(html.contains("id=\"ws-pop\""));
        assert!(html.contains("ws_switch"));
        assert!(html.contains("ws_create"));
        assert!(html.contains("shortcut_action"));
        assert!(html.contains("uiKeyCombo"));
    }
}
