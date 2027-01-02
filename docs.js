// The contents beside a long page, made from its headings, with the part
// being read marked. Without this script the page's own list is there.
(() => {
  const main = document.querySelector('.doc main');
  const heads = [...main.querySelectorAll('h2, h3')].filter(h => !h.closest('details'));
  const parts = heads.filter(h => h.tagName === 'H2');
  if (parts.length < 2) return;
  heads.forEach((h, n) => { h.id ||= 'part-' + n; });

  const link = h => {
    const a = document.createElement('a');
    a.href = '#' + h.id;
    a.textContent = h.textContent;
    return a;
  };
  const list = document.createElement('ul');
  const rows = new Map();
  let steps;
  for (const h of heads) {
    const li = document.createElement('li');
    li.append(link(h));
    if (h.tagName === 'H2') {
      steps = undefined;
      list.append(li);
      rows.set(h, li);
    } else if (list.lastChild) {
      if (!steps) { steps = document.createElement('ul'); list.lastChild.append(steps); }
      steps.append(li);
    }
  }
  const box = document.querySelector('.toc details');
  box.append(list);
  const wide = matchMedia('(min-width: 1001px)');
  const fold = () => { box.open = wide.matches; };
  wide.addEventListener('change', fold);
  fold();
  list.addEventListener('click', e => { if (e.target.closest('a') && !wide.matches) box.open = false; });

  // the page's own list of contents, above its first part
  for (const el of main.children) {
    if (el === parts[0]) break;
    const links = [...el.querySelectorAll('a')];
    if (['OL', 'NAV', 'P'].includes(el.tagName) && links.length > 3 && links.every(a => a.getAttribute('href').startsWith('#'))) {
      el.classList.add('own-list');
      if (el.tagName === 'OL') el.previousElementSibling.classList.add('own-list');
    }
  }
  for (const t of main.querySelectorAll('table')) {
    const s = document.createElement('div');
    s.className = 'scroll';
    t.replaceWith(s);
    s.append(t);
  }

  const mark = () => {
    const read = heads.filter(h => h.getBoundingClientRect().top < 140);
    const end = innerHeight + scrollY >= document.body.scrollHeight - 2;
    const here = end ? heads.at(-1) : read.at(-1);
    const part = end ? parts.at(-1) : read.filter(h => h.tagName === 'H2').at(-1);
    for (const [h, li] of rows) li.classList.toggle('now', h === part);
    for (const a of list.querySelectorAll('ul a')) a.classList.toggle('here', here && a.hash === '#' + here.id);
    const now = part && rows.get(part);
    const side = box.parentElement;
    if (now && wide.matches) {
      const r = now.getBoundingClientRect(), s = side.getBoundingClientRect();
      if (r.top < s.top || r.bottom > s.bottom) side.scrollTop += r.top - s.top - 40;
    }
  };
  let waiting = false;
  addEventListener('scroll', () => {
    if (waiting) return;
    waiting = true;
    requestAnimationFrame(() => { waiting = false; mark(); });
  }, { passive: true });
  mark();
})();
