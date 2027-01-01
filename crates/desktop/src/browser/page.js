// Openfall's page reader. Runs in an isolated world: it shares the DOM with the page but
// not the page's scripts. Installed once per document as globalThis.__openfall(args).
//
// What a person can act on is listed once, in reading order:
//  - real controls (links, buttons, fields, ARIA widgets, editable blocks);
//  - the outermost element with a pointer cursor (sites draw cards and buttons as divs);
//  - inside such an area, blocks that look like buttons (own background or border, short
//    text): the "ADD" on a food card, the "Buy" on a product tile.
// Hidden, see-through and covered elements are left out (covered: a hit test at the
// element's centre lands on something else, such as a modal or a sticky banner).
// Short labels that repeat ("ADD", "Select", "More") get the text of their own card, so a
// small model can tell them apart: `button "ADD — Rasam (350 ml) · ₹99"`.
globalThis.__openfall = (function () {
  const S = { ids: new WeakMap(), els: new Map(), next: 1, mut: performance.now(), seen: new Set() };
  new MutationObserver(() => { S.mut = performance.now(); })
    .observe(document, { subtree: true, childList: true, attributes: true, characterData: true });

  const SEL = 'a[href],button,input:not([type=hidden]),select,textarea,summary,' +
    '[role=button],[role=link],[role=checkbox],[role=radio],[role=tab],[role=menuitem],' +
    '[role=menuitemcheckbox],[role=menuitemradio],[role=option],[role=switch],[role=combobox],' +
    '[role=textbox],[role=searchbox],[role=slider],[role=spinbutton],' +
    '[contenteditable]:not([contenteditable=false]),[onclick]';
  const SKIP = new Set(['SCRIPT', 'STYLE', 'NOSCRIPT', 'TEMPLATE', 'HEAD', 'META', 'LINK', 'BR', 'HTML', 'BODY']);
  const clean = (s) => (s || '').replace(/\s+/g, ' ').trim();
  const clip = (s, n) => (s.length > n ? s.slice(0, n - 1) + '…' : s);
  const idOf = (el) => {
    let i = S.ids.get(el);
    if (!i) { i = S.next++; S.ids.set(el, i); }
    S.els.set(i, new WeakRef(el));
    return i;
  };
  const get = (i) => {
    const r = S.els.get(+i);
    const el = r && r.deref();
    return el && el.isConnected ? el : null;
  };
  const deepAt = (x, y) => {
    let t = document.elementFromPoint(x, y);
    while (t && t.shadowRoot) {
      const u = t.shadowRoot.elementFromPoint(x, y);
      if (!u || u === t) break;
      t = u;
    }
    return t;
  };
  const deepActive = () => {
    let a = document.activeElement;
    while (a && a.shadowRoot && a.shadowRoot.activeElement) a = a.shadowRoot.activeElement;
    return a;
  };
  const related = (a, b) => a === b || a.contains(b) || b.contains(a);
  // Screen points of the page's top-left corner (the browser's bars sit above it).
  const origin = () => [screenX + Math.max(0, outerWidth - innerWidth) / 2, screenY + Math.max(0, outerHeight - innerHeight)];
  const transparent = (c) => !c || c === 'transparent' || /rgba\(\s*0,\s*0,\s*0,\s*0\s*\)/.test(c);

  function text(el) {
    const tag = el.tagName;
    let s = el.getAttribute('aria-label') || '';
    if (!s) {
      const ids = el.getAttribute('aria-labelledby');
      if (ids) s = ids.split(/\s+/).map((i) => (document.getElementById(i) || {}).innerText || '').join(' ');
    }
    if (!s && el.labels && el.labels.length) s = el.labels[0].innerText;
    if (!s && (tag === 'INPUT' || tag === 'TEXTAREA')) s = el.placeholder || el.getAttribute('title') || el.getAttribute('name') || '';
    if (!s && tag === 'INPUT' && /^(submit|button|reset)$/i.test(el.type)) s = el.value;
    if (!s && tag !== 'INPUT' && tag !== 'SELECT' && tag !== 'TEXTAREA') s = el.innerText || el.textContent || '';
    if (!s) {
      const img = el.querySelector && el.querySelector('img[alt],[aria-label],[title]');
      if (img) s = img.getAttribute('alt') || img.getAttribute('aria-label') || img.getAttribute('title') || '';
    }
    if (!s) s = el.getAttribute('title') || el.getAttribute('data-testid') || '';
    return clip(clean(s), 90);
  }

  function kind(el) {
    const tag = el.tagName, role = (el.getAttribute('role') || '').toLowerCase(), ty = (el.type || '').toLowerCase();
    if (tag === 'INPUT') {
      if (ty === 'password') return ['securefield', true];
      if (ty === 'checkbox' || ty === 'radio') return [ty, false];
      if (/^(button|submit|reset|image)$/.test(ty)) return ['button', false];
      if (/^(range|color|file)$/.test(ty)) return [ty, false];
      return ['textfield', true];
    }
    if (tag === 'TEXTAREA') return ['textfield', true];
    if (tag === 'SELECT') return ['popup', false];
    if (el.isContentEditable) return ['textfield', true];
    if (role === 'textbox' || role === 'searchbox' || role === 'combobox') return ['textfield', true];
    if (tag === 'A' && el.hasAttribute('href')) return ['link', false];
    if (/^(link|checkbox|radio|tab|switch|option|slider)$/.test(role)) return [role, false];
    if (role.startsWith('menuitem')) return ['menuitem', false];
    return ['button', false];
  }

  function value(el, role) {
    if (role === 'securefield') return '';
    if (el.tagName === 'SELECT') return clean(el.selectedOptions && el.selectedOptions[0] ? el.selectedOptions[0].text : '');
    if (role === 'checkbox' || role === 'radio' || role === 'switch') {
      const on = el.checked === true || el.getAttribute('aria-checked') === 'true';
      return on ? 'checked' : '';
    }
    if (el.tagName === 'INPUT' || el.tagName === 'TEXTAREA') return clip(el.value || '', 200);
    if (el.isContentEditable) return clip(clean(el.innerText), 200);
    return '';
  }

  // The text of the element's own card: the biggest ancestor that holds no other control
  // with the same label. First two meaningful lines, plus a price when there is one.
  function context(el, label, same) {
    // No label of its own: the text just before it, or a small box around it.
    if (!label) {
      const prev = el.previousElementSibling;
      const t = prev ? clean(prev.innerText) : '';
      if (t && t.length <= 60) return t;
      const p = el.parentElement;
      const pt = p ? clean(p.innerText) : '';
      return pt.length > 0 && pt.length <= 80 && pt !== clean(el.innerText) ? clip(pt, 60) : '';
    }
    // A repeated label: its whole card.
    let best = null;
    for (let p = el.parentElement, i = 0; p && i < 8; p = p.parentElement, i++) {
      if (same.some((o) => o !== el && p.contains(o))) break;
      const t = clean(p.innerText);
      if (t.length > 400) break;
      if (t.length > clean(el.innerText).length + 2) best = p;
    }
    if (!best) return '';
    const raw = best.innerText || '';
    const lines = raw.split('\n').map(clean)
      .filter((l) => l && l !== label && /[A-Za-z\u0900-\u0DFF\u3040-\u9FFF]{2}/.test(l) && l.length > 2);
    const price = (clean(raw).match(/[₹$€£¥]\s?\d[\d,]*(\.\d+)?/) || [])[0];
    let s = lines.slice(0, 2).join(' · ');
    if (price && !s.includes(price)) s += (s ? ' · ' : '') + price;
    return clip(s, 80);
  }

  function visibleBox(el, r, st) {
    if (r.width < 2 || r.height < 2) return false;
    if (st.visibility === 'hidden' || st.visibility === 'collapse' || st.display === 'none') return false;
    if (parseFloat(st.opacity) === 0) return false;
    return true;
  }

  // Where to click: the centre, or another point inside when something covers the centre.
  function point(el) {
    const r = el.getBoundingClientRect();
    const pts = [[0.5, 0.5], [0.25, 0.5], [0.75, 0.5], [0.5, 0.25], [0.5, 0.75], [0.15, 0.15], [0.85, 0.85]];
    let cover = null;
    for (const [fx, fy] of pts) {
      const x = r.left + r.width * fx, y = r.top + r.height * fy;
      if (x < 0 || y < 0 || x >= innerWidth || y >= innerHeight) continue;
      const t = deepAt(x, y);
      if (t && related(el, t)) return { x, y };
      cover = cover || t;
    }
    return { cover: cover ? clip(clean(text(cover)) || cover.tagName.toLowerCase(), 60) : '' };
  }

  function snap(limit) {
    const vw = innerWidth, vh = innerHeight;
    const all = [];
    const walk = (root) => {
      for (const el of root.querySelectorAll('*')) {
        all.push(el);
        if (el.shadowRoot) walk(el.shadowRoot);
      }
    };
    walk(document);
    const picked = [];
    const pointerArea = new Set();
    for (const el of all) {
      if (SKIP.has(el.tagName)) continue;
      if (el instanceof SVGElement && el.tagName.toLowerCase() !== 'svg') continue;
      const r = el.getBoundingClientRect();
      if (r.bottom <= 0 || r.top >= vh * 1.6 || r.right <= 0 || r.left >= vw) continue;
      let real = el.matches(SEL);
      if (!real && el.hasAttribute('tabindex') && el.tabIndex >= 0 && el.getAttribute('role') !== 'presentation') real = true;
      const st = getComputedStyle(el);
      if (!visibleBox(el, r, st)) continue;
      let take = real;
      if (!take && st.cursor === 'pointer') {
        const p = el.parentElement || (el.getRootNode() && el.getRootNode().host);
        const outer = !p || getComputedStyle(p).cursor !== 'pointer';
        if (outer) { take = true; pointerArea.add(el); }
        else {
          // Inside a pointer area: a block that looks like its own button.
          const own = clean(el.innerText);
          const looks = own.length > 0 && own.length <= 24 && r.width < 320 && r.height < 90 &&
            (!transparent(st.backgroundColor) || parseFloat(st.borderTopWidth) > 0 || st.boxShadow !== 'none');
          if (looks && clean(p.innerText) !== own) take = true;
        }
      }
      if (!take) continue;
      if (st.pointerEvents === 'none' && !real) continue;
      // A wrapper with the same box and label as the control just before it adds nothing.
      const prev = picked[picked.length - 1];
      if (prev && prev.el.contains(el) && Math.abs(prev.r.width - r.width) < 2 && Math.abs(prev.r.height - r.height) < 2) {
        if (real && !prev.real) picked.pop(); else continue;
      }
      picked.push({ el, r, real });
    }
    // Hit test what is on screen now; keep what is just below the fold for look-ahead.
    const rows = [];
    for (const c of picked) {
      const inView = c.r.top >= -1 && c.r.top < vh && c.r.bottom > 0;
      if (inView && !point(c.el).x) continue;
      rows.push(c);
    }
    const labels = new Map();
    for (const c of rows) {
      c.label = text(c.el);
      const k = c.label.toLowerCase();
      if (!labels.has(k)) labels.set(k, []);
      labels.get(k).push(c.el);
    }
    const [ox, oy] = origin();
    const focus = deepActive();
    const out = [];
    for (const c of rows) {
      if (out.length >= limit) break;
      let [role, edit] = kind(c.el);
      // A block drawn as a search or input box is filled like one (clicked, then typed into).
      if (role === 'button' && !c.real && /^(search|enter|type|find)\b|\bsearch for\b/i.test(c.label) && c.label.length <= 60) {
        role = 'textfield'; edit = true;
      }
      const same = labels.get(c.label.toLowerCase());
      let name = c.label;
      if (!name || (name.length <= 24 && same.length > 1) || pointerArea.has(c.el) && name.length <= 3) {
        const ctx = context(c.el, name, same);
        if (ctx) name = name ? clip(name, 40) + ' — ' + ctx : ctx;
      }
      const id = idOf(c.el);
      const fresh = !S.seen.has(id);
      S.seen.add(id);
      const dlg = c.el.closest('[role=dialog],[role=alertdialog],dialog[open],[aria-modal=true]');
      out.push({
        id, role, name, value: value(c.el, role), edit,
        selected: c.el.getAttribute("aria-selected") === "true" || c.el.selected === true,
        focused: c.el === focus || (c.el.contains(focus) && edit),
        disabled: c.el.disabled === true || c.el.getAttribute('aria-disabled') === 'true',
        rect: [ox + c.r.left, oy + c.r.top, c.r.width, c.r.height],
        layer: dlg ? 'dialog' : null, below: c.r.top >= vh, fresh,
      });
    }
    // Headings and live messages ("Added to cart") so results can be checked.
    let extra = 0;
    for (const el of document.querySelectorAll('h1,h2,[role=heading],[role=alert],[role=status],[aria-live=assertive],[aria-live=polite]')) {
      if (extra >= 10) break;
      const r = el.getBoundingClientRect();
      if (r.bottom <= 0 || r.top >= vh || r.width < 2 || r.height < 2) continue;
      const t = clip(clean(el.innerText), 100);
      if (!t) continue;
      extra++;
      out.push({ id: idOf(el), role: 'text', name: t, value: '', edit: false, focused: false, disabled: false,
        rect: [ox + r.left, oy + r.top, r.width, r.height], layer: null, below: false, fresh: false });
    }
    const se = document.scrollingElement || document.documentElement;
    const more = se.scrollHeight > scrollY + vh + 40;
    return { title: document.title, url: location.href, rows: out, more, total: rows.length };
  }

  // What the page says from the top of the view on: paragraphs, list items and table rows.
  function prose(max) {
    const BLOCK = 'h1,h2,h3,h4,h5,h6,p,li,dt,dd,pre,blockquote,figcaption,caption';
    const OUT = 'nav,footer,script,style,noscript,template,select,textarea,button,[aria-hidden=true]';
    const seen = new Set(), lines = [];
    const whole = (s) => (s || '').replace(/\s+/g, ' ').trim();
    let size = 0;
    const tw = document.createTreeWalker(document.body || document, NodeFilter.SHOW_TEXT);
    while (tw.nextNode() && size < max) {
      const t = tw.currentNode, el = t.parentElement;
      if (!el || !t.nodeValue.trim() || el.closest(OUT)) continue;
      const row = el.closest('tr');
      const block = row && row.innerText.length <= 600 ? row : el.closest(BLOCK) || el;
      if (seen.has(block)) continue;
      seen.add(block);
      let up = block.parentElement, inside = false;
      while (up && !inside) { inside = seen.has(up); up = up.parentElement; }
      if (inside) continue;
      const r = block.getBoundingClientRect();
      if (r.bottom <= 0 || r.width < 2 || r.height < 2 || getComputedStyle(block).visibility === 'hidden') continue;
      const s = block.tagName === 'TR' ? [...block.cells].map((c) => whole(c.innerText)).join(' | ') : whole(block.innerText);
      if (!s || s === lines[lines.length - 1]) continue;
      lines.push(clip(s, 1200));
      size += Math.min(s.length, 1200) + 1;
    }
    return clip(lines.join('\n'), max);
  }

  function find(needle) {
    const n = needle.toLowerCase();
    const hits = [];
    const tw = document.createTreeWalker(document.body || document, NodeFilter.SHOW_TEXT);
    const [ox, oy] = origin();
    while (tw.nextNode() && hits.length < 20) {
      const t = tw.currentNode;
      if (!t.nodeValue || !t.nodeValue.toLowerCase().includes(n)) continue;
      const el = t.parentElement;
      if (!el) continue;
      const r = el.getBoundingClientRect();
      if (r.width < 1 || r.height < 1) continue;
      const st = getComputedStyle(el);
      if (st.visibility === 'hidden' || st.display === 'none') continue;
      hits.push({ el, r });
    }
    if (hits.length === 1) {
      hits[0].el.scrollIntoView({ block: 'center', inline: 'nearest', behavior: 'instant' });
      hits[0].r = hits[0].el.getBoundingClientRect();
    }
    return hits.map((h) => ({ id: idOf(h.el), role: 'text', name: clip(clean(h.el.innerText), 100), value: '', edit: false,
      focused: false, disabled: false, rect: [ox + h.r.left, oy + h.r.top, h.r.width, h.r.height], layer: null, below: false, fresh: false }));
  }

  return function (a) {
    switch (a.op) {
      case 'snap': {
        const page = snap(a.limit || 150);
        if (a.prose) page.text = prose(a.prose);
        return page;
      }
      case 'prose': return { text: prose(a.max || 6000) };
      case 'quiet': return { idle: performance.now() - S.mut, ready: document.readyState };
      case 'title': return { title: document.title, url: location.href };
      case 'origin': { const [x, y] = origin(); return { x, y, w: innerWidth, h: innerHeight }; }
      case 'find': return find(a.text || '');
      case 'point': {
        const el = get(a.id);
        if (!el) return { gone: true };
        const r = el.getBoundingClientRect();
        if (r.top < 0 || r.bottom > innerHeight || r.left < 0 || r.right > innerWidth) {
          el.scrollIntoView({ block: 'center', inline: 'center', behavior: 'instant' });
        }
        return point(el);
      }
      case 'focus': {
        const el = get(a.id);
        if (!el) return { gone: true };
        el.focus({ preventScroll: false });
        return { ok: deepActive() === el || el.contains(deepActive()) };
      }
      case 'selectall': {
        const el = a.id ? get(a.id) : deepActive();
        if (!el) return { gone: true };
        if (typeof el.select === 'function' && (el.tagName === 'INPUT' || el.tagName === 'TEXTAREA')) { el.select(); return { ok: true }; }
        if (el.isContentEditable) {
          const range = document.createRange();
          range.selectNodeContents(el);
          const sel = getSelection(); sel.removeAllRanges(); sel.addRange(range);
          return { ok: true };
        }
        return { ok: false };
      }
      case 'option': {
        // A native <select>: pick by visible text or value, then tell the page.
        const el = get(a.id);
        if (!el || el.tagName !== 'SELECT') return { ok: false };
        const want = clean(a.text).toLowerCase();
        const i = [...el.options].findIndex((o) => clean(o.text).toLowerCase() === want || o.value.toLowerCase() === want)
          ?? -1;
        const j = i >= 0 ? i : [...el.options].findIndex((o) => clean(o.text).toLowerCase().includes(want));
        if (j < 0) return { ok: false, options: [...el.options].slice(0, 20).map((o) => clean(o.text)) };
        el.selectedIndex = j;
        el.dispatchEvent(new Event('input', { bubbles: true }));
        el.dispatchEvent(new Event('change', { bubbles: true }));
        return { ok: true };
      }
      case 'range': {
        const el = deepActive();
        if (!el || el.disabled || el.readOnly || kind(el)[0] === 'securefield' ||
            getComputedStyle(el).webkitTextSecurity !== 'none') return null;
        const id = idOf(el);
        if (a.select && id !== a.id) return null;
        if (el.tagName === 'INPUT' || el.tagName === 'TEXTAREA') {
          if (el.selectionStart == null) return null;
          if (a.select) el.setSelectionRange(...a.select);
          return { id, text: el.value, start: el.selectionStart, end: el.selectionEnd, style: '' };
        }
        if (!el.isContentEditable) return null;
        // One unambiguous run. Never flatten a rich document to set its value.
        let node = el;
        while (node.childNodes.length === 1) node = node.firstChild;
        if (node.nodeType !== Node.TEXT_NODE || node.data !== el.innerText) return null;
        const sel = document.getSelection();
        if (!sel || sel.rangeCount !== 1) return null;
        if (a.select) sel.setBaseAndExtent(node, a.select[0], node, a.select[1]);
        const r = sel.getRangeAt(0);
        if (r.startContainer !== node || r.endContainer !== node) return null;
        const css = getComputedStyle(node.parentElement);
        const style = [css.font, css.color, css.backgroundColor, css.textDecoration, css.verticalAlign, css.letterSpacing].join('|');
        return { id, text: node.data, start: r.startOffset, end: r.endOffset, style };
      }
      case 'value': {
        const el = a.id ? get(a.id) : deepActive();
        if (!el) return { gone: true };
        return { value: el.tagName === 'INPUT' || el.tagName === 'TEXTAREA' ? el.value : clean(el.innerText) };
      }
      case 'edit': {
        const el = deepActive();
        const isEdit = !!el && (el.tagName === 'INPUT' || el.tagName === 'TEXTAREA' || el.isContentEditable);
        const secure = !!el && (kind(el)[0] === 'securefield' || getComputedStyle(el).webkitTextSecurity !== 'none');
        return { edit: isEdit, secure };
      }
      case 'at': {
        const t = deepAt(a.x, a.y);
        return { name: t ? clip(clean(text(t)), 60) : '' };
      }
    }
    return null;
  };
})();
