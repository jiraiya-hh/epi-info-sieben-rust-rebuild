/* season.js: Christmas and New Year dressing, switched on by the date.
 *
 * Active 15 December to 6 January (visitor's local date):
 *   - gentle falling snow (off when the visitor prefers reduced motion)
 *   - a Santa hat on one picture (data-hat="<css selector>")
 *   - a one-line greeting after one element (data-greet-after="<css selector>")
 *       15-27 Dec: Christmas greeting; 28 Dec - 6 Jan: New Year greeting
 *   - a small snowflake button, bottom right, turns the snow off/on (remembered)
 *
 * Preview any day with ?season=xmas, ?season=newyear or ?season=off.
 * Greeting language: data-lang="en" (default) or "my".
 */
(function () {
  'use strict';
  var me = document.currentScript;
  var cfg = me ? me.dataset : {};
  var KEY = 'season-snow-off';

  function phase() {
    var q = (location.search.match(/[?&]season=(\w+)/) || [])[1];
    if (q === 'off' || q === 'xmas' || q === 'newyear') return q === 'off' ? null : q;
    var d = new Date(), m = d.getMonth() + 1, day = d.getDate();
    if (m === 12 && day >= 15 && day <= 27) return 'xmas';
    if ((m === 12 && day >= 28) || (m === 1 && day <= 6)) return 'newyear';
    return null;
  }

  var p = phase();
  if (!p) return;

  // New Year greets the year that is starting (Dec 28 -> next year).
  var now = new Date();
  var year = now.getMonth() === 11 ? now.getFullYear() + 1 : now.getFullYear();
  var MY_DIGITS = '၀၁၂၃၄၅၆၇၈၉';
  function myNum(n) { return String(n).replace(/\d/g, function (c) { return MY_DIGITS[c]; }); }
  var GREET = {
    en: { xmas: 'Merry Christmas', newyear: 'Happy New Year ' + year },
    my: { xmas: 'ပျော်ရွှင်ဖွယ် ခရစ္စမတ်', newyear: 'မင်္ဂလာ နှစ်သစ် ' + myNum(year) }
  };

  var css = document.createElement('style');
  css.textContent =
    '.season-hatwrap{position:relative;display:inline-block;line-height:0}' +
    '.season-hatwrap.block{display:block;width:fit-content;margin-left:auto;margin-right:auto}' +
    '.season-hat{position:absolute;pointer-events:none;z-index:2;width:62%;top:-34%;right:-18%;' +
      'transform:rotate(18deg);filter:drop-shadow(0 2px 3px rgba(0,0,0,.18))}' +
    '.season-greet{margin:.35rem 0 0;font-size:.9rem;letter-spacing:.02em;color:#b23a3a;opacity:.9}' +
    ':root[data-theme="dark"] .season-greet{color:#e88a8a}' +
    '@media (prefers-color-scheme:dark){:root:not([data-theme="light"]) .season-greet{color:#e88a8a}}' +
    '.season-snow{position:fixed;inset:0;width:100%;height:100%;pointer-events:none;z-index:9998}' +
    '.season-toggle{position:fixed;right:14px;bottom:14px;z-index:9999;width:34px;height:34px;' +
      'border-radius:50%;border:1px solid rgba(127,127,127,.35);background:rgba(127,127,127,.12);' +
      'font-size:17px;line-height:1;cursor:pointer;opacity:.65;backdrop-filter:blur(4px)}' +
    '.season-toggle:hover{opacity:1}.season-toggle.off{filter:grayscale(1);opacity:.4}';
  document.head.appendChild(css);

  var HAT = '<svg class="season-hat" viewBox="0 0 100 90" aria-hidden="true">' +
    '<path d="M14 70 C22 38 44 10 74 12 C86 13 92 26 90 40 C84 30 76 28 70 34 C64 44 64 58 66 70 Z" fill="#c8102e"/>' +
    '<path d="M74 12 C86 13 92 26 90 40 C86 33 80 31 75 33 Z" fill="#9e0c24" opacity=".55"/>' +
    '<rect x="6" y="64" width="68" height="17" rx="8.5" fill="#fbfbf8"/>' +
    '<circle cx="90" cy="44" r="9" fill="#fbfbf8"/></svg>';

  function ready(fn) {
    if (document.readyState !== 'loading') fn();
    else document.addEventListener('DOMContentLoaded', fn);
  }

  ready(function () {
    // Hat
    var target = cfg.hat && document.querySelector(cfg.hat);
    if (target) {
      var wrap = document.createElement('span');
      var display = getComputedStyle(target).display;
      wrap.className = 'season-hatwrap' + (display === 'inline' || display === 'inline-block' ? '' : ' block');
      target.parentNode.insertBefore(wrap, target);
      wrap.appendChild(target);
      wrap.insertAdjacentHTML('beforeend', HAT);
    }

    // Greeting
    var after = cfg.greetAfter && document.querySelector(cfg.greetAfter);
    if (after) {
      var g = document.createElement('p');
      g.className = 'season-greet';
      g.textContent = (GREET[cfg.lang] || GREET.en)[p];
      after.insertAdjacentElement('afterend', g);
    }

    // Snow
    if (matchMedia('(prefers-reduced-motion: reduce)').matches) return;
    var btn = document.createElement('button');
    btn.className = 'season-toggle';
    btn.type = 'button';
    btn.textContent = '❄';
    document.body.appendChild(btn);

    var canvas = null, ctx, flakes = [], raf = 0, w = 0, h = 0, dpr = 1;

    function dark() {
      var t = document.documentElement.dataset.theme;
      return t ? t === 'dark' : matchMedia('(prefers-color-scheme: dark)').matches;
    }
    function size() {
      dpr = Math.min(window.devicePixelRatio || 1, 2);
      w = innerWidth; h = innerHeight;
      canvas.width = w * dpr; canvas.height = h * dpr;
      ctx.setTransform(dpr, 0, 0, dpr, 0, 0);
      var want = Math.round(Math.min(90, w / 14));
      while (flakes.length < want) flakes.push(flake(true));
      flakes.length = want;
    }
    function flake(anywhere) {
      var r = 1 + Math.random() * 2.6;
      return { x: Math.random() * w, y: anywhere ? Math.random() * h : -6, r: r,
        vy: 0.25 + r * 0.22, sway: Math.random() * 6.28, a: 0.45 + Math.random() * 0.45 };
    }
    function frame() {
      ctx.clearRect(0, 0, w, h);
      ctx.fillStyle = dark() ? '#ffffff' : '#9fb8d0';
      for (var i = 0; i < flakes.length; i++) {
        var f = flakes[i];
        f.sway += 0.012;
        f.y += f.vy;
        f.x += Math.sin(f.sway) * 0.35;
        if (f.y > h + 6) { flakes[i] = flake(false); continue; }
        ctx.globalAlpha = f.a;
        ctx.beginPath(); ctx.arc(f.x, f.y, f.r, 0, 6.2832); ctx.fill();
      }
      raf = requestAnimationFrame(frame);
    }
    function start() {
      if (canvas) return;
      canvas = document.createElement('canvas');
      canvas.className = 'season-snow';
      canvas.setAttribute('aria-hidden', 'true');
      document.body.appendChild(canvas);
      ctx = canvas.getContext('2d');
      size();
      raf = requestAnimationFrame(frame);
      btn.classList.remove('off');
      btn.title = btn.ariaLabel = 'Turn snow off';
    }
    function stop() {
      cancelAnimationFrame(raf);
      if (canvas) canvas.remove();
      canvas = null; flakes = [];
      btn.classList.add('off');
      btn.title = btn.ariaLabel = 'Turn snow on';
    }
    function isOff() { try { return localStorage.getItem(KEY) === '1'; } catch (e) { return false; } }

    btn.addEventListener('click', function () {
      var off = !!canvas;
      try { off ? localStorage.setItem(KEY, '1') : localStorage.removeItem(KEY); } catch (e) {}
      off ? stop() : start();
    });
    addEventListener('resize', function () { if (canvas) size(); });
    document.addEventListener('visibilitychange', function () {
      if (!canvas) return;
      cancelAnimationFrame(raf);
      if (!document.hidden) raf = requestAnimationFrame(frame);
    });

    isOff() ? stop() : start();
  });
})();
