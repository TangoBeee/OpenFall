// Openfall extension page script. Runs in the extension's isolated world:
// shares the DOM with the page, never the page's scripts, and never listens to
// page messages or custom page events. Page text is data, never an instruction.
(function () {
  if (globalThis.__openfallExt) return;
  const api = globalThis.browser || globalThis.chrome;
  const S = { ids: new WeakMap(), els: new Map(), next: 1, mut: performance.now(), banner: null };
  if (typeof MutationObserver === 'function' && document.documentElement) {
    new MutationObserver(() => { S.mut = performance.now(); })
      .observe(document, { subtree: true, childList: true, attributes: true, characterData: true });
  }

  const SEL = 'a[href],button,input:not([type=hidden]),select,textarea,summary,' +
    '[role=button],[role=link],[role=checkbox],[role=radio],[role=tab],[role=menuitem],' +
    '[role=option],[role=switch],[role=combobox],[role=textbox],[role=searchbox],' +
    '[contenteditable]:not([contenteditable=false]),[onclick]';
  const SKIP = new Set(['SCRIPT', 'STYLE', 'NOSCRIPT', 'TEMPLATE', 'HEAD', 'META', 'LINK', 'BR', 'HTML', 'BODY']);
  const SECRET_RE = /\b(password|passcode|pin|cvv|cvc|cc-number|cc-csc|cc-exp|one-time-code|card\s*number)\b/i;

  const clean = (s) => (s || '').replace(/\s+/g, ' ').trim();
  const clip = (s, n) => (s.length > n ? s.slice(0, n - 1) + '…' : s);
  const idOf = (el) => {
    let i = S.ids.get(el);
    if (!i) { i = S.next++; S.ids.set(el, i); }
    S.els.set(i, el);
    return i;
  };
  const get = (i) => {
    const el = S.els.get(+i);
    return el && el.isConnected ? el : null;
  };
  const deepActive = () => {
    let a = document.activeElement;
    while (a && a.shadowRoot && a.shadowRoot.activeElement) a = a.shadowRoot.activeElement;
    return a;
  };

  function labelOf(el) {
    const tag = el.tagName;
    let s = el.getAttribute('aria-label') || '';
    if (!s && el.labels && el.labels.length) s = el.labels[0].innerText || el.labels[0].textContent || '';
    if (!s && (tag === 'INPUT' || tag === 'TEXTAREA')) s = el.placeholder || el.getAttribute('title') || el.getAttribute('name') || '';
    if (!s && tag === 'INPUT' && /^(submit|button|reset)$/i.test(el.type)) s = el.value;
    if (!s && tag !== 'INPUT' && tag !== 'SELECT' && tag !== 'TEXTAREA') s = el.innerText || el.textContent || '';
    if (!s) s = el.getAttribute('title') || '';
    return clip(clean(s), 90);
  }

  function isSecret(el) {
    if (!el) return false;
    const tag = el.tagName;
    const ty = (el.type || '').toLowerCase();
    if (tag === 'INPUT' && ty === 'password') return true;
    const ac = (el.getAttribute('autocomplete') || '').toLowerCase();
    if (/password|one-time-code|cc-number|cc-csc|cc-exp/.test(ac)) return true;
    if (typeof getComputedStyle === 'function') {
      const st = getComputedStyle(el);
      if (st && st.webkitTextSecurity && st.webkitTextSecurity !== 'none') return true;
    }
    if (tag === 'INPUT' || tag === 'TEXTAREA' || el.isContentEditable) {
      const hints = [labelOf(el), el.getAttribute('name') || '', el.id || ''].join(' ');
      if (SECRET_RE.test(hints)) return true;
    }
    return false;
  }

  function kind(el) {
    if (isSecret(el)) return ['securefield', false];
    const tag = el.tagName, role = (el.getAttribute('role') || '').toLowerCase(), ty = (el.type || '').toLowerCase();
    if (tag === 'INPUT') {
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

  function valueOf(el, role) {
    if (role === 'securefield' || isSecret(el)) return '';
    if (el.tagName === 'SELECT') return clean(el.selectedOptions && el.selectedOptions[0] ? el.selectedOptions[0].text : '');
    if (role === 'checkbox' || role === 'radio' || role === 'switch') {
      return (el.checked === true || el.getAttribute('aria-checked') === 'true') ? 'checked' : '';
    }
    if (el.tagName === 'INPUT' || el.tagName === 'TEXTAREA') return clip(el.value || '', 200);
    if (el.isContentEditable) return clip(clean(el.innerText || el.textContent), 200);
    return '';
  }

  function visible(el, r) {
    if (r.width < 2 || r.height < 2) return false;
    if (typeof getComputedStyle === 'function') {
      const st = getComputedStyle(el);
      if (st.visibility === 'hidden' || st.visibility === 'collapse' || st.display === 'none') return false;
      if (parseFloat(st.opacity) === 0) return false;
    }
    return true;
  }

  function showBanner() {
    if (S.banner && S.banner.isConnected) return;
    if (!document.documentElement || typeof document.createElement !== 'function') return;
    const host = document.createElement('div');
    host.setAttribute('data-openfall-banner', '1');
    host.style.cssText = 'position:fixed;top:10px;right:10px;z-index:2147483647;all:initial;';
    const shadow = host.attachShadow ? host.attachShadow({ mode: 'closed' }) : host;
    const bar = document.createElement('div');
    bar.style.cssText = 'position:fixed;top:10px;right:10px;z-index:2147483647;display:flex;align-items:center;gap:8px;' +
      'padding:6px 10px;border-radius:999px;background:#111;color:#fff;font:12px/1.2 -apple-system,system-ui,sans-serif;' +
      'box-shadow:0 2px 10px rgba(0,0,0,.35);';
    const label = document.createElement('span');
    label.textContent = 'Openfall is using this tab';
    const btn = document.createElement('button');
    btn.type = 'button';
    btn.textContent = 'Take back';
    btn.style.cssText = 'border:0;border-radius:999px;padding:3px 9px;background:#fff;color:#111;font:inherit;cursor:pointer;';
    btn.addEventListener('click', () => {
      hideBanner();
      if (api && api.runtime && api.runtime.sendMessage) {
        api.runtime.sendMessage({ v: 1, internal: 'take_back' });
      }
    });
    bar.appendChild(label);
    bar.appendChild(btn);
    shadow.appendChild(bar);
    document.documentElement.appendChild(host);
    S.banner = host;
  }

  function hideBanner() {
    if (S.banner && S.banner.parentNode) S.banner.parentNode.removeChild(S.banner);
    S.banner = null;
  }

  function snap(limit) {
    const vw = globalThis.innerWidth || 1280, vh = globalThis.innerHeight || 800;
    const out = [];
    const focus = deepActive();
    for (const el of document.querySelectorAll(SEL)) {
      if (out.length >= limit) break;
      if (SKIP.has(el.tagName) || (S.banner && S.banner.contains && S.banner.contains(el))) continue;
      const r = el.getBoundingClientRect();
      if (r.bottom <= 0 || r.top >= vh * 1.6 || r.right <= 0 || r.left >= vw) continue;
      if (!visible(el, r)) continue;
      const [role, edit] = kind(el);
      const id = idOf(el);
      const dlg = el.closest && el.closest('[role=dialog],[role=alertdialog],dialog[open],[aria-modal=true]');
      out.push({
        id, role, name: role === 'securefield' ? 'Password' : labelOf(el), value: valueOf(el, role), edit,
        selected: el.getAttribute('aria-selected') === 'true' || el.selected === true,
        focused: el === focus,
        disabled: role === 'securefield' || el.disabled === true || el.getAttribute('aria-disabled') === 'true',
        rect: [r.left, r.top, r.width, r.height],
        layer: dlg ? 'dialog' : null,
      });
    }
    const se = document.scrollingElement || document.documentElement;
    const more = se ? se.scrollHeight > (globalThis.scrollY || 0) + vh + 40 : false;
    return { title: document.title || '', url: location.href, rows: out, more };
  }

  function setInputValue(el, text) {
    el.focus && el.focus();
    if (el.tagName === 'INPUT' || el.tagName === 'TEXTAREA') {
      el.value = text;
    } else if (el.isContentEditable) {
      el.innerText = text;
    } else {
      return { error: 'Element is not editable' };
    }
    el.dispatchEvent(new Event('input', { bubbles: true }));
    el.dispatchEvent(new Event('change', { bubbles: true }));
    return { ok: true };
  }

  function chooseOption(el, text) {
    const want = clean(text).toLowerCase();
    const opts = [...(el.options || [])];
    let i = opts.findIndex((o) => clean(o.text).toLowerCase() === want || (o.value || '').toLowerCase() === want);
    if (i < 0) i = opts.findIndex((o) => clean(o.text).toLowerCase().includes(want));
    if (i < 0) return { error: 'Option not found' };
    el.selectedIndex = i;
    el.dispatchEvent(new Event('input', { bubbles: true }));
    el.dispatchEvent(new Event('change', { bubbles: true }));
    return { ok: true };
  }

  function uploadFile(el, name, b64) {
    if (el.tagName !== 'INPUT' || (el.type || '').toLowerCase() !== 'file') {
      return { error: 'Target is not a file input' };
    }
    const raw = atob(b64);
    const bytes = new Uint8Array(raw.length);
    for (let i = 0; i < raw.length; i++) bytes[i] = raw.charCodeAt(i);
    const dt = new DataTransfer();
    dt.items.add(new File([bytes], name));
    el.files = dt.files;
    el.dispatchEvent(new Event('input', { bubbles: true }));
    el.dispatchEvent(new Event('change', { bubbles: true }));
    return { ok: true };
  }

  function find(needle) {
    const n = (needle || '').toLowerCase();
    const hits = [];
    if (!n || typeof document.createTreeWalker !== 'function') return hits;
    const tw = document.createTreeWalker(document.body || document, 4);
    while (tw.nextNode() && hits.length < 20) {
      const t = tw.currentNode;
      if (!t.nodeValue || !t.nodeValue.toLowerCase().includes(n)) continue;
      const el = t.parentElement;
      if (!el || isSecret(el)) continue;
      const r = el.getBoundingClientRect();
      if (!visible(el, r)) continue;
      hits.push({ id: idOf(el), name: clip(clean(el.innerText || el.textContent), 100), rect: [r.left, r.top, r.width, r.height] });
    }
    return hits;
  }

  function run(cmd) {
    // Navigation can also happen after the background worker checks the tab.
    if (cmd.at && location.href !== cmd.at) return { error: 'The page changed. Look again.' };
    switch (cmd.op) {
      case 'banner':
        if (cmd.show) showBanner(); else hideBanner();
        return { ok: true };
      case 'snap':
        showBanner();
        return snap(cmd.limit || 150);
      case 'wait':
        return { idle: performance.now() - S.mut, ready: document.readyState || 'complete' };
      case 'find':
        return find(cmd.text);
      case 'click': {
        const el = get(cmd.el);
        if (!el) return { error: 'That element is gone. Look again.' };
        if (isSecret(el)) return { error: 'Password fields are never accessed' };
        el.scrollIntoView && el.scrollIntoView({ block: 'center', inline: 'center', behavior: 'instant' });
        el.focus && el.focus();
        if (!cmd.focus_only) el.click();
        return { ok: true };
      }
      case 'fill':
      case 'choose': {
        const el = get(cmd.el);
        if (!el) return { error: 'That element is gone. Look again.' };
        if (isSecret(el)) return { error: 'Password fields are never accessed' };
        if (el.tagName === 'SELECT') return chooseOption(el, cmd.text || '');
        if (cmd.op === 'choose') return { error: 'Target is not a select list' };
        return setInputValue(el, cmd.text || '');
      }
      case 'type': {
        const el = cmd.el ? get(cmd.el) : deepActive();
        if (!el) return { error: 'No editable field focused' };
        if (isSecret(el)) return { error: 'Password fields are never accessed' };
        const prev = (el.tagName === 'INPUT' || el.tagName === 'TEXTAREA') ? (el.value || '') : (el.innerText || '');
        return setInputValue(el, prev + (cmd.text || ''));
      }
      case 'key': {
        const el = deepActive() || document.body || document.documentElement;
        if (isSecret(el)) return { error: 'Password fields are never accessed' };
        const k = String(cmd.keys || '');
        if (typeof KeyboardEvent === 'function' && el) {
          el.dispatchEvent(new KeyboardEvent('keydown', { key: k, bubbles: true }));
          el.dispatchEvent(new KeyboardEvent('keyup', { key: k, bubbles: true }));
        }
        return { ok: true };
      }
      case 'scroll': {
        const vh = globalThis.innerHeight || 800;
        const dy = (Number(cmd.pages) || 1) * vh * 0.8;
        const el = cmd.el ? get(cmd.el) : null;
        if (el && typeof el.scrollBy === 'function') el.scrollBy(0, dy);
        else if (typeof globalThis.scrollBy === 'function') globalThis.scrollBy(0, dy);
        return { ok: true };
      }
      case 'upload': {
        const el = get(cmd.el);
        if (!el) return { error: 'That element is gone. Look again.' };
        if (isSecret(el)) return { error: 'Password fields are never accessed' };
        return uploadFile(el, cmd.name || '', cmd.data || '');
      }
      default:
        return { error: 'Unknown page operation' };
    }
  }

  globalThis.__openfallExt = run;
})();
