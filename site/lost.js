// The page that is not there. Openfall looks for it, then puts the files in order: they spell 404.
(() => {
  const $ = s => document.querySelector(s), lost = $('.lost'), box = $('.files'), cursor = $('.lost .cursor'), said = $('.said'), path = $('.path'), island = $('.island');
  lost.dataset.os = /Mac|iPhone|iPad/.test(navigator.platform) ? 'mac' : /Linux|X11/.test(navigator.platform) ? 'lin' : 'win';
  let name = location.pathname; try { name = decodeURIComponent(name); } catch {} if (name.length > 26) name = name.slice(0, 25) + '\u2026'; path.textContent = name;
  if (matchMedia('(prefers-reduced-motion: reduce)').matches) { cursor.remove(); return; }

  const clamp = (v, a, b) => Math.max(a, Math.min(b, v)), ease = p => p < .5 ? 4 * p * p * p : 1 - (2 - 2 * p) ** 3 / 2;
  let seed = 7; const rnd = () => (seed = seed * 16807 % 2147483647) / 2147483647;
  const files = [...document.querySelectorAll('.f')].map(e => ({ e, x: 0, y: 0, vx: 0, vy: 0, r: 0, tx: 0, ty: 0, tr: 0, u: rnd(), v: rnd(), w: rnd() - .5, at: 0 }));
  let W = 0, H = 0, mouse = null, asked = 0, before = 0, time = 0, tidy = false;

  /** Where every file belongs, and where it lies while nobody has tidied up. */
  const measure = () => { W = box.clientWidth; H = box.clientHeight; for (const f of files) { f.hx = f.e.offsetLeft + f.e.offsetWidth / 2; f.hy = f.e.offsetTop + f.e.offsetHeight / 2; f.sx = W * (.05 + f.u * .9) - f.hx; f.sy = H * (.15 + f.v * .7) - f.hy; } };
  const mess = () => { tidy = false; for (const f of files) { f.tx = f.sx; f.ty = f.sy; f.tr = f.w * 46; f.at = 0; } };
  const order = () => { tidy = true; files.forEach((f, i) => { f.tx = f.ty = f.tr = 0; f.at = time + i * .012; }); };

  // The cursor: to the search field, to the files, a press, then to the way out
  const spot = (e, px, py) => { const r = e.getBoundingClientRect(), l = lost.getBoundingClientRect(); return [r.left - l.left + r.width * px, r.top - l.top + r.height * py]; };
  const STEPS = [[.25, .5, () => spot($('.hunt'), .5, .55)], [1.35, .45, () => spot(box, .5, .5)], [2.75, .6, () => spot($('.lost .btn'), .93, .8)]], CLICK = 1.9;
  const hand = t => { let [x, y] = [lost.clientWidth * .86, lost.clientHeight * .9]; for (const [at, d, to] of STEPS) { if (t < at) break; const p = ease(clamp((t - at) / d, 0, 1)), [a, b] = to(); x += (a - x) * p; y += (b - y) * p; } return [x, y]; };

  const frame = now => {
    asked = 0; const d = before ? Math.min(.032, (now - before) / 1000) : .016; before = now; time += d; let busy = time < 3.6;
    if (time < 3.6) {
      const n = Math.round(clamp((time - .75) / .5, 0, 1) * name.length); path.textContent = name.slice(0, n); path.classList.toggle('caret', time > .75 && time < 1.4);
      const word = time < 2.5 ? 'Looking' : 'Not here'; if (said.textContent !== word) said.textContent = word; island.classList.toggle('done', time >= 2.5);
      if (!tidy && time >= CLICK) order();
      const [x, y] = hand(time), press = clamp(1 - Math.abs(time - CLICK) / .1, 0, 1); cursor.style.transform = `translate(${x}px,${y}px) scale(${1 - press * .16})`; cursor.style.opacity = clamp(time / .2, 0, 1);
    }
    const reach = Math.max(60, W * .13);
    for (const f of files) {
      let ax = 0, ay = 0; if (time >= f.at) { ax = (f.tx - f.x) * 190 - f.vx * 21; ay = (f.ty - f.y) * 190 - f.vy * 21; f.r += (f.tr - f.r) * Math.min(1, d * 11); }
      if (mouse) { const dx = f.hx + f.x - mouse[0], dy = f.hy + f.y - mouse[1], l = Math.hypot(dx, dy) || 1; if (l < reach) { const push = (1 - l / reach) * 15000; ax += dx / l * push; ay += dy / l * push; } }
      f.vx += ax * d; f.vy += ay * d; f.x += f.vx * d; f.y += f.vy * d;
      if (Math.abs(f.vx) + Math.abs(f.vy) + Math.abs(f.tx - f.x) + Math.abs(f.ty - f.y) > .4) busy = true;
      f.e.style.transform = `translate(${f.x.toFixed(2)}px,${f.y.toFixed(2)}px) rotate(${f.r.toFixed(2)}deg)`;
    }
    if (busy) go(); else before = 0;
  };
  const go = () => { asked ||= requestAnimationFrame(frame); };

  box.addEventListener('pointermove', e => { const r = box.getBoundingClientRect(); mouse = [e.clientX - r.left, e.clientY - r.top]; go(); });
  for (const n of ['pointerleave', 'pointercancel']) box.addEventListener(n, () => { mouse = null; go(); });
  // A press throws them about once more; they find back by themselves.
  let back = 0; box.addEventListener('pointerdown', () => { if (time < 3.6) return; seed = Date.now() % 2147483646 + 1; for (const f of files) { f.u = rnd(); f.v = rnd(); f.w = rnd() - .5; } measure(); mess(); go(); clearTimeout(back); back = setTimeout(() => { order(); go(); }, 650); });
  new ResizeObserver(() => { measure(); if (!tidy) mess(); if (time >= 3.6) { const [x, y] = hand(9); cursor.style.transform = `translate(${x}px,${y}px)`; } go(); }).observe(lost);
  measure(); mess(); for (const f of files) { f.x = f.tx; f.y = f.ty; f.r = f.tr; } go();
})();
