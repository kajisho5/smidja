(() => {
  'use strict';
  const $ = s => document.querySelector(s);
  const audio = $('audio'), slider = $('#position'), play = $('#play');
  const lang = document.documentElement, notice = $('#notice');
  const online = ['https:', 'http:'].includes(location.protocol);
  const text = (ja, en) => lang.lang === 'ja' ? ja : en;
  const clock = t => Math.floor(t / 60) + ':' + String(Math.floor(t % 60)).padStart(2, '0');
  const svg = 'http://www.w3.org/2000/svg';
  // Draw the cover in the same coordinates at every display density.
  const peaks = $('.wave svg').dataset.peaks.split(',').map(Number);
  const hill = (x, center, width) => Math.exp(-(((x - center) / width) ** 2));
  for (let i = 0; i < 48; ++i) {
    const path = document.createElementNS(svg, 'path');
    const layer = Math.floor(i / 9), f = (i % 9) / 9;
    const points = [];
    for (let x = -2; x <= 502; x += 2) {
      const y = 278 + 40 * layer + 67 * f
        - 38 * hill(x, 62 + 152 * layer - f * 16, 41 + layer * 17)
        - 48 * hill(x, 354 - layer * 177 + 23 * f, 75 + layer * 9)
        + (6 + 3.5 * layer) * Math.sin(x / (31 + layer * 6) + 3.4 * layer - f * 2)
        + (i > 26 ? 22 * Math.cos(x / 68 + i * .15) : 0);
      points.push(x + ' ' + y.toFixed(1));
    }
    path.setAttribute('d', 'M' + points.join('L') + 'V510H-2Z');
    path.setAttribute('stroke', 'var(--accent)');
    path.setAttribute('fill', '#010102');
    $('#sleeve').append(path);
  }
  const bars = [];
  for (let i = 0; i < peaks.length; i += 4) {
    const h = Math.max(.4, Math.max(...peaks.slice(i, i + 4)) / 255 * 58);
    bars.push('M' + (i * 1.5 + 2) + ' ' + (60 - h) + 'v' + (2 * h));
  }
  $('#peaks').setAttribute('d', bars.join(''));
  function progress() {
    const t = audio.currentTime;
    const fraction = audio.duration ? t / audio.duration : 0;
    if (pending === null) slider.value = fraction;
    slider.setAttribute('aria-valuetext', clock(t));
    $('#current').textContent = clock(t);
    $('#elapsed rect').setAttribute('width', 720 * fraction);
  }
  let timer;
  function tick() {
    progress();
    if (!audio.paused) timer = requestAnimationFrame(tick);
  }
  function state() {
    play.classList.toggle('on', !audio.paused);
    play.setAttribute('aria-label', audio.paused ? text('再生', 'Play') : text('一時停止', 'Pause'));
    cancelAnimationFrame(timer);
    tick();
  }
  function failed() {
    notice.textContent = text('再生できません。WAVを保存してお試しください。', 'Playback failed. Please try the WAV download.');
    state();
  }
  audio.onplay = audio.onpause = audio.onended = state;
  audio.onerror = failed;
  audio.ontimeupdate = progress;
  play.onclick = () => {
    notice.replaceChildren();
    if (audio.paused) audio.play().catch(e => { if (e.name !== 'AbortError') failed(); });
    else audio.pause();
  };
  // Some static servers always return 200, even for a byte range. On
  // the first seek, use a local blob for short files on those hosts only.
  let caching = false, pending = null;
  function setPosition() {
    if (!Number.isFinite(audio.duration) || pending === null) return;
    audio.currentTime = pending * audio.duration;
    pending = null;
    progress();
  }
  async function seek() {
    if (!Number.isFinite(audio.duration) || caching) return;
    const ranges = audio.seekable;
    if (!online || audio.src.startsWith('blob:') ||
        (ranges.length && ranges.end(ranges.length - 1) > 0)) {
      setPosition();
      return;
    }
    caching = true;
    try {
      const limit = 96 * 1024 * 1024;
      if (audio.duration * 48000 * (audio.src.endsWith('mix.wav') ? 8 : 4) > limit) throw Error();
      const reply = await fetch(audio.src, {mode: 'same-origin'});
      if (!reply.ok || Number(reply.headers.get('Content-Length')) > limit) throw Error();
      const blob = await reply.blob();
      if (blob.size > limit) throw Error();
      const resume = !audio.paused;
      audio.addEventListener('loadedmetadata', () => {
        caching = false;
        setPosition();
        if (resume) audio.play().catch(failed);
      }, {once:true});
      audio.src = URL.createObjectURL(blob);
    } catch {
      caching = false;
      pending = null;
      notice.textContent = text('この配信元ではシークできません。WAVを保存してお試しください。', 'Seeking unavailable on this host. Please save the WAV.');
    }
  }
  slider.oninput = () => {
    pending = Number(slider.value);
    seek();
  };
  audio.addEventListener('loadedmetadata', () => { if (pending !== null) seek(); });
  $('#repeat').onclick = () => {
    audio.loop = !audio.loop;
    $('#repeat').setAttribute('aria-pressed', String(audio.loop));
  };
  const gain = $('#gain');
  function volume() {
    const value = audio.muted ? 0 : audio.volume;
    $('#mute').setAttribute('aria-pressed', String(!value));
    gain.value = value;
    gain.style.setProperty('--level', (100 * value) + '%');
  }
  audio.onvolumechange = volume;
  gain.oninput = () => { audio.volume = Number(gain.value); audio.muted = false; volume(); };
  $('#mute').onclick = () => {
    if (!audio.volume) { audio.volume = .5; audio.muted = false; }
    else audio.muted = !audio.muted;
    volume();
  };
  try { audio.volume = .5; } catch { gain.hidden = true; }
  if (audio.volume !== .5) gain.hidden = true;
  volume();
  const labels = Array.from(document.querySelectorAll('[data-en]')).map(el => [el, el.getAttribute('aria-label')]);
  $('#language').onclick = () => {
    lang.lang = text('en', 'ja');
    $('#language').textContent = text('EN', '日本語');
    for (const [el, ja] of labels) el.setAttribute('aria-label', text(ja, el.dataset.en));
    notice.replaceChildren();
    state();
  };
  if (!online) $('#copy').hidden = true;
  $('#copy').onclick = async () => {
    const link = new URL(location.href);
    link.search = '';
    link.hash = '';
    try {
      await navigator.clipboard.writeText(link.href);
      notice.textContent = text('リンクをコピーしました', 'Link copied');
    } catch {
      const field = document.createElement('input');
      field.readOnly = true;
      field.value = link.href;
      field.setAttribute('aria-label', text('共有リンク', 'Share link'));
      notice.replaceChildren(field);
      field.select();
    }
  };
  for (const button of [$('#recipe'), $('#info')]) {
    button.onclick = () => {
      for (const toggle of [$('#recipe'), $('#info')]) {
        toggle.setAttribute('aria-expanded', String(button === toggle));
        document.getElementById(toggle.getAttribute('aria-controls')).hidden = button !== toggle;
      }
    };
  }
  document.addEventListener('keydown', e => {
    if (e.code === 'Space' && e.target === document.body && !e.repeat) {
      e.preventDefault();
      play.click();
    }
  });
  state();
  if (audio.error) failed();
  for (const el of document.querySelectorAll('.tools,.buttons,#seek')) el.hidden = false;
  document.body.classList.add('enhanced');
  audio.controls = false;
  audio.hidden = true;
})();
