const { invoke } = window.__TAURI__.core;
document.getElementById('close').onclick = () => window.__TAURI__.window.getCurrentWindow().close();

const POLL = 5 * 60_000, MAX_WAIT = 30 * 60_000; // Claude refuses frequent checks (HTTP 429)
const LABELS = { five_hour: '5-hour', seven_day: 'Weekly', seven_day_opus: 'Weekly · Opus', seven_day_sonnet: 'Weekly · Sonnet' };

function el(tag, cls, text) {
  const e = document.createElement(tag);
  if (cls) e.className = cls;
  if (text != null) e.textContent = text;
  return e;
}

function duration(ms) {
  const m = Math.floor(ms / 6e4), h = Math.floor(m / 60);
  return h >= 24 ? `${Math.floor(h / 24)}d ${h % 24}h` : h ? `${h}h ${m % 60}m` : m ? `${m}m` : '<1m';
}

function limitRow(key, v) {
  const pct = Math.max(0, Math.min(100, Math.round(v.utilization)));
  const label = LABELS[key] || key.replace(/_/g, ' ');
  const bar = el('progress');
  bar.max = 100;
  bar.value = pct;
  bar.setAttribute('aria-label', `${label} limit`);
  bar.style.setProperty('--c', pct >= 90 ? '#ff5f57' : pct >= 70 ? '#ffbd2e' : '#30d158');
  const left = new Date(v.resets_at) - Date.now();
  const row = el('div', 'limit');
  const top = el('div', 'row');
  top.append(el('span', null, label), el('span', null, `${pct}%`));
  row.append(top, bar, el('div', 'muted', left > 0 ? `resets in ${duration(left)}` : v.resets_at ? 'has reset since the last check' : ''));
  return row;
}

// Saved between runs, so reopening the widget doesn't send another request.
const usage = JSON.parse(localStorage.getItem('usage')) || { wait: POLL, next: 0 };

async function refreshUsage() {
  usage.next = Date.now() + usage.wait; // the request can outlast a tick
  let limited = false;
  try {
    const data = await invoke('get_usage');
    Object.assign(usage, { data, at: Date.now(), wait: POLL, error: null });
  } catch (e) {
    usage.error = String(e);
    limited = usage.error.includes('HTTP 429');
    usage.wait = limited ? Math.min(usage.wait * 2, MAX_WAIT) : POLL;
  }
  usage.next = Date.now() + usage.wait;
  // Other errors (signed out, offline) aren't saved, so reopening the widget retries at once.
  if (!usage.error || limited) localStorage.setItem('usage', JSON.stringify(usage));
}

function renderUsage() {
  const rows = Object.entries(usage.data || {})
    .filter(([, v]) => v && typeof v.utilization === 'number')
    .map(([k, v]) => limitRow(k, v));
  if (usage.error) {
    const message = usage.error.includes('HTTP 429') ? 'Claude is limiting how often usage can be checked.' : usage.error;
    const next = `Next try in ${duration(usage.next - Date.now())}.`;
    rows.push(el('p', 'err', usage.data ? `${message} Numbers are from ${duration(Date.now() - usage.at)} ago. ${next}` : `${message} ${next}`));
  } else if (!rows.length) {
    rows.push(el('p', 'muted', usage.data ? 'No limits reported.' : 'Loading…'));
  }
  document.getElementById('usage').replaceChildren(...rows);
}

async function tick() {
  renderUsage();
  if (Date.now() >= usage.next) {
    await refreshUsage();
    renderUsage();
  }
}

async function refreshAgents() {
  const list = document.getElementById('agents');
  try {
    const agents = await invoke('get_agents');
    list.replaceChildren(...(agents.length ? agents.map(a => {
      const li = el('li');
      li.append(
        el('div', null, a.task || '(no description)'),
        el('div', 'muted', [a.type, a.session, a.seconds != null && duration(a.seconds * 1000)].filter(Boolean).join(' · '))
      );
      return li;
    }) : [el('li', 'muted', 'No agents running')]));
  } catch (e) {
    list.replaceChildren(el('li', 'err', String(e)));
  }
}

tick();
refreshAgents();
setInterval(tick, 60_000);
setInterval(refreshAgents, 3_000);
