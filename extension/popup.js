const api = globalThis.browser || globalThis.chrome;
const $ = (id) => document.getElementById(id);

async function refresh() {
  const s = await api.runtime.sendMessage({ internal: 'status' });
  $('status').textContent = s.state === 'connected'
    ? (s.activeTabId ? 'Connected · using one tab' : 'Connected · idle')
    : (s.state === 'unpaired' ? 'Not paired' : 'Disconnected');
  $('ext-id').textContent = 'Extension ID: ' + (s.extId || '');
  $('take-back-btn').hidden = !s.activeTabId;
}

$('pair-btn').addEventListener('click', async () => {
  const code = $('code').value.trim();
  if (!code) return;
  await api.runtime.sendMessage({ internal: 'pair', code });
  $('code').value = '';
  setTimeout(refresh, 250);
});

$('take-back-btn').addEventListener('click', async () => {
  await api.runtime.sendMessage({ internal: 'take_back' });
  refresh();
});

$('grant-btn').addEventListener('click', async () => {
  const [tab] = await api.tabs.query({ active: true, currentWindow: true });
  if (!tab || !tab.url || !/^https?:\/\//i.test(tab.url)) return;
  const origin = new URL(tab.url).origin + '/*';
  await api.permissions.request({ origins: [origin] });
  refresh();
});

refresh();
