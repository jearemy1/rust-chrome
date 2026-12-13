// Applies the lists' procedural cosmetic filters (`:has-text()`, `:upward()`, `:remove()` ...).
// Evaluated as a function expression and called with the filters for this page, in the JSON the
// adblock engine produces: { selector: [{ type, arg }...], action?: { type, arg? } }.
// A filter that uses an operator we do not know does nothing, so it can never hide the wrong thing.
function (filters) {
  'use strict';
  var MARK = 'data-rc-p';
  var path = location.pathname + location.search;

  // '/re/flags' is a regular expression; anything else is compared literally.
  function toRegex(s) {
    var m = /^\/(.+)\/([a-z]*)$/.exec(s);
    if (!m) return null;
    try { return new RegExp(m[1], m[2]); } catch (_) { return null; }
  }
  function globToRegex(s) {
    return new RegExp('^' + s.replace(/[.+?^${}()|[\]\\]/g, '\\$&').replace(/\*/g, '.*') + '$');
  }
  function literalOrRegex(s) {
    var re = toRegex(s);
    return re ? function (t) { return re.test(t); } : function (t) { return t === s; };
  }
  function globOrRegex(s) {
    var re = toRegex(s) || globToRegex(s);
    return function (t) { return re.test(t); };
  }
  function unique(list) {
    var seen = new Set(), out = [];
    for (var i = 0; i < list.length; i++) {
      if (list[i] && !seen.has(list[i])) { seen.add(list[i]); out.push(list[i]); }
    }
    return out;
  }
  function query(root, selector) {
    try { return Array.prototype.slice.call(root.querySelectorAll(selector)); } catch (_) { return []; }
  }

  // Every operator takes the current element list (null = nothing selected yet) and returns the
  // next one. `[]` ends the filter; returning null keeps "nothing selected yet".
  var OPS = {
    'css-selector': function (nodes, arg) {
      if (nodes === null) return query(document, arg);
      var out = [];
      var sibling = /^\s*[+~]/.test(arg);
      nodes.forEach(function (n) {
        if (sibling) {
          // querySelectorAll only sees descendants, so look from the parent for `+` and `~`.
          n.setAttribute(MARK, '');
          try { out = out.concat(query(n.parentNode || document, '[' + MARK + '] ' + arg.trim())); }
          finally { n.removeAttribute(MARK); }
        } else {
          out = out.concat(query(n, ':scope ' + arg.trim()));
        }
      });
      return unique(out);
    },
    'has-text': function (nodes, arg) {
      if (nodes === null) return [];
      var re = toRegex(arg);
      return nodes.filter(function (n) {
        var t = n.textContent || '';
        return re ? re.test(t) : t.indexOf(arg) !== -1;
      });
    },
    'min-text-length': function (nodes, arg) {
      if (nodes === null) return [];
      var min = parseInt(arg, 10) || 0;
      return nodes.filter(function (n) { return (n.textContent || '').length >= min; });
    },
    'matches-attr': function (nodes, arg) {
      if (nodes === null) return [];
      var m = /^\s*(?:"([^"]*)"|([^=\s]+))\s*(?:=\s*(?:"([^"]*)"|(.*?)))?\s*$/.exec(arg);
      if (!m) return [];
      var nameOk = literalOrRegex(m[1] !== undefined ? m[1] : m[2]);
      var value = m[3] !== undefined ? m[3] : m[4];
      var valueOk = value === undefined ? null : literalOrRegex(value);
      return nodes.filter(function (n) {
        for (var i = 0; i < n.attributes.length; i++) {
          var a = n.attributes[i];
          if (nameOk(a.name) && (valueOk === null || valueOk(a.value))) return true;
        }
        return false;
      });
    },
    'matches-path': function (nodes, arg) {
      return globOrRegex(arg)(path) ? nodes : [];
    },
    upward: function (nodes, arg) {
      if (nodes === null) return [];
      var out = [];
      var steps = /^\d+$/.test(arg) ? parseInt(arg, 10) : 0;
      nodes.forEach(function (n) {
        var t = n;
        if (steps) {
          for (var i = 0; i < steps && t; i++) t = t.parentElement;
        } else {
          try { t = n.parentElement ? n.parentElement.closest(arg) : null; } catch (_) { t = null; }
        }
        if (t) out.push(t);
      });
      return unique(out);
    },
    xpath: function (nodes, arg) {
      var contexts = nodes === null ? [document] : nodes;
      var out = [];
      contexts.forEach(function (ctx) {
        try {
          var snap = document.evaluate(arg, ctx, null, XPathResult.ORDERED_NODE_SNAPSHOT_TYPE, null);
          for (var i = 0; i < snap.snapshotLength; i++) {
            var item = snap.snapshotItem(i);
            if (item && item.nodeType === 1) out.push(item);
          }
        } catch (_) { /* a bad expression selects nothing */ }
      });
      return unique(out);
    }
  };
  function cssMatcher(pseudo) {
    return function (nodes, arg) {
      if (nodes === null) return [];
      var i = arg.indexOf(':');
      if (i < 0) return [];
      var prop = arg.slice(0, i).trim();
      var ok = globOrRegex(arg.slice(i + 1).trim());
      return nodes.filter(function (n) {
        try { return ok(getComputedStyle(n, pseudo).getPropertyValue(prop).trim()); } catch (_) { return false; }
      });
    };
  }
  OPS['matches-css'] = cssMatcher(null);
  OPS['matches-css-before'] = cssMatcher('::before');
  OPS['matches-css-after'] = cssMatcher('::after');

  function select(filter) {
    var nodes = null;
    for (var i = 0; i < filter.selector.length; i++) {
      var op = filter.selector[i];
      var impl = OPS[op.type];
      if (!impl) return [];
      nodes = impl(nodes, op.arg);
      if (nodes !== null && nodes.length === 0) return [];
    }
    return nodes || [];
  }

  function act(el, action) {
    if (!action) { el.style.setProperty('display', 'none', 'important'); return; }
    switch (action.type) {
      case 'remove': el.remove(); break;
      case 'style': el.setAttribute('style', (el.getAttribute('style') || '') + ';' + action.arg); break;
      case 'remove-attr': el.removeAttribute(action.arg); break;
      case 'remove-class': el.classList.remove(action.arg); break;
    }
  }

  // A `style` action appends to the attribute, so each element gets it once per filter.
  var styled = filters.map(function () { return new WeakSet(); });
  function pass() {
    var started = performance.now();
    for (var i = 0; i < filters.length; i++) {
      var f = filters[i];
      try {
        select(f).forEach(function (el) {
          if (f.action && f.action.type === 'style') {
            if (styled[i].has(el)) return;
            styled[i].add(el);
          }
          act(el, f.action);
        });
      } catch (_) { /* never let one filter break the page */ }
    }
    return performance.now() - started;
  }

  // Re-run when the page changes, but wait longer the more a pass costs so a heavy page is
  // never kept busy by its own mutations.
  var timer = 0, delay = 150;
  function schedule() {
    if (timer) return;
    timer = setTimeout(function () {
      timer = 0;
      delay = Math.max(150, Math.min(2000, pass() * 8));
    }, delay);
  }
  delay = Math.max(150, Math.min(2000, pass() * 8));
  new MutationObserver(schedule).observe(document.documentElement, { childList: true, subtree: true });
}
