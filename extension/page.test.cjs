const test = require('node:test');
const assert = require('node:assert/strict');
const { readFileSync } = require('node:fs');
const { runInNewContext } = require('node:vm');

const source = readFileSync(__dirname + '/page.js', 'utf8');

test('extension page script reads controls, masks and blocks password fields, and handles select/fill/click', () => {
  let clicked = false;
  const btn = {
    tagName: 'BUTTON', type: 'button', innerText: 'Add', isConnected: true,
    getAttribute: () => null, closest: () => null,
    getBoundingClientRect: () => ({ left: 10, top: 10, width: 60, height: 24, right: 70, bottom: 34 }),
    focus() {}, click() { clicked = true; },
  };
  const city = {
    tagName: 'INPUT', type: 'text', value: '', placeholder: 'City', isConnected: true,
    getAttribute: () => null, closest: () => null,
    getBoundingClientRect: () => ({ left: 10, top: 40, width: 120, height: 24, right: 130, bottom: 64 }),
    focus() {}, dispatchEvent() {},
  };
  const pass = {
    tagName: 'INPUT', type: 'password', value: 'hunter2', placeholder: 'Password', isConnected: true,
    getAttribute: () => null, closest: () => null,
    getBoundingClientRect: () => ({ left: 10, top: 70, width: 120, height: 24, right: 130, bottom: 94 }),
    focus() {}, click() { throw new Error('password clicked'); }, dispatchEvent() {},
  };
  const size = {
    tagName: 'SELECT', selectedIndex: 0, isConnected: true,
    options: [{ text: 'Small', value: 's' }, { text: 'Large', value: 'l' }],
    get selectedOptions() { return [this.options[this.selectedIndex]]; },
    getAttribute: () => 'Size', closest: () => null,
    getBoundingClientRect: () => ({ left: 10, top: 100, width: 100, height: 24, right: 110, bottom: 124 }),
    dispatchEvent() {},
  };

  const document = {
    title: 'Shop',
    readyState: 'complete',
    activeElement: null,
    documentElement: { scrollHeight: 400, appendChild() {} },
    scrollingElement: { scrollHeight: 400 },
    querySelectorAll: () => [btn, city, pass, size],
    createElement: () => ({
      style: {}, setAttribute() {}, addEventListener() {}, appendChild() {},
    }),
  };
  const ctx = {
    document,
    location: { href: 'https://shop.example/' },
    performance: { now: () => 100 },
    innerWidth: 800,
    innerHeight: 600,
    scrollY: 0,
    Event,
    getComputedStyle: () => ({ visibility: 'visible', display: 'block', opacity: '1', webkitTextSecurity: 'none' }),
  };
  ctx.globalThis = ctx;

  runInNewContext(source, ctx);
  const run = ctx.__openfallExt;
  const snap = run({ op: 'snap', limit: 50 });
  assert.equal(snap.title, 'Shop');
  assert.equal(snap.rows.length, 4);

  const passRow = snap.rows.find((r) => r.name === 'Password');
  assert.equal(passRow.role, 'securefield');
  assert.equal(passRow.value, '');
  assert.equal(passRow.edit, false);
  assert.equal(passRow.disabled, true);
  assert.match(run({ op: 'fill', el: passRow.id, text: 'x' }).error, /Password/);
  assert.match(run({ op: 'click', el: passRow.id }).error, /Password/);
  assert.equal(pass.value, 'hunter2');

  const btnRow = snap.rows.find((r) => r.name === 'Add');
  assert.equal(run({ op: 'click', el: btnRow.id }).ok, true);
  assert.equal(clicked, true);

  const cityRow = snap.rows.find((r) => r.name === 'City');
  assert.equal(run({ op: 'fill', el: cityRow.id, text: 'Pune' }).ok, true);
  assert.equal(city.value, 'Pune');

  const sizeRow = snap.rows.find((r) => r.role === 'popup');
  assert.equal(run({ op: 'choose', el: sizeRow.id, text: 'Large' }).ok, true);
  assert.equal(size.selectedIndex, 1);
});

test('navigation during injection cannot send keys to a different page', () => {
  let keys = 0;
  const ctx = {
    location: { href: 'https://shop.example/other' }, performance,
    document: { activeElement: { tagName: 'BUTTON', getAttribute() {}, dispatchEvent() { keys++; } } },
    KeyboardEvent: class {},
  };
  runInNewContext(source, ctx);
  const result = ctx.__openfallExt({ op: 'key', keys: 'Enter', at: 'https://shop.example/item' });
  assert.equal(keys, 0);
  assert.ok(result.error);
});

test('take back revokes close permission', async () => {
  const removed = [];
  const listener = { addListener() {} };
  const ctx = { URL, chrome: {
    tabs: { onRemoved: listener, create: async () => ({ id: 42 }), remove: id => removed.push(id) },
    permissions: { contains: async () => true }, runtime: { onMessage: listener },
    storage: { local: { get: async () => ({}) } },
  }};
  runInNewContext(readFileSync(__dirname + '/background.js', 'utf8'), ctx);
  await ctx.handleCommand({ v: 1, id: 1, op: 'open_tab', url: 'https://shop.example/' });
  await ctx.takeBack();
  await ctx.handleCommand({ v: 1, id: 2, op: 'close_tab', tab: 42 });
  assert.deepEqual(removed, []);
});

test('masked editable text stays out of labels and search results', () => {
  const el = {
    tagName: 'DIV', isContentEditable: true, innerText: 'hidden sample',
    getAttribute: () => null, getBoundingClientRect: () => ({ width: 90, height: 24 }),
  };
  const ctx = { performance, getComputedStyle: () => ({ webkitTextSecurity: 'disc' }),
    location: { href: 'https://shop.example/' }, document: {
      querySelectorAll: () => [el],
      createTreeWalker: () => ({ currentNode: { parentElement: el, nodeValue: el.innerText },
        nextNode() { return !this.done && (this.done = true); } }),
    } };
  runInNewContext(source, ctx);
  const run = ctx.__openfallExt;
  assert.ok(!JSON.stringify(run({ op: 'snap' })).includes(el.innerText));
  assert.equal(run({ op: 'find', text: 'sample' }).length, 0);
});

test('discard a screenshot if the visible tab changed during capture', async () => {
  const replies = [];
  let active = true;
  const listener = { addListener() {} };
  const ctx = { URL, chrome: {
    tabs: {
      onRemoved: listener, create: async () => ({ id: 42 }),
      get: async () => ({ id: 42, windowId: 7, active, url: 'https://shop.example/' }),
      captureVisibleTab: async () => { active = false; return 'data:image/jpeg;base64,other'; },
    },
    permissions: { contains: async () => true }, runtime: { onMessage: listener },
    storage: { local: { get: async () => ({}) } },
  }};
  runInNewContext(readFileSync(__dirname + '/background.js', 'utf8'), ctx);
  ctx.sendHost = msg => replies.push(msg);
  await ctx.handleCommand({ v: 1, id: 1, op: 'open_tab', url: 'https://shop.example/' });
  await ctx.handleCommand({ v: 1, id: 2, op: 'screenshot', tab: 42 });
  assert.ok(replies.at(-1).error);
  assert.equal(replies.at(-1).data, undefined);
});
