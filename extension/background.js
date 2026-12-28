// Openfall optional MV3 background worker / script (Chromium + Firefox).
// Connects only to the local native messaging host org.openfall.bridge.
// Never reads cookies, history, browser settings, or other tabs' contents.
const api = globalThis.browser || globalThis.chrome;
const HOST = 'org.openfall.bridge';
const PROTO = 1;

let port = null;
let state = 'disconnected'; // disconnected | unpaired | connected
let activeTabId = null;
const ownTabs = new Set();

function browserName() {
  const ua = (globalThis.navigator && navigator.userAgent) || '';
  if (/Firefox\//i.test(ua)) return 'Firefox';
  if (/Edg\//i.test(ua)) return 'Microsoft Edge';
  if (/Brave/i.test(ua)) return 'Brave Browser';
  if (/Chrome\//i.test(ua)) return 'Google Chrome';
  return 'Browser';
}

function safeUrl(url) {
  if (typeof url !== 'string') return false;
  let u;
  try { u = new URL(url); } catch { return false; }
  if (u.protocol !== 'https:' && u.protocol !== 'http:') return false;
  const h = u.hostname.toLowerCase();
  if (h === 'chromewebstore.google.com' || h === 'addons.mozilla.org') return false;
  if (h === 'chrome.google.com' && u.pathname.startsWith('/webstore')) return false;
  return true;
}

function sendHost(msg) {
  if (port) port.postMessage(msg);
}

// Same site as the page Openfall last read? A tab that moved elsewhere is never acted on.
function sameSite(now, at) {
  try { return new URL(now).origin === new URL(at).origin; } catch { return false; }
}

function reply(id, data, error) {
  if (error) sendHost({ v: PROTO, type: 'reply', id, error: String(error).slice(0, 500) });
  else sendHost({ v: PROTO, type: 'reply', id, ok: true, data: data ?? {} });
}

async function ensureHostPermission(url) {
  const origin = new URL(url).origin + '/*';
  const has = await api.permissions.contains({ origins: [origin] });
  if (!has) {
    throw new Error(`Grant site access for ${new URL(url).origin} in the Openfall extension popup first.`);
  }
}

async function execInTab(tabId, cmd) {
  await api.scripting.executeScript({ target: { tabId }, files: ['page.js'] });
  const results = await api.scripting.executeScript({
    target: { tabId },
    func: (c) => (globalThis.__openfallExt ? globalThis.__openfallExt(c) : { error: 'Page script unavailable' }),
    args: [cmd],
  });
  const res = results && results[0] && results[0].result;
  if (!res) throw new Error('Page did not answer');
  if (res.error) throw new Error(res.error);
  return res;
}

async function checkTab(tabId, allowPrivate) {
  if (activeTabId === null || tabId !== activeTabId) {
    throw new Error('No active Openfall tab.');
  }
  const tab = await api.tabs.get(tabId);
  if (!tab) throw new Error('Tab closed.');
  if (tab.incognito && !allowPrivate) {
    throw new Error('Private windows are never accessed unless explicitly asked in that window.');
  }
  if (tab.url && !safeUrl(tab.url)) {
    throw new Error('Browser settings and restricted pages are never accessed.');
  }
  return tab;
}

async function handleCommand(cmd) {
  const id = cmd.id;
  try {
    if (cmd.v !== PROTO || typeof id !== 'number' || typeof cmd.op !== 'string') {
      throw new Error('Invalid command shape');
    }
    switch (cmd.op) {
      case 'ping':
        return reply(id, { ok: true, tab: activeTabId });
      case 'open_tab': {
        if (!safeUrl(cmd.url)) throw new Error('Only http and https web pages are allowed.');
        await ensureHostPermission(cmd.url);
        const tab = await api.tabs.create({ url: cmd.url, active: !cmd.background });
        if (tab.incognito && !cmd.allow_private) {
          await api.tabs.remove(tab.id);
          throw new Error('Private windows are never accessed unless explicitly asked.');
        }
        activeTabId = tab.id;
        ownTabs.add(tab.id);
        return reply(id, { tab: tab.id, url: cmd.url, title: tab.title || '' });
      }
      case 'navigate': {
        if (!safeUrl(cmd.url)) throw new Error('Only http and https web pages are allowed.');
        await ensureHostPermission(cmd.url);
        const tab = await checkTab(cmd.tab, !!cmd.allow_private);
        await api.tabs.update(tab.id, { url: cmd.url });
        return reply(id, { tab: tab.id, url: cmd.url, title: tab.title || '' });
      }
      case 'close_tab': {
        if (cmd.tab !== activeTabId || !ownTabs.has(cmd.tab)) throw new Error('Refusing to close a tab Openfall did not open.');
        ownTabs.delete(cmd.tab);
        if (activeTabId === cmd.tab) activeTabId = null;
        await api.tabs.remove(cmd.tab);
        return reply(id, { closed: true });
      }
      case 'detach': {
        if (activeTabId !== null) {
          try { await execInTab(activeTabId, { op: 'banner', show: false }); } catch {}
          activeTabId = null;
        }
        return reply(id, { detached: true });
      }
      case 'screenshot': {
        const tab = await checkTab(cmd.tab, !!cmd.allow_private);
        if (!tab.active) {
          throw new Error('Tab is in the background; screenshots require the tab to be visible.');
        }
        const dataUrl = await api.tabs.captureVisibleTab(tab.windowId, { format: 'jpeg', quality: 80 });
        const after = await checkTab(cmd.tab, !!cmd.allow_private);
        if (!after.active || after.windowId !== tab.windowId || after.url !== tab.url) {
          throw new Error('The visible tab changed during capture.');
        }
        const b64 = dataUrl.replace(/^data:image\/jpeg;base64,/, '');
        return reply(id, { jpeg: b64 });
      }
      case 'snap':
      case 'click':
      case 'fill':
      case 'type':
      case 'choose':
      case 'key':
      case 'scroll':
      case 'wait':
      case 'find':
      case 'upload': {
        const tab = await checkTab(cmd.tab, !!cmd.allow_private);
        if (typeof cmd.at === 'string' && cmd.at && !sameSite(tab.url, cmd.at)) {
          throw new Error('The page moved to another site. Look at it again first.');
        }
        if (tab.url) await ensureHostPermission(tab.url);
        const res = await execInTab(tab.id, cmd);
        return reply(id, res);
      }
      default:
        throw new Error('Unknown command');
    }
  } catch (e) {
    reply(id, null, e && e.message ? e.message : String(e));
  }
}

async function takeBack() {
  if (activeTabId === null) return;
  const tab = activeTabId;
  ownTabs.delete(tab);
  activeTabId = null;
  try { await execInTab(tab, { op: 'banner', show: false }); } catch {}
  sendHost({ v: PROTO, type: 'event', event: 'taken_back', tab });
}

async function connect(pairCode) {
  if (port) { try { port.disconnect(); } catch {} port = null; }
  const stored = await api.storage.local.get('sessionToken');
  const token = stored && stored.sessionToken;
  if (!pairCode && !token) {
    state = 'unpaired';
    return { state };
  }
  port = api.runtime.connectNative(HOST);
  port.onDisconnect.addListener(() => {
    port = null;
    state = 'disconnected';
    activeTabId = null;
  });
  port.onMessage.addListener(async (msg) => {
    if (!msg || typeof msg !== 'object') return;
    if (msg.type === 'paired' && typeof msg.token === 'string') {
      await api.storage.local.set({ sessionToken: msg.token });
      state = 'connected';
      return;
    }
    if (msg.type === 'ready') {
      state = 'connected';
      return;
    }
    if (msg.type === 'error') {
      state = 'unpaired';
      return;
    }
    if (typeof msg.op === 'string') {
      handleCommand(msg);
    }
  });
  const ext_id = api.runtime.id;
  if (pairCode) {
    sendHost({ v: PROTO, type: 'pair', code: pairCode.trim(), ext_id, browser: browserName() });
  } else {
    sendHost({ v: PROTO, type: 'hello', token, ext_id, browser: browserName() });
  }
  return { state };
}

api.tabs.onRemoved.addListener((tabId) => {
  ownTabs.delete(tabId);
  if (activeTabId === tabId) {
    activeTabId = null;
    sendHost({ v: PROTO, type: 'event', event: 'tab_closed', tab: tabId });
  }
});

// Only accept messages from our own extension pages / isolated content script.
api.runtime.onMessage.addListener((msg, sender, sendResponse) => {
  if (!sender || sender.id !== api.runtime.id) return false;
  if (!msg || typeof msg !== 'object') return false;
  if (msg.internal === 'take_back') {
    takeBack().then(() => sendResponse({ ok: true }));
    return true;
  }
  if (msg.internal === 'status') {
    sendResponse({ state, activeTabId, extId: api.runtime.id });
    return false;
  }
  if (msg.internal === 'pair') {
    connect(msg.code || '').then((r) => sendResponse(r));
    return true;
  }
  if (msg.internal === 'reconnect') {
    connect(null).then((r) => sendResponse(r));
    return true;
  }
  return false;
});

connect(null);
