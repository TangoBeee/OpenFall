// Everything that moves on this page. The eight jobs are small films made of page elements: each is a plain
// function of time, so it can be played, stopped and dragged both ways.
(() => {
  'use strict';
  const $ = (s, r = document) => r.querySelector(s), $$ = (s, r = document) => [...r.querySelectorAll(s)];
  const still = matchMedia('(prefers-reduced-motion: reduce)').matches;
  const NS = 'http://www.w3.org/2000/svg';
  const clamp = (v, a = 0, b = 1) => Math.min(b, Math.max(a, v));
  const ease = p => p < .5 ? 4 * p * p * p : 1 - (-2 * p + 2) ** 3 / 2;
  const make = (tag, cls, text) => { const e = document.createElement(tag); if (cls) e.className = cls; if (text != null) e.textContent = text; return e; };

  /* The links: set in links.js, and nowhere else. */
  const links = window.OPENFALL_LINKS || {}, ok = u => typeof u === 'string' && u.startsWith('https://'), given = ['windows', 'mac', 'linux', 'source'].filter(k => ok(links[k]));
  if (given.length) {
    $('.buttons').hidden = false; for (const k of given) { const a = $(`[data-${k}]`); a.href = links[k]; a.hidden = false; }
    if (given.some(k => k !== 'source')) { $('[data-title]').textContent = 'Get Openfall.'; $('[data-text]').textContent = 'An early version, free and open source.'; $('[data-get]').textContent = 'Download'; $('[data-note]').hidden = false; $('[data-note] a').onclick = () => { $('#first').open = true; }; }
  }

  /* The paintings are wet: they drift a little, give way to the mouse, and run into the next one. */
  const seenNow = (el, fn, o) => new IntersectionObserver(es => es.forEach(e => fn(e.isIntersecting, e)), o).observe(el);
  function paint(canvas, first, live = () => true) {
    const none = { to() {} }, gl = !still && canvas.getContext('webgl', { alpha: false, antialias: false, powerPreference: 'low-power' }); if (!gl) return none;
    const part = (type, text) => { const x = gl.createShader(type); gl.shaderSource(x, text); gl.compileShader(x); return x; };
    const prog = gl.createProgram();
    gl.attachShader(prog, part(gl.VERTEX_SHADER, 'attribute vec2 v;void main(){gl_Position=vec4(v,0.,1.);}'));
    gl.attachShader(prog, part(gl.FRAGMENT_SHADER, `precision highp float;uniform sampler2D a,b;uniform float m,t;uniform vec2 r;uniform vec4 p[12];
      float h(vec2 q){return fract(sin(dot(q,vec2(127.1,311.7)))*43758.5453);}
      float n(vec2 q){vec2 i=floor(q),f=fract(q);f=f*f*(3.-2.*f);return mix(mix(h(i),h(i+vec2(1,0)),f.x),mix(h(i+vec2(0,1)),h(i+vec2(1,1)),f.x),f.y);}
      vec2 cover(vec2 u,float s){vec2 c=s>1.6?vec2(1.,1.6/s):vec2(s/1.6,1.);return 1.-abs(1.-abs((u-.5)*c*.93+.5));}
      void main(){vec2 q=gl_FragCoord.xy/r;q.y=1.-q.y;float s=r.x/r.y;vec2 k=vec2(s,1.),w=vec2(n(q*k*2.6+t*.07),n(q*k*2.6+7.-t*.06))-.5,u=q+w*.045;
      for(int i=0;i<12;i++){vec2 d=(q-p[i].xy)*k;u-=p[i].zw*exp(-dot(d,d)*46.);}
      float g=n(q*k*3.+3.)*.55+n(q*k*9.)*.25+q.x*.2,e=smoothstep(g-.07,g+.07,m*1.16-.08);vec2 f=w*m*(1.-m)*.9;
      gl_FragColor=vec4(mix(texture2D(a,cover(u+f,s)).rgb,texture2D(b,cover(u-f,s)).rgb,e),1.);}`));
    gl.linkProgram(prog); if (!gl.getProgramParameter(prog, gl.LINK_STATUS)) return none; gl.useProgram(prog);
    gl.bindBuffer(gl.ARRAY_BUFFER, gl.createBuffer()); gl.bufferData(gl.ARRAY_BUFFER, new Float32Array([-1, -1, 3, -1, -1, 3]), gl.STATIC_DRAW); const v = gl.getAttribLocation(prog, 'v'); gl.enableVertexAttribArray(v); gl.vertexAttribPointer(v, 2, gl.FLOAT, false, 0, 0);
    const at = Object.fromEntries(['a', 'b', 'm', 't', 'r', 'p'].map(x => [x, gl.getUniformLocation(prog, x)])), made = {}, box = canvas.parentNode, trail = [], buf = new Float32Array(48);
    const load = name => made[name] ||= new Promise((yes, no) => { const img = new Image(); img.onerror = no; const up = img => { const x = gl.createTexture(); gl.bindTexture(gl.TEXTURE_2D, x); gl.texImage2D(gl.TEXTURE_2D, 0, gl.RGB, gl.RGB, gl.UNSIGNED_BYTE, img); for (const [k, val] of [[gl.TEXTURE_MIN_FILTER, gl.LINEAR], [gl.TEXTURE_WRAP_S, gl.CLAMP_TO_EDGE], [gl.TEXTURE_WRAP_T, gl.CLAMP_TO_EDGE]]) gl.texParameteri(gl.TEXTURE_2D, k, val); yes(x); }; img.onload = () => { if (window.createImageBitmap) createImageBitmap(img).then(up, () => up(img)); else up(img); }; img.src = `art/${name}.webp`; });
    let from = null, next = null, mix = 0, clock = 0, before = 0, near = false, wish = first, last = null, asked = 0, shown = false;
    const size = () => { const d = Math.min(1.5, devicePixelRatio || 1); canvas.width = Math.max(1, canvas.clientWidth * d); canvas.height = Math.max(1, canvas.clientHeight * d); gl.viewport(0, 0, canvas.width, canvas.height); if (shown) { cancelAnimationFrame(asked); frame(before || performance.now()); } };   // drawn again at once: a new size wipes it
    new ResizeObserver(size).observe(canvas);
    box.addEventListener('pointermove', e => { const r = canvas.getBoundingClientRect(), x = (e.clientX - r.left) / r.width, y = (e.clientY - r.top) / r.height; if (last) { const lim = z => clamp(z, -.09, .09); trail.unshift([x, y, lim((x - last[0]) * 1.5), lim((y - last[1]) * 1.5), clock]); trail.length = Math.min(12, trail.length); } last = [x, y]; });
    box.addEventListener('pointerleave', () => { last = null; });
    const frame = now => {
      asked = 0; if (!near || !from) { before = 0; return; } const d = before ? Math.min(.05, (now - before) / 1000) : 0; before = now; clock += d;
      if (next) { mix = Math.min(1, mix + d / .9); if (mix >= 1) { from = next; next = null; mix = 0; } }
      buf.fill(0); trail.forEach((p, i) => { const g = Math.exp(-(clock - p[4]) * 1.5); buf.set([p[0], p[1], p[2] * g, p[3] * g], i * 4); });
      gl.activeTexture(gl.TEXTURE0); gl.bindTexture(gl.TEXTURE_2D, from); gl.activeTexture(gl.TEXTURE1); gl.bindTexture(gl.TEXTURE_2D, next || from);
      gl.uniform1i(at.a, 0); gl.uniform1i(at.b, 1); gl.uniform1f(at.m, ease(mix)); gl.uniform1f(at.t, clock); gl.uniform2f(at.r, canvas.width, canvas.height); gl.uniform4fv(at.p, buf);
      gl.drawArrays(gl.TRIANGLES, 0, 3);
      if (!shown) { const px = new Uint8Array(4); gl.readPixels(canvas.width >> 1, canvas.height >> 1, 1, 1, gl.RGBA, gl.UNSIGNED_BYTE, px); if (px[0] + px[1] + px[2] < 24) { canvas.remove(); from = null; near = false; return; } shown = true; canvas.classList.add('live'); }
      go();
    };
    const go = () => { asked ||= requestAnimationFrame(frame); };
    const to = name => { wish = name; load(name).then(x => { if (wish !== name) return; if (!from) from = x; else if (from !== x || next) { if (next) from = next; next = x; mix = 0; } go(); }, () => {}); };
    canvas.addEventListener('webglcontextlost', () => { canvas.remove(); from = null; });
    seenNow(canvas, on => { near = on; if (on) { if (!from) to(wish); go(); } });
    return { to };
  }

  /* The films */
  const wall = paint($('.stage .paint'), 'sky'), stage = $('.stage'), world = $('.world'), cursor = $('.cursor'), ring = $('.ring'), island = $('.stage .island'), word = $('.word', island), reply = $('.stage .reply');
  const ruler = make('span'); ruler.style.cssText = 'position:absolute;visibility:hidden;white-space:nowrap;font:500 14px/1 -apple-system,BlinkMacSystemFont,"Segoe UI",system-ui,sans-serif'; stage.append(ruler);
  /** Where something stands in the 1280 by 760 world, whatever is zoomed at the moment. */
  const place = el => {
    if (Array.isArray(el)) return { x: el[0], y: el[1], w: 0, h: 0 };
    if (el.ownerSVGElement || el instanceof SVGElement) { const s = world.getBoundingClientRect(), r = el.getBoundingClientRect(), k = s.width / 1280; return { x: (r.left - s.left) / k, y: (r.top - s.top) / k, w: r.width / k, h: r.height / k }; }
    let x = 0, y = 0; for (let e = el; e && e !== world; e = e.offsetParent) { x += e.offsetLeft; y += e.offsetTop; }
    return { x, y, w: el.offsetWidth, h: el.offsetHeight };
  };

  function film(name, wall, build) {
    const root = $(`[data-scene=${name}]`), q = s => $(s, root), all = s => $$(s, root);
    const f = { name, wall, root, run: [], moves: [], says: [], steps: [], looks: [], asks: [], answer: null, length: 0 };
    build({
      q, all,
      /** `cls` is on from `a` to `b`. */
      on: (a, el, cls = 'on', b = 1e9) => (Array.isArray(el) ? el : [el]).forEach((e, i) => { const at = a + (Array.isArray(el) ? i * .05 : 0); f.run.push(t => e.classList.toggle(cls, t >= at && t < b)); }),
      type: (a, d, el, text, gone = 1e9) => f.run.push(t => { const n = Math.round(clamp((t - a) / d) * text.length), s = t >= gone ? '' : text.slice(0, n); if (el.textContent !== s) el.textContent = s; el.classList.toggle('caret', t >= a - .1 && t < a + d + .15); }),
      over: (a, d, fn) => f.run.push(t => fn(clamp((t - a) / d))),
      /** The cursor reaches `el` at `t`, after `d` seconds on the way. */
      to: (t, el, d = .5, o = {}) => f.moves.push({ t, el, d, press: true, ...o }),
      say: (t, text, how = 'work') => f.says.push({ t, text, how }),
      hear: (t, d, text) => f.says.push({ t, d, text, how: 'hear' }),
      step: (t, text) => f.steps.push({ t, text }),
      look: (t, x, y, z) => f.looks.push({ t, x, y, z }),
      /** A question or a note in the bubble, from `t` to `till`. */
      ask: (t, till, text) => f.asks.push({ t, till, text }),
      end: (t, text, length) => { f.answer = { t, text }; f.length = length; },
    });
    return f;
  }

  let time = 0;
  const films = [
    film('quotes', 'sky', ({ q, all, on, type, to, say, hear, step, look, end }) => {
      hear(.2, 1.7, 'Compare Ana’s quotes and tell her which to take');
      on(0, q('.q-chat')); step(0, 'You say it once.'); look(0, 640, 380, 1); look(2.2, 380, 330, 1.12);
      say(2.2, 'Reading');
      step(2.4, 'It opens all three quotes and reads them.');
      const docs = [['.q-d1', '.f1', 2.9], ['.q-d2', '.f2', 5.0], ['.q-d3', '.f3', 7.1]];
      docs.forEach(([d, file, t], i) => { to(t, q(file), .55); on(t + .1, q(d)); $$('.m', q(d)).forEach((m, k) => on(t + .6 + k * .24, m)); look(t + .3, 560, 350, 1.12); });
      on(9.0, q('.q-sheet')); say(9, 'Filling the sheet'); step(9, 'It puts the numbers into a sheet, fitting included.'); look(9.1, 860, 430, 1.16);
      ['.r1', '.r2', '.r3'].forEach((r, i) => { const t = 9.7 + i * .85; to(t, q(r), .35, { press: false }); on(t + .05, all(r)); });
      type(11.9, .5, q('.q-fx'), '=B4+C4');
      on(12.7, all('.best'), 'win1'); step(12.7, 'It finds the one that is really cheapest.'); to(12.7, all('.best')[3], .4);
      say(14, 'Writing to Ana'); step(14, 'It answers Ana for you, with the reason.'); look(14, 330, 450, 1.2);
      const text = q('.q-sent').textContent.trim(); to(14.5, q('.q-write'), .6); type(14.7, 2.1, q('.q-write span'), text, 17.2);
      on(17.2, q('.q-sent')); say(17.6, '', 'done'); look(17.6, 640, 380, 1);
      end(17.9, 'Told Ana to take Nordlys: $7,250 with everything. The sheet is open if you want to check 📊', 22);
    }),

    film('chess', 'meadow', ({ q, all, on, to, over, say, hear, step, look, end }) => {
      const SIZE = 70, X = 210, Y = 103, KIND = { k: 'king', q: 'queen', r: 'rook', b: 'bishop', n: 'knight', p: 'pawn' }, xy = s => [(s.charCodeAt(0) - 97) * SIZE, (8 - s[1]) * SIZE];
      const use = (href, cls) => { const s = document.createElementNS('http://www.w3.org/2000/svg', 'svg'), u = document.createElementNS('http://www.w3.org/2000/svg', 'use'); u.setAttribute('href', href); s.append(u); if (cls) s.setAttribute('class', cls); return s; };
      const cells = Array.from({ length: 64 }, (_, i) => { const e = make('i', (i + (i >> 3)) % 2 ? 'b' : ''); if (i > 55) { e.dataset.f = ''; e.append(make('em', '', 'abcdefgh'[i % 8])); } if (i % 8 === 0) e.dataset.r = 8 - (i >> 3); q('.squares').append(e); return e; });
      const men = 'Kc1 Rd1 Rh1 Qb3 Bb5 Bg5 Pa2 Pb2 Pc2 Pe4 Pf2 Pg2 Ph2 ke8 rd8 rh8 qe7 nd7 nf6 bf8 pa7 pe5 pf7 pg7 ph7'.split(' ').map(s => { const white = s[0] < 'a', el = use('#m-' + (white ? 'w' : 'b') + KIND[s[0].toLowerCase()]); q('.men').append(el); return { el, white, kind: s[0].toLowerCase(), at: s.slice(1), way: [{ t: -1, d: 1, a: xy(s.slice(1)), b: xy(s.slice(1)) }], gone: 1e9 }; });
      // Morphy against the Duke of Brunswick and Count Isouard, Paris 1858, from move 13.
      const game = [[3.3, 'd1d7', 'Rxd7'], [4.6, 'd8d7', 'Rxd7'], [5.6, 'h1d1', 'Rd1'], [6.7, 'e7e6', 'Qe6'], [7.8, 'b5d7', 'Bxd7+'], [9, 'f6d7', 'Nxd7'], [11, 'b3b8', 'Qb8+'], [12.6, 'd7b8', 'Nxb8'], [14, 'd1d8', 'Rd8#']];
      const marks = [], list = q('.moves');
      game.forEach(([t, m, name], i) => {
        const from = m.slice(0, 2), goal = m.slice(2), man = men.find(p => p.at === from && p.gone === 1e9), hit = men.find(p => p.at === goal && p.gone === 1e9), a = xy(from), b = xy(goal), d = .34;
        if (hit) { hit.gone = t + d * .7; const e = use('#m-' + (hit.white ? 'w' : 'b') + KIND[hit.kind]); q(hit.white ? '.lost-w' : '.lost-b').append(e); on(t + d, e); }
        man.way.push({ t, d, a, b }); man.at = goal; marks.push({ t, a, b });
        if (man.white) { to(t - .42, [X + a[0] + 38, Y + a[1] + 36], .42); to(t, [X + b[0] + 38, Y + b[1] + 36], .32); }
        if (i % 2 === 0) list.append(make('b', '', 13 + i / 2 + '.')); const e = make('span', '', name); list.append(e); on(t + .2, e);
      });
      const MATE = 14.35;
      men.forEach(p => { const last = { x: -1, y: 0, s: 0, o: 0, r: 0 }; over(0, 1, () => {
        const t = time, w = p.way.filter(k => k.t <= t).pop(), e = ease(clamp((t - w.t) / w.d)), x = w.a[0] + (w.b[0] - w.a[0]) * e, y = w.a[1] + (w.b[1] - w.a[1]) * e, s = 1 + Math.sin(e * Math.PI) * .16, o = t < p.gone ? 1 : 0, r = p.kind === 'k' && !p.white ? ease(clamp((t - MATE - 1.1) / .5)) * 78 : 0;
        if (last.x === x && last.y === y && last.s === s && last.o === o && last.r === r) return; Object.assign(last, { x, y, s, o, r });
        p.el.style.transform = `translate(${x}px,${y}px) scale(${s}) rotate(${r}deg)`; p.el.style.opacity = o; p.el.style.zIndex = s > 1 ? 2 : 1; p.el.classList.toggle('up', s > 1.01);
      }); });
      const hl = all('.hl'); over(0, 1, () => { const m = marks.filter(k => k.t <= time).pop(); hl.forEach((h, i) => { h.style.opacity = m ? .62 : 0; if (m) { const p = i ? m.b : m.a; h.style.transform = `translate(${p[0]}px,${p[1]}px)`; } }); });
      // The end runs over the board like a wave.
      cells.forEach((c, i) => { const far = Math.hypot(i % 8 - 3, i >> 3); let was = 0; over(MATE + far * .075, .6, p => { const o = Math.sin(p * Math.PI) * .85; if (o !== was) { was = o; c.style.setProperty('--o', o.toFixed(3)); } }); });
      all('.why path').forEach((l, i) => over(MATE + .35 + i * .3, .35, p => { l.style.strokeDashoffset = 1.02 - p * 1.02; }));
      on(MATE + .05, q('.check')); on(MATE + .5, q('.mate'));
      hear(.2, 1.3, 'Win this chess game for me'); step(0, 'You say it once.'); look(0, 640, 380, 1); say(2, 'Looking at the board'); step(2, 'It looks at the board and makes its move.');
      look(2.6, 520, 390, 1.08); say(4.9, 'Playing'); step(4.6, 'It waits for the other side, then plays on.'); say(9.4, 'Thinking'); step(9.4, 'Now it gives its queen away.'); look(9.6, 440, 260, 1.32); say(11.2, 'Playing');
      step(13.6, 'The queen was bait. Checkmate.'); say(14.6, '', 'done'); look(12.7, 640, 380, 1);
      end(15.6, 'Checkmate in five moves. I gave up the queen to get there 👑', 20.5);
    }),

    film('shop', 'noon', ({ q, all, on, to, over, say, hear, step, look, ask, end }) => {
      const P = [[0, '.s-all', 6.1], [6.1, '.s-one', 8.6], [8.6, '.s-cart', 14.3], [14.3, '.s-done', 1e9]]; P.forEach(([a, p, b]) => on(a, q(p), 'on', b));
      const link = q('.o-url'), site = [[0, 'paperandframe.example'], [6.1, 'paperandframe.example/prints/harbour-light'], [8.6, 'paperandframe.example/cart'], [14.3, 'paperandframe.example/thank-you']]; over(0, 1, () => { let u = ''; for (const [t, x] of site) if (time >= t) u = x; if (link.textContent !== u) link.textContent = u; });
      hear(.2, 1.6, 'Order the cheapest print with four stars'); step(0, 'You say it once.'); look(0, 640, 380, 1); say(2.2, 'Reading the shop');
      step(2.2, 'It reads every price and every rating.'); look(2.4, 640, 390, 1.06);
      all('.print').forEach((c, i) => { to(2.8 + i * .24, c, .2, { press: false, ring: false }); on(2.8 + i * .24, $$('.m', c)); });
      step(4.3, 'It drops the ones below four stars.'); say(4.3, 'Comparing'); on(4.4, all('.low'), 'off'); on(4.9, [q('.o1'), q('.o4'), q('.o6')], 'off');
      to(5.8, q('.o2'), .5); say(6.1, 'Choosing the size'); step(6.1, 'It opens the right one and fills the cart.'); to(6.9, q('.z2'), .4); on(6.9, q('.z2'), 'sel'); to(8.2, q('.b-add'), .5); on(8.2, q('.b-add'), 'down', 8.4);
      say(8.9, 'Waiting for your yes'); step(8.9, 'Before it spends your money, it asks.'); look(8.8, 640, 400, 1.12); to(9.6, q('.b-order'), .6, { press: false });
      ask(9.4, 12.6, 'Harbour Light, $28.50 with delivery, here on Thursday. Shall I order it?'); hear(11.6, .6, 'Yes, please'); say(12.8, 'Ordering'); step(12.8, 'Only your yes places the order.');
      to(13.7, q('.b-order'), .4); on(13.7, q('.b-order'), 'down', 13.9); say(14.5, '', 'done'); look(14.4, 640, 380, 1);
      end(14.9, 'Ordered. It comes on Thursday 📦', 19);
    }),

    film('form', 'dawn', ({ q, all, on, type, to, say, hear, step, look, end }) => {
      hear(.2, 1.4, 'Fill this in from my resume');
      step(0, 'You say it once.'); look(0, 640, 380, 1); say(2, 'Looking for your resume'); step(2, 'It finds your resume by itself.');
      on(2.4, q('.f-find'), 'on', 5); type(2.7, .5, q('.f-q'), 'resume'); on(3.3, all('.hit')); on(3.9, q('.h1'), 'sel'); to(3.9, q('.h1'), .6); look(2.6, 620, 300, 1.15);
      on(4.5, q('.f-cv')); step(4.5, 'It reads it.'); look(4.6, 900, 330, 1.1);
      $$('.m', q('.f-cv')).forEach((m, k) => on(5 + k * .3, m));
      say(6.4, 'Filling it in'); step(6.4, 'It fills in what it can know, and picks from lists.'); look(6.4, 440, 380, 1.16);
      const fill = (t, d, s, text) => { to(t, q(s), .3); on(t, q(s), 'at', t + d + .25); type(t + .08, d, q(s + ' span'), text); };
      fill(6.9, .1, '.v-title', 'Ms'); fill(7.5, .35, '.v-name', 'Mira Patel'); fill(8.3, .45, '.v-mail', 'mira@patel.example'); fill(9.15, .4, '.v-phone', '020 7946 0182'); fill(9.95, .4, '.v-job', 'Head baker, Rye and Co'); fill(10.75, .15, '.v-years', '9');
      fill(11.4, 1.5, '.v-why', 'I run a team of five and love laminated doughs. A small shop where I can teach is what I am looking for.');
      say(13.3, 'Attaching your resume'); step(13.3, 'It attaches the file.'); to(13.6, q('.v-cv'), .4); type(13.8, .01, q('.v-cv span'), 'Mira Patel, resume.pdf'); on(13.8, q('.v-cv'), 'full');
      step(14.8, 'It leaves open what only you can say.'); to(14.8, q('.v-pay'), .5, { press: false }); on(14.8, q('.v-pay'), 'need'); say(15.2, '', 'done'); look(15.2, 640, 380, 1);
      end(15.4, 'All filled in, and your resume is attached. What salary should I put? 🥐', 19.5);
    }),

    film('pulls', 'meadow', ({ q, all, on, over, type, to, say, hear, step, look, end }) => {
      hear(.2, 1.8, 'Approve the safe ones. Leave the rest.');
      step(0, 'You say it once.'); look(0, 640, 380, 1); say(2.2, 'Reading'); 
      const open = [2.9, 6.3, 9.7];
      const link = q('.p-url'), site = [[0, 'code.example/ana/shop/pull/214'], [6.4, 'code.example/ana/shop/pull/217'], [9.8, 'code.example/ana/shop/pull/219']]; over(0, 1, () => { let u = ''; for (const [t, x] of site) if (time >= t) u = x; if (link.textContent !== u) link.textContent = u; });
      open.forEach((t, i) => {
        const n = i + 1, next = open[i + 1] ?? 1e9; to(t, q(`.l${n}`), .55); if (!i) on(t + .1, q('.p-web'));
        on(t + .1, q(`.t${n}`)); on(t + .1, q(`.t${n}`), 'cur', next + .1); on(t + .1, q(`.p${n}`), 'on', next + .1);
        look(t + .4, 790, 350, 1.12);
        const lines = $$('code', q(`.p${n}`)); lines.filter((_, k) => k % 2 == 1).slice(0, 4).forEach((l, k) => to(t + .8 + k * .28, l, .24, { press: false, ring: false, dx: 150 + k * 40 }));
        if (i < 2) { to(t + 2.4, q(`.a${n}`), .4); on(t + 2.4, q(`.a${n}`), 'down', t + 2.55); on(t + 2.5, q(`.a${n}`), 'yes'); }
      });
      step(2.4, 'It reads the first change and approves it.'); step(6.3, 'The second one is safe too.');
      step(9.7, 'The third would let people in without a password.'); on(11.6, all('.bad')); say(11.6, 'Something is off'); look(11.4, 760, 420, 1.3);
      step(13.2, 'So it leaves that one, and tells you why.'); say(13.4, '', 'done'); look(13.4, 640, 380, 1);
      end(13.6, 'Approved 214 and 217. I left 219: its new line lets some people in without a password. Have a look 👀', 18);
    }),

    film('files', 'sky', ({ q, all, on, to, over, say, hear, step, look, end }) => {
      const heap = q('.heap'), kinds = [['Pictures', 8], ['Invoices', 6], ['Papers', 6], ['Music', 4]];
      const names = [['IMG_2041.jpg', 'IMG_2042.jpg', 'beach.png', 'IMG_2050.jpg', 'poster.webp', 'IMG_2063.jpg', 'garden.jpg', 'scan-3.png'], ['invoice-0312.pdf', 'invoice-0347.pdf', 'phone-june.pdf', 'power-q2.pdf', 'invoice-0360.pdf', 'hotel.pdf'], ['Lease.pdf', 'Lease (1).pdf', 'Boarding pass.pdf', 'Notes.txt', 'Recipe.txt', 'Manual.pdf'], ['demo-2.mp3', 'Rain loop.wav', 'demo-3.mp3', 'Theme.wav']];
      const shots = [16, 49, 13, 54, 29, 47, 18, 59];
      const order = names.flatMap((l, k) => l.map((n, i) => ({ n, k, i }))); let r = 11; for (let i = order.length - 1; i; i--) { r = r * 16807 % 2147483647; const j = r % (i + 1); [order[i], order[j]] = [order[j], order[i]]; }
      const icon = n => make('i', 'ic ic-' + n);
      const LINE = [2.7, 3.2], TOP = 4.1, ROW = 6.9;
      const fo = kinds.map(([n, c], k) => { const e = make('div', 'fo'); e.append(icon('folder'), n); const small = make('small'); e.append(small); heap.append(e); const count = order.map((o, i) => o.k === k ? TOP + i * .085 + .55 : 0).filter(Boolean); let was = -1;
        over(0, 1, () => { const t = time, a = ease(clamp((t - LINE[0] - k * .12) / .4)), up = ease(clamp((t - ROW - k * .06) / .7)), got = count.filter(x => x <= t).length, near = count.reduce((m, x) => Math.max(m, t >= x && t < x + .16 ? Math.sin((t - x) / .16 * Math.PI) : 0), 0); e.style.opacity = a; e.style.transform = `translate(${40 + k * 243}px,${382 - up * 170 + (1 - a) * 26}px) scale(${1 + near * .07})`; if (got !== was) { was = got; small.textContent = got ? got + (got > 1 ? ' files' : ' file') : 'Empty'; } }); return e; });
      order.forEach((o, i) => {
        const e = make('div', 'it'); if (!o.k) e.append(make('i', `pic x${shots[o.i]}`)); else e.append(icon(o.k === 3 ? 'sound' : o.n.endsWith('.txt') ? 'text' : 'pdf')); e.append(make('span', '', o.n)); heap.append(e);
        const a = [22 + i % 8 * 123, 18 + (i >> 3) * 118], b = [40 + o.k * 243 + 53, 412], t0 = TOP + i * .085;
        over(t0, .6, p => { const g = ease(p); e.style.transform = `translate(${a[0] + (b[0] - a[0]) * g}px,${a[1] + (b[1] - a[1]) * g - Math.sin(g * Math.PI) * 46}px) scale(${1 - g * .62}) rotate(${Math.sin(g * Math.PI) * (i % 2 ? 9 : -9)}deg)`; e.style.opacity = p > .86 ? (1 - p) / .14 : 1; });
      });
      hear(.2, 1.4, 'Sort my downloads into folders'); step(0, 'You say it once.'); look(0, 640, 380, 1); say(2, 'Reading 24 names'); step(2, 'It reads the names and makes four folders.'); to(2.5, [640, 420], .5, { press: false });
      say(4, 'Moving 24 files'); step(4, 'It moves everything in one go. No dragging.'); look(3.8, 640, 390, 1.05); to(5.4, [900, 640], .8, { press: false });
      say(7.4, '', 'done'); step(7.4, 'Nothing is deleted. Two copies of one file stay two.'); look(7.4, 640, 380, 1);
      end(7.8, 'All 24 files are in folders. You have the lease twice, so I kept both 🗂️', 13);
    }),

    film('paint', 'bay', ({ q, all, on, to, over, say, hear, step, look, end }) => {
      hear(.2, 1.3, 'Draw a lighthouse at sunset');
      step(0, 'You say it once.'); look(0, 640, 380, 1); say(2, 'Drawing'); step(2, 'It plans the picture, then takes the pencil.');
      on(2.3, q('.d-pen'), 'on', 11.1); on(2.3, q('.c-black'), 'on', 11.1); to(2.3, q('.d-pen'), .5);
      const lines = all('.lines path'), took = [.8, .6, 1.4, .8, .6, .7, .6, .5, 1, .6]; let t = 2.9;
      lines.forEach((l, i) => { const a = t, d = took[i]; over(a, d, p => { l.style.strokeDashoffset = 1 - p; }); to(a, null, .22, { press: false, ring: false, path: l, from: a, till: a + d }); t += d + .14; });
      look(3, 660, 400, 1.05); look(6, 860, 380, 1.12);
      say(11.1, 'Colouring'); step(11.1, 'Then the paint bucket, colour by colour.'); on(11.1, q('.d-fill')); look(11, 640, 380, 1);
      const paint = [['.z-sky', '.c-peach'], ['.z-sun', '.c-sun'], ['.z-sea', '.c-sea'], ['.z-rock', '.c-rock'], ['.z-tower', '.c-deep'], ['.z-band', '.c-coral'], ['.z-roof', '.c-coral'], ['.z-lamp', '.c-sun'], ['.z-beam', '.c-sun']];
      paint.forEach(([z, c], i) => { const a = 11.5 + i * .55, e = q(z); if (!i || paint[i - 1][1] !== c) to(a - .28, q(c), .16, { ring: false }); on(a - .28, q(c), 'on' + (i ? '' : ''), a + .27); to(a, e, .2, { ring: false }); over(a, .22, p => { e.style.opacity = p; }); });
      say(16.6, '', 'done'); step(16.6, 'Not a painter. But not bad.');
      end(16.8, 'Here’s your lighthouse, light on and all 🌅', 21);
    }),

    film('games', 'noon', ({ q, all, on, to, over, type, say, hear, step, look, end }) => {
      const tiles = q('.tiles'), aim = q('.aim'), spots = [[60, 40], [330, 10], [470, 150], [180, 130], [20, 220], [390, 260], [250, 300], [110, 320], [480, 330]];
      const ts = spots.map(([x, y], i) => { const s = make('span', '', i + 1); s.style.left = x + 'px'; s.style.top = y + 'px'; tiles.append(s); return s; });
      let r = 7; const rnd = () => (r = r * 16807 % 2147483647) / 2147483647;
      const ds = Array.from({ length: 24 }, () => { const s = make('span'); s.style.left = 50 + rnd() * 600 + 'px'; s.style.top = 46 + rnd() * 310 + 'px'; aim.append(s); return s; });
      hear(.2, 1.4, 'Play every game on this page'); step(0, 'You say it once.'); look(0, 640, 380, 1); say(2, 'Playing');
      on(0, q('.g1')); on(0, q('.g2')); on(0, q('.g3')); on(0, q('.g1'), 'cur', 6.6); on(0, q('.k1'), 'on', 6.6); look(2, 540, 370, 1.12);
      const link = q('.g-url'), site = [[0, 'smallgames.example/numbers'], [6.6, 'smallgames.example/targets'], [11.6, 'smallgames.example/typing']]; over(0, 1, () => { let u = ''; for (const [t, x] of site) if (time >= t) u = x; if (link.textContent !== u) link.textContent = u; });
      step(2, 'It remembers all nine numbers at a glance.'); on(3, tiles, 'hide');
      ts.forEach((s, i) => { const t = 3.3 + i * .3; to(t, s, .24, { ring: false }); on(t, s, 'gone'); }); on(6, q('.s1'));
      to(6.6, q('.g2'), .4); on(6.6, q('.g2'), 'cur', 11.6); on(6.6, q('.k2'), 'on', 11.6); step(6.6, 'It hits 24 targets, one after another.');
      ds.forEach((s, i) => { const t = 7.1 + i * .17; on(t - .1, s, 'on', t + .05); to(t, s, .14, { ring: false }); });
      const left = q('.left'); over(7.1, .17 * 23, p => { left.textContent = Math.round(24 - p * 24) + ' left'; }); on(11.2, q('.s2'));
      to(11.6, q('.g3'), .3); on(11.6, q('.g3'), 'cur'); on(11.6, q('.k3')); step(11.6, 'And it types what it reads, letter by letter.');
      const text = 'The harbour was quiet in the morning. A boat came in with silver fish, and the gulls went round and round above it until the last box was on the quay.', done = make('b'), rest = document.createTextNode(''); q('.copy').append(done, rest);
      over(12.1, 3.6, p => { const n = Math.round(p * text.length); done.textContent = text.slice(0, n); rest.data = text.slice(n); }); to(12, q('.copy'), .3, { ring: false }); on(16, q('.s3'));
      say(16.2, '', 'done'); step(16.2, 'Every game once, then it stops.'); look(16.2, 640, 380, 1);
      end(16.4, 'All three played: nothing missed 🎯', 20);
    }),
  ];
  films.find(f => f.name === 'paint').whole = 11; films.find(f => f.name === 'files').whole = 1.6; films.find(f => f.name === 'files').wide = 1180; films.find(f => f.name === 'chess').rest = [490, 383];
  const FRONT = { quotes: ['chat', 'Messages'], pulls: ['web', 'Browser'], form: ['web', 'Browser'], shop: ['web', 'Browser'], games: ['web', 'Browser'], files: ['files', 'Files'], chess: ['chess', 'Chess'], paint: ['paint', 'Paint'] };
  films.forEach(f => { for (const k of ['moves', 'says', 'steps', 'looks']) f[k].sort((a, b) => a.t - b.t); });

  const deck = { play: $('.play'), scrub: $('.scrub'), bar: $('.line b'), dots: $('.dots'), now: $('.now'), jobs: $$('.jobs button') };
  // Every system has its own jobs. Whoever picks a system keeps it for all of them.
  const HOME = { quotes: 'win', chess: 'mac', shop: 'lin', form: 'win', pulls: 'lin', files: 'mac', paint: 'win', games: 'lin' }, osRow = $('.os');
  let chosen = '';
  $$('button', osRow).forEach(b => b.addEventListener('click', () => {
    const os = b.dataset.os, now = films.indexOf(swap ? swap.f : film0), same = os === (swap ? swap.os : stage.dataset.os); chosen = os; if (same) return;
    pick(films.map((_, i) => films[(now + 1 + i) % films.length]).find(f => HOME[f.name] === os).name);
  }));
  // The next job, the camera's way there, where the camera is, the size of the stage, the painting's place.
  let swap = null, ride = null, cam = null, W = 0, H = 0, back = null;
  const walls = $('.stage .walls'), bars = $('.world .sys'), narrow = () => W < 640, base = () => Math.max(W / 1280, H / 760);
  let film0 = null, playing = !still, seen = false, held = false, lastWord = null;

  const last = (list, t) => { let r = null; for (const x of list) if (x.t <= t) r = x; return r; };
  function spot(m, t) {
    if (m.path) { const l = m.path, n = l.getTotalLength(), p = clamp((t - m.from) / (m.till - m.from)), g = l.getPointAtLength(n * p), s = l.ownerSVGElement, w = place(s.parentNode), k = 888 / 840; return [w.x + 78 + g.x * k, w.y + 46 + (556 - 560 * k * .9929) / 2 + g.y * .9929 * k]; }
    const r = m.at ||= place(m.el); return [r.x + (m.dx ?? r.w * (r.w > 200 ? .3 : .55)), r.y + r.h * .58];
  }
  /** Where the cursor is at `t`: on its way to the next place, or resting at the last one. */
  function hand(f, t) {
    let a = [1120, 690], b = null, m = null;
    for (const x of f.moves) { if (x.t <= t) { a = spot(x, t); m = x; } else { b = x; break; } }
    let [x, y] = a;
    if (b && t > b.t - b.d) { const e = ease((t - b.t + b.d) / b.d), z = spot(b, b.path ? b.from : t), dx = z[0] - x, dy = z[1] - y, bow = Math.sin(e * Math.PI) * Math.min(40, Math.hypot(dx, dy) * .1), l = Math.hypot(dx, dy) || 1; x += dx * e - dy / l * bow; y += dy * e + dx / l * bow; }
    return [x, y, m];
  }
  /** On a narrow screen the camera follows the hand, softly: the middle of where it was and where it will be. */
  function follow(f, t) {
    const first = f.moves[0], from = first.t - first.d; let x = 0, y = 0;
    for (let i = 0; i < 9; i++) { const p = hand(f, Math.max(from + first.d, Math.min(f.length, t - .9 + i * .225))); x += p[0]; y += p[1]; }
    return [x / 9, y / 9];
  }
  function draw() {
    const f = film0, t = time;
    for (const fn of f.run) fn(t);
    const [x, y, m] = hand(f, t);
    const since = m ? t - m.t : 9, press = m?.press && since < .2 ? 1 - Math.sin(since / .2 * Math.PI) * .16 : 1;
    cursor.style.transform = `translate(${x}px,${y}px) scale(${press})`;
    const show = m && m.el && !Array.isArray(m.el) && m.ring !== false && since < .55 && m.press;
    if (show) { const r = m.at; ring.style.width = r.w + 8 + 'px'; ring.style.height = r.h + 8 + 'px'; ring.style.transform = `translate(${r.x - 4}px,${r.y - 4}px)`; }
    ring.classList.toggle('on', !!show);
    // The island and the answer
    const s = swap ? null : last(f.says, t), text = !s ? '' : s.how === 'hear' ? s.text.slice(0, Math.round(clamp((t - s.t) / s.d) * s.text.length)) : s.text;
    island.classList.toggle('work', s?.how === 'work'); island.classList.toggle('done', s?.how === 'done');
    if (text !== lastWord) { lastWord = text; ruler.textContent = text; word.textContent = text; word.style.width = Math.min(Math.ceil(ruler.offsetWidth), W * .92 - 90) + 'px'; }
    const a = last(f.asks, t), says = f.answer && t >= f.answer.t ? f.answer.text : a && t < a.till ? a.text : ''; if (says && reply.textContent !== says) reply.textContent = says; reply.classList.toggle('on', !!says && !swap);
    // The camera sees the whole desktop: painting, windows and bars move as one
    let [cx, cy, k] = view(f, t);
    if (ride) { const p = (performance.now() - ride.at) / 460; if (p >= 1) ride = null; else { const e = 1 - (1 - clamp(p)) ** 3, to = swap ? view(swap.f, swap.t) : [cx, cy, k]; [cx, cy, k] = ride.from.map((v, i) => v + (to[i] - v) * e); } }
    cam = [cx, cy, k];
    const tx = W / 2 - cx * k, ty = H / 2 - cy * k; world.style.transform = `translate(${tx}px,${ty}px) scale(${k})`;
    walls.style.transform = `translate(${tx + back.x * k}px,${ty + back.y * k}px) scale(${k / back.k})`;
    island.style.transform = `translateX(-50%) scale(${narrow() ? 1 : k / base()})`;
    // The deck
    const done = t / f.length; deck.bar.style.transform = `scaleX(${done})`; if (!held) deck.scrub.value = Math.round(done * 1000);
    const st = last(f.steps, t); if (st && deck.now.textContent !== st.text) { deck.now.textContent = st.text; deck.scrub.setAttribute('aria-valuetext', st.text); }
    [...deck.dots.children].forEach((d, i) => d.classList.toggle('on', f.steps[i].t <= t));
  }
  /** The part of the 1280 by 760 world that is the screen. A phone is narrow, so there the screen is wider than the view, or taller where the end shows all of it. */
  function screen(f) {
    if (!narrow()) { const w = W / base(), h = H / base(); return [(1280 - w) / 2, (760 - h) / 2, w, h]; }
    if (!f.whole) return [0, 0, 1280, 760]; const w = f.wide || 1010, h = H * w / W; return [640 - w / 2, 383 - h / 2, w, h];
  }
  /** What the camera looks at, at `t`: the middle, and how near. It never leaves the screen. */
  function view(f, t) {
    let c = f.looks[0]; for (const k of f.looks) if (k.t <= t) c = k;
    const prev = f.looks[f.looks.indexOf(c) - 1] || c, p = ease(clamp((t - c.t) / 1.1)), mix = (a, b) => a + (b - a) * p;
    let k = base() * (narrow() ? 1.06 : mix(prev.z, c.z)), [x, y] = narrow() ? f.rest || follow(f, t) : [mix(prev.x, c.x), mix(prev.y, c.y)];
    if (narrow() && f.whole) { const q = ease(clamp((t - f.whole) / 1.2)); k += (W / (f.wide || 1010) - k) * q; x += (640 - x) * q; y += (383 - y) * q; }
    const [sx, sy, sw, sh] = screen(f), w = W / k / 2, h = H / k / 2;
    return [w * 2 >= sw - .01 ? sx + sw / 2 : clamp(x, sx + w, sx + sw - w), h * 2 >= sh - .01 ? sy + sh / 2 : clamp(y, sy + h, sy + sh - h), k];
  }
  /** Lays the bars along the edges of the screen, and the painting behind all of it. */
  function fit() {
    W = stage.clientWidth; H = stage.clientHeight; const px = (e, [x, y, w, h]) => { e.style.left = x + 'px'; e.style.top = y + 'px'; e.style.width = w + 'px'; e.style.height = h + 'px'; };
    px(bars, screen(film0)); const tall = H * 1180 / W, r = narrow() ? [0, 383 - tall / 2, 1280, tall] : screen(film0), k = narrow() ? .6 : base(); back = { x: r[0], y: r[1], k };
    walls.style.width = r[2] * k + 'px'; walls.style.height = r[3] * k + 'px';
  }
  /** The next job at once, with nothing of the last one still on its way. */
  function change(f, at, os) {
    stage.classList.add('cut'); if (film0) film0.root.classList.remove('on'); film0 = f; time = at; f.root.classList.add('on');
    stage.dataset.os = os; stage.dataset.app = FRONT[f.name][0]; $$('.sys .app').forEach(e => { e.textContent = FRONT[f.name][1]; }); f.moves.forEach(m => { m.at = null; }); fit();
    deck.dots.replaceChildren(...f.steps.map(s => { const d = make('span'); d.style.left = s.t / f.length * 100 + '%'; return d; }));
    draw(); void world.offsetWidth; stage.classList.remove('cut'); void world.offsetWidth; stage.classList.remove('leave', 'bars');   // in this order, or the new windows pop up instead of fading in
  }
  function pick(name, go = true, at = 0) {
    const f = films.find(f => f.name === name) || films[0], os = chosen || HOME[f.name], quick = still || !film0 || !go || !seen;
    deck.jobs.forEach(b => { const on = b.dataset.job === f.name, row = b.parentNode; b.setAttribute('aria-pressed', on); if (on && row.scrollWidth > row.clientWidth) row.scrollTo({ left: b.offsetLeft - row.offsetLeft - 20, behavior: still ? 'auto' : 'smooth' }); });
    $$('button', osRow).forEach(b => b.setAttribute('aria-pressed', b.dataset.os === os)); osRow.dispatchEvent(new Event('moved'));
    stage.dataset.wall = f.wall; wall.to(f.wall); if (go) set(true);
    if (quick) { swap = ride = null; change(f, at, os); return; }
    // The old windows go, the camera is already on its way to where the next job begins, the new windows come.
    const now = performance.now(); swap = { at: swap ? swap.at : now, f, t: at, os }; ride = { at: now, from: cam };
    stage.classList.add('leave'); stage.classList.toggle('bars', os !== stage.dataset.os || narrow());
  }
  function set(on) { playing = on; deck.play.setAttribute('aria-label', on ? 'Pause' : 'Play'); $('use', deck.play).setAttribute('href', on ? '#i-pause' : '#i-play'); if (on) tick.at = 0; }
  function tick(now) {
    const d = tick.at ? Math.min(.05, (now - tick.at) / 1000) : 0; tick.at = now;
    if (swap) { if (now - swap.at < 190) draw(); else { const s = swap; swap = null; change(s.f, s.t, s.os); } }
    else if (playing && seen && !held && !document.hidden) { time += d; if (time >= film0.length) { const i = films.indexOf(film0); pick(films[(i + 1) % films.length].name); } else draw(); }
    else if (ride) draw();
    requestAnimationFrame(tick);
  }
  deck.play.addEventListener('click', () => { if (!playing && time >= film0.length - .05) time = 0; set(!playing); });
  deck.scrub.addEventListener('pointerdown', () => { held = true; }); addEventListener('pointerup', () => { held = false; }); addEventListener('pointercancel', () => { held = false; });
  deck.scrub.addEventListener('input', () => { if (swap) return; time = deck.scrub.value / 1000 * film0.length * .9995; draw(); });
  deck.scrub.addEventListener('keydown', e => { const d = { ArrowLeft: -1, ArrowDown: -1, ArrowRight: 1, ArrowUp: 1 }[e.key]; if (d) { e.preventDefault(); if (swap) return; time = clamp(time + d, 0, film0.length - .01); draw(); } else if (e.key === ' ') { e.preventDefault(); deck.play.click(); } });
  deck.jobs.forEach(b => b.addEventListener('click', () => { pick(b.dataset.job); if (stage.getBoundingClientRect().top < 0) $('.show').scrollIntoView({ block: 'start' }); }));
  new IntersectionObserver(([e]) => { seen = e.isIntersecting; if (seen) stage.classList.add('lit'); }, { threshold: .25 }).observe(stage);
  new ResizeObserver(() => { if (film0) { fit(); draw(); } }).observe(stage);
  pick('quotes', !still, still ? 13.4 : 0); if (still) set(false);
  requestAnimationFrame(tick);
  window.openfallFilm = (name, t) => { set(false); pick(name, false, t); };   // for taking pictures of a moment

  /* The clocks run at true speed, once they are seen. */
  {
    const rows = $$('.clocks li'), again = $('.again'); let begun = 0, on = false;
    const show = s => rows.forEach(r => { const whole = +r.dataset.s, b = $('b', r), text = Math.min(s, whole).toFixed(1); if (b.textContent !== text) b.textContent = text; r.classList.toggle('done', s >= whole); });
    const run = now => { begun ||= now; const s = (now - begun) / 1000; show(s); if (s < 31) requestAnimationFrame(run); else { on = false; again.hidden = false; } };
    const start = () => { if (on) return; on = true; begun = 0; again.hidden = true; requestAnimationFrame(run); };
    again.addEventListener('click', start);
    if (still) again.hidden = false;
    else { show(0); const io = new IntersectionObserver(([e]) => { if (e.isIntersecting) { io.disconnect(); start(); } }, { threshold: .6 }); io.observe($('.clocks')); }

    const pad = $('.light'), said = $('.duel p'), title = $('b', pad), hint = $('span', pad); let state = 'idle', timer = 0, lit = 0; pad.hidden = false;
    const put = (s, a, b) => { state = s; pad.dataset.state = s; title.textContent = a; hint.textContent = b; };
    const press = when => {
      if (state === 'wait') { clearTimeout(timer); put('idle', 'Too early.', 'Wait for the green. Press to try again.'); return; }
      if (state === 'go') {
        const ms = Math.max(1, Math.round(when - lit)); put('idle', `${(ms / 1000).toFixed(2)} seconds.`, 'Press to try again.');
        said.textContent = ms <= 45 ? 'That is as quick as Openfall. Did you guess?' : `Openfall needed about 0.03 seconds in a public reaction test. That is ${Math.round(ms / 30)} times quicker than you just now.`; return;
      }
      put('wait', 'Wait for it.', 'Press as soon as it turns green.');
      timer = setTimeout(() => requestAnimationFrame(() => { put('go', 'Now!', 'Press!'); lit = performance.now(); }), 1200 + Math.random() * 2400);
    };
    let byHand = 0; const now = () => { byHand = performance.now(); };
    pad.addEventListener('pointerdown', e => { if (e.button === 0) { now(); press(e.timeStamp); } });
    pad.addEventListener('keydown', e => { if ((e.key === ' ' || e.key === 'Enter') && !e.repeat) { now(); press(e.timeStamp); } });
    pad.addEventListener('click', () => { if (performance.now() - byHand > 900) press(performance.now()); });   // a screen reader presses without a finger
  }

  /* What you see and what the agent reads: the same window twice, one of them as its list. */
  {
    const fields = [['x1', 'Title', 'Ms', 'popup'], ['x3', 'Full name', 'Mira Patel', 'textfield'], ['x2', 'Email', 'mira@patel.example', 'textfield'], ['x2', 'Phone', '020 7946 0182', 'textfield'], ['x2', 'Last job', '', 'textfield'], ['x2', 'Years of baking', '', 'textfield'], ['x4', 'Resume', '', 'button']];
    const row = (n, role, name, value) => { const s = make('span'); s.append(make('k', '', `#${n} ${role} `), make('q', '', `"${name}"`)); if (value) s.append(` = ${value}`); return s; };
    const build = text => {
      const box = make('div', 'form-in'), win = make('div', 'win'), bar = make('div', 'bar'), page = make('div', 'page on'); let n = 1;
      const glyph = (n, cls) => { const s = document.createElementNS(NS, 'svg'), u = document.createElementNS(NS, 'use'); u.setAttribute('href', '#i-' + n); s.append(u); if (cls) s.setAttribute('class', cls); return s; }, tray = make('div', 'tray');
      bar.append(make('i'), make('i'), make('i')); bar.classList.add('tabs'); const url = make('span', 'url');
      if (text) { bar.append(make('span', 'front', 'In front: Browser, Pastry chef')); url.append('Address: cornerstreetbakery.example/jobs'); tray.append(url); }
      else { const t = make('span', 'tab on cur'); t.append(glyph('storefront'), make('span', '', 'Pastry chef'), glyph('x', 'x')); bar.append(t); url.append(glyph('lock-simple'), make('span', '', 'cornerstreetbakery.example/jobs')); tray.append(glyph('arrow-left'), glyph('arrow-right', 'dim'), glyph('arrow-clockwise'), url, glyph('dots-three')); }
      const h = make('h3', '', text ? null : 'Pastry chef'), meta = make('p', 'meta', text ? null : 'Corner Street Bakery, full time, starts in May'); if (text) { h.append(row(n++, 'heading', 'Pastry chef')); meta.append(row(n++, 'text', 'Corner Street Bakery, full time')); }
      const grid = make('div', 'grid');
      for (const [x, name, value, role] of fields) { const l = make('label', x); if (text) { const s = make('span', 'fld'); s.append(row(n++, role, name, value)); l.append(make('span', 'gap', '\u00a0'), s); } else l.append(name, make('span', 'fld', value || (name === 'Resume' ? 'Choose a file' : ''))); grid.append(l); }
      const send = make('span', 'send', text ? null : 'Send application'); if (text) send.append(row(n++, 'button', 'Send application'));
      page.append(h, meta, grid, send); win.append(bar, tray, page); box.append(win); return box;
    };
    const split = $('.split'); $('.see').append(build(false)); $('.text').append(build(true));
    const range = $('.handle input'), move = v => split.style.setProperty('--x', v + '%');
    range.addEventListener('input', () => { split.classList.add('used'); move(range.value); });
    new ResizeObserver(() => split.style.setProperty('--k', Math.min(1, split.clientWidth / (split.clientWidth < 660 ? 366 : 800), split.clientHeight / 560))).observe(split);
    if (!still) new IntersectionObserver(([e], o) => { if (!e.isIntersecting) return; o.disconnect(); const t0 = performance.now(); const go = now => { if (split.classList.contains('used')) return; const p = clamp((now - t0) / 1800), v = 90 - 50 * ease(p); range.value = v; move(v); if (p < 1) requestAnimationFrame(go); }; requestAnimationFrame(go); }, { threshold: .5 }).observe(split);
  }

  /* In charge: the words light up as they are read, and the three little things can be tried. */
  {
    const big = $('.big');
    for (const n of [...big.childNodes]) if (n.nodeType === 3) { const parts = n.data.split(/(\s+)/).map(w => w.trim() ? make('span', 'w', w) : ' '); n.replaceWith(...parts); }
    const words = $$('.w', big); if (still) words.forEach(w => w.classList.add('on'));
    const eye = new IntersectionObserver(es => es.forEach(e => { if (e.isIntersecting || e.boundingClientRect.top < 0) { e.target.classList.add('on'); eye.unobserve(e.target); } }), { rootMargin: '0px 0px -34% 0px' }); words.forEach(w => eye.observe(w));
    const pad = $('.pad'), text = $('em', pad), hold = on => { pad.classList.toggle('held', on); text.textContent = on ? 'Waiting' : 'Working'; };
    pad.addEventListener('pointerenter', () => hold(true)); pad.addEventListener('pointerleave', () => hold(false)); pad.addEventListener('focus', () => hold(true)); pad.addEventListener('blur', () => hold(false));
    const halt = $('.halt'); halt.addEventListener('click', () => { const e = $('em', halt); e.textContent = 'Stopped'; setTimeout(() => { e.textContent = 'Stop'; }, 1600); });
    const out = $('.ask em'); $$('.ask button').forEach(b => b.addEventListener('click', () => { $$('.ask button').forEach(x => x.setAttribute('aria-pressed', x === b)); out.textContent = b.dataset.say === 'yes' ? 'Ordered.' : 'Nothing ordered.'; }));
  }

  /* Things people ask for */
  {
    const talk = [
      ['Put my screenshots into a folder.', 'Done, all 34 are in “Screenshots” 📁', 'One command instead of 34 drags. When there is a short way, it takes it.'],
      ['Order the cheapest one with four stars.', 'Found it. Place this order for $18.40?', 'It reads every price on the page, also further down. Paying always asks you first.'],
      ['Every weekday at 9, open my calendar.', 'OK, every weekday at 9 ⏰', 'The computer has to be awake and unlocked then, with Openfall running.'],
      ['Keep replying to Ana until dinner is settled.', 'On it. I’ll write when she does 💬', 'It watches the chat, and asks your AI only when something new has come. For three hours at most.'],
      ['Download OBS and set it up.', 'Installed and open 👍', 'It gets the app from its maker’s site, waits for all of it, and starts it for you.'],
      ['No, the other one.', 'My mistake. Switched ↩️', 'It keeps listening while it works, so you can change your mind halfway.'],
      ['Keep playing until you win.', 'Won it, on the third try 🏆', 'Round after round, until the screen says you have won. Say “close the game” and it is gone.'],
      ['What is 18% of 2,450?', '441', 'Sums, dates and units are worked out on your computer. No AI, no waiting.'],
      ['Remind me at 6 to call mum.', 'Will do, at 6 📞', 'Ask “what is scheduled?” to see everything it keeps for later.'],
      ['Remember that I’m vegetarian.', 'Got it 🌱', 'It is kept in one private file on your computer. You can read it and clear it.'],
    ];
    const list = $('.list'), box = $('.answer'), isl = $('.word', box), rep = $('.reply', box), why = $('.why', box); let cur = -1, wait = 0;
    const show = i => { if (i === cur) return; cur = i; buttons.forEach((b, k) => b.setAttribute('aria-pressed', k === i)); box.classList.add('swap'); clearTimeout(wait); wait = setTimeout(() => { isl.textContent = talk[i][0]; rep.textContent = talk[i][1]; why.textContent = talk[i][2]; box.classList.remove('swap'); }, 140); };
    const buttons = talk.map((t, i) => { const b = make('button', '', `“${t[0]}”`); b.type = 'button'; b.addEventListener('click', () => show(i)); b.addEventListener('focus', () => show(i)); if (matchMedia('(hover:hover)').matches) b.addEventListener('pointerenter', () => show(i)); return b; });
    list.append(...buttons); show(0);
  }

  /* Your AI */
  {
    const ways = [['Through the Codex program on your computer, signed in as you.', 'Nothing extra. It counts towards your plan’s limits.'], ['Through the Claude Code you installed, with your own sign in.', 'Nothing extra. It counts towards your plan’s limits.'], ['Paste a key from OpenAI, Anthropic, Gemini or OpenRouter.', 'What that provider charges for your key.'], ['Through Ollama or LM Studio. Then your words stay on your computer.', 'Nothing.']];
    const how = $('.how'), b = $$('.pick button'); b.forEach(x => x.addEventListener('click', () => { b.forEach(y => y.setAttribute('aria-pressed', y === x)); how.classList.add('swap'); setTimeout(() => { const w = ways[x.dataset.ai]; $('[data-h]').textContent = w[0]; $('[data-c]').textContent = w[1]; how.classList.remove('swap'); }, 160); }));
  }

  /* Every computer: one hand goes from screen to screen and does the same job on each. */
  {
    const row = $('.row'), hand = $('.row>.cursor'), devs = $$('.dev', row).slice(0, 3), rows = devs.map(d => $$('li', d)), said = $$('.isl b', row); let t = still ? 99 : 0, on = false, was = 0, asked = 0;
    said[3].textContent = 'Planned';
    const spots = () => { const r = row.getBoundingClientRect(); return rows.flatMap(l => l.map(e => { const b = e.getBoundingClientRect(); return [b.left - r.left + 6, b.top - r.top + 6]; })); };
    const when = i => .9 + Math.floor(i / 3) * 2.7 + i % 3 * .55, END = when(8) + 3.2;
    const show = () => {
      const p = spots(); let a = [p[0][0] - 60, p[0][1] + 150], k = 0; while (k < 9 && when(k) <= t) a = p[k++];
      let [x, y] = a; if (k < 9) { const d = k % 3 ? .4 : k ? 1.1 : .8, e = ease(clamp((t - when(k) + d) / d)), bow = k % 3 ? 0 : Math.sin(e * Math.PI) * -46; x += (p[k][0] - x) * e; y += (p[k][1] - y) * e + bow; }
      const since = k ? t - when(k - 1) : 9; hand.style.transform = `translate(${x}px,${y}px) scale(${since < .2 ? 1 - Math.sin(since / .2 * Math.PI) * .18 : 1})`;
      rows.forEach((l, d) => { l.forEach((e, i) => e.classList.toggle('on', t >= when(d * 3 + i))); const w = t >= when(d * 3 + 2) + .35 ? 'Done' : t >= when(d * 3) - .7 ? 'Working' : 'Ready'; if (said[d].textContent !== w) said[d].textContent = w; });
    };
    const step = now => { asked = 0; if (!on) { was = 0; return; } t += was ? Math.min(.05, (now - was) / 1000) : 0; was = now; if (t > END) t = 0; show(); asked = requestAnimationFrame(step); };
    show(); new ResizeObserver(show).observe(row); if (!still) seenNow(row, v => { on = v; if (v) asked ||= requestAnimationFrame(step); }, { threshold: .3 });
  }

  /* A dark thumb slides to the chosen button. */
  $$('.seg').forEach(seg => {
    const thumb = make('i', 'thumb'); seg.prepend(thumb);
    const move = () => { const b = $('[aria-pressed=true]', seg); thumb.style.width = b.offsetWidth + 'px'; thumb.style.height = b.offsetHeight + 'px'; thumb.style.transform = `translate(${b.offsetLeft}px,${b.offsetTop}px)`; seg.classList.add('set'); };
    seg.addEventListener('click', move); seg.addEventListener('moved', move); new ResizeObserver(move).observe(seg); document.fonts?.ready.then(move);
  });

  /* What is further down rises when it is reached. */
  paint($('.get .paint'), 'sky');
  if (!still) {
    const eye = new IntersectionObserver(es => es.forEach(e => { if (e.isIntersecting || e.boundingClientRect.top < 0) { e.target.classList.add('seen'); eye.unobserve(e.target); } }), { rootMargin: '0px 0px -12% 0px' });
    $$('section:not(.hero,.show,.charge) h2, .sub, .row, .split, .list, .answer, .pick, .how, .two>div, details, .last').forEach(e => { if (e.getBoundingClientRect().top > innerHeight) { e.classList.add('wait'); eye.observe(e); } else e.classList.add('seen'); });
  }
})();
