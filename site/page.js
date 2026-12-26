// The address for questions, once it is set in links.js.
(() => { const c = (window.OPENFALL_LINKS || {}).contact; if (typeof c === 'string' && /^[^\s@]+@[^\s@]+$/.test(c)) for (const e of document.querySelectorAll('[data-contact]')) { const a = document.createElement('a'); a.href = 'mailto:' + c; a.textContent = c; e.append('Questions: ', a); e.hidden = false; } })();
