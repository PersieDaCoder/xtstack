/* XTStack PR review redesign prototype — interactions and diff rendering. */
const $ = (sel, root = document) => root.querySelector(sel);
const $$ = (sel, root = document) => [...root.querySelectorAll(sel)];
const escapeHtml = (s) => s.replace(/&/g, '&amp;').replace(/</g, '&lt;').replace(/>/g, '&gt;');

const state = {
  tab: 'overview',
  theme: 'dark',
  selected: 'src/services/birthday/birthday.v2.ts',
  viewed: new Set(),
  collapsed: new Set(),
  query: '',
  unreadOnly: false,
  diff: 'unified',
  vote: 'none',
  reviewOpen: false,
  evidenceOpen: false,
  draftCount: 0,
  submitted: false,
};

/* ── File tree ─────────────────────────────────────────────────────────── */
const GROUPS = [
  { id: 'src/api/v2/ids', label: 'src/api/v2/ids' },
  { id: 'src/services', label: 'src/services' },
];

function groupOf(path) {
  for (const g of GROUPS) {
    if (path.startsWith(g.id + '/')) return { group: g.id, rel: path.slice(g.id.length + 1) };
  }
  return { group: '', rel: path };
}

function baseOf(path) {
  const i = path.lastIndexOf('/');
  return i === -1 ? path : path.slice(i + 1);
}

function dirOf(path) {
  const i = path.lastIndexOf('/');
  return i === -1 ? '' : path.slice(0, i + 1);
}

function renderTree() {
  const list = $('#treeList');
  const query = state.query.trim().toLowerCase();
  const visiblePaths = new Set();
  let html = '';
  for (const group of GROUPS) {
    const files = FILES.filter((f) => groupOf(f.path).group === group.id);
    const shown = files.filter((f) => {
      if (query && !f.path.toLowerCase().includes(query)) return false;
      if (state.unreadOnly && state.viewed.has(f.path)) return false;
      return true;
    });
    if (!shown.length) continue;
    const collapsed = state.collapsed.has(group.id);
    html += `<div class="tree-group ${collapsed ? 'collapsed' : ''}" data-group="${group.id}">`;
    html += `<button class="tree-group-head" data-group-toggle="${group.id}" aria-expanded="${!collapsed}"><svg class="i"><use href="#i-chev-down"/></svg><span>${escapeHtml(group.label)}</span><span class="count">${files.length}</span></button>`;
    for (const f of shown) {
      visiblePaths.add(f.path);
      const viewed = state.viewed.has(f.path);
      const selected = state.selected === f.path;
      const stats = `${f.added ? `<span class="stat-add">+${f.added}</span>` : ''}${f.removed ? `<span class="stat-del">−${f.removed}</span>` : ''}`;
      html += `<button class="file-row ${selected ? 'selected' : ''} ${viewed ? 'viewed' : ''}" data-path="${escapeHtml(f.path)}" title="${escapeHtml(f.path)}">`;
      html += `<span class="file-check" role="checkbox" aria-checked="${viewed}" aria-label="Mark ${escapeHtml(baseOf(f.path))} read"><svg class="i"><use href="#i-check"/></svg></span>`;
      html += `<span class="file-name">${escapeHtml(baseOf(f.path))}</span>`;
      html += `<span class="file-stats">${stats}</span>`;
      html += '</button>';
    }
    html += '</div>';
  }
  list.innerHTML = html;
  const none = !html;
  $('#treeEmpty').style.display = none ? 'block' : 'none';
  const n = state.viewed.size;
  $('#readCount').textContent = String(n);
  renderReadBar(n);
}

function renderReadBar(n) {
  const bar = $('#readBar');
  if (!bar) return;
  if (bar.children.length !== FILES.length) {
    bar.innerHTML = FILES.map(() => '<i></i>').join('');
  }
  [...bar.children].forEach((tick, i) => tick.classList.toggle('on', i < n));
}

/* ── Diff ──────────────────────────────────────────────────────────────── */
function highlight(code) {
  const re = /(\/\/[^\n]*|\/\*[\s\S]*?\*\/)|(`(?:\\[\s\S]|[^`\\])*`|'(?:\\.|[^'\\])*'|"(?:\\.|[^"\\])*")|\b(import|from|export|default|const|let|var|type|interface|function|async|await|return|if|else|throw|new|class|extends|for|of|in|try|catch|as|null|undefined|true|false|void|number|string|boolean|unknown|Promise)\b|(\b\d[\d_]*(?:\.\d+)?\b)/g;
  let out = '';
  let last = 0;
  let m;
  while ((m = re.exec(code))) {
    out += escapeHtml(code.slice(last, m.index));
    if (m[1]) out += `<span class="tok-com">${escapeHtml(m[0])}</span>`;
    else if (m[2]) out += `<span class="tok-str">${escapeHtml(m[0])}</span>`;
    else if (m[3]) out += `<span class="tok-kw">${escapeHtml(m[0])}</span>`;
    else if (m[4]) out += `<span class="tok-num">${escapeHtml(m[0])}</span>`;
    last = m.index + m[0].length;
  }
  out += escapeHtml(code.slice(last));
  return out;
}

function splitRows(rows) {
  const out = [];
  let i = 0;
  while (i < rows.length) {
    const r = rows[i];
    if (r.t === 'hunk') {
      out.push({ hunk: r.text });
      i += 1;
      continue;
    }
    if (r.t === 'ctx') {
      out.push({ old: r, fresh: r });
      i += 1;
      continue;
    }
    const dels = [];
    const adds = [];
    while (i < rows.length && rows[i].t === 'del') dels.push(rows[i++]);
    while (i < rows.length && rows[i].t === 'add') adds.push(rows[i++]);
    const n = Math.max(dels.length, adds.length);
    for (let k = 0; k < n; k += 1) out.push({ old: dels[k], fresh: adds[k] });
  }
  return out;
}

function renderUnified(file) {
  let html = '';
  for (const r of file.rows) {
    if (r.t === 'hunk') {
      html += `<tr class="hunk"><td colspan="4">${escapeHtml(r.text)}</td></tr>`;
      continue;
    }
    html += `<tr class="${r.t}">`;
    html += `<td class="ln old">${r.old ?? ''}</td>`;
    html += `<td class="ln new">${r.new ?? ''}</td>`;
    html += `<td class="code">${highlight(r.text)}</td>`;
    const line = r.new ?? r.old;
    html += `<td class="line-act"><button title="Comment on line ${line}" aria-label="Comment on line ${line}">+</button></td>`;
    html += '</tr>';
  }
  return `<table class="diff-table" aria-label="Unified diff"><tbody>${html}</tbody></table>`;
}

function renderSplit(file) {
  let html = '';
  for (const row of splitRows(file.rows)) {
    if (row.hunk !== undefined) {
      html += `<tr class="hunk"><td colspan="2">${escapeHtml(row.hunk)}</td></tr>`;
      continue;
    }
    const side = (cell, kind) => {
      if (!cell) return `<td class="side ${kind === 'old' ? 'del' : 'add'} empty"><div class="srow"><span class="lnum"></span><span class="stext"></span></div></td>`;
      const cls = cell.t === 'ctx' ? 'ctx' : kind === 'old' ? 'del' : 'add';
      const num = kind === 'old' ? (cell.old ?? '') : (cell.new ?? '');
      return `<td class="side ${cls}"><div class="srow"><span class="lnum">${num}</span><span class="stext">${highlight(cell.text)}</span></div></td>`;
    };
    html += `<tr>${side(row.old, 'old')}${side(row.fresh, 'new')}</tr>`;
  }
  return `<table class="split-table" aria-label="Split diff"><tbody>${html}</tbody></table>`;
}

function renderDiff() {
  const file = FILES.find((f) => f.path === state.selected) || FILES[0];
  const dir = dirOf(file.path);
  const base = baseOf(file.path);
  $('#diffDir').textContent = dir;
  $('#diffBase').textContent = base;
  $('#diffStatus').textContent = file.status;
  $('#diffStatus').className = `diff-status ${file.status.toLowerCase()}`;
  $('#diffStats').innerHTML = `${file.added ? `<span class="stat-add">+${file.added}</span>` : ''}${file.removed ? `<span class="stat-del">−${file.removed}</span>` : ''}`;
  const idx = FILES.findIndex((f) => f.path === file.path);
  $('#diffPos').textContent = `${idx + 1} of ${FILES.length}`;
  const viewed = state.viewed.has(file.path);
  const mr = $('#markRead');
  mr.classList.toggle('on', viewed);
  mr.querySelector('span').textContent = viewed ? 'Read' : 'Mark read';
  mr.setAttribute('aria-pressed', String(viewed));
  const scroll = $('#diffScroll');
  scroll.innerHTML = (state.diff === 'unified' ? renderUnified(file) : renderSplit(file)) + '<div class="diff-end" id="diffEnd"></div>';
  $('#diffEnd').textContent = `End of file · ${idx + 1} of ${FILES.length}`;
  scroll.scrollTop = 0;
}

function selectFile(path) {
  state.selected = path;
  renderTree();
  renderDiff();
}

function ensureSelectedVisible() {
  const row = $(`.file-row[data-path="${CSS.escape(state.selected)}"]`);
  if (row && row.scrollIntoView) row.scrollIntoView({ block: 'nearest' });
}

/* ── Tabs / theme ─────────────────────────────────────────────────────── */
function setTab(tab) {
  state.tab = tab;
  document.body.dataset.tab = tab;
  $$('.tab').forEach((b) => {
    const on = b.dataset.tab === tab;
    b.classList.toggle('active', on);
    b.setAttribute('aria-selected', String(on));
  });
  $$('.screen').forEach((s) => s.classList.toggle('active', s.dataset.screen === tab));
  const scroll = $('#bodyScroll');
  scroll.scrollTop = 0;
  if (tab === 'files') {
    renderTree();
    renderDiff();
  }
}

function syncThemeButton() {
  const btn = $('#themeBtn');
  if (!btn) return;
  const dark = state.theme === 'dark';
  btn.innerHTML = `<svg class="i"><use href="#${dark ? 'i-sun' : 'i-moon'}"/></svg>`;
  btn.title = dark ? 'Switch to daylight' : 'Switch to night';
  btn.setAttribute('aria-label', btn.title);
}

function setTheme(theme) {
  state.theme = theme === 'light' ? 'light' : 'dark';
  document.documentElement.dataset.theme = state.theme;
  syncThemeButton();
}

/* ── Overview interactions ────────────────────────────────────────────── */
function expandReview(open = !state.reviewOpen) {
  state.reviewOpen = open;
  const detail = $('#reviewDetail');
  detail.hidden = !open;
  const btn = $('#reviewToggle');
  btn.classList.toggle('open', open);
  btn.setAttribute('aria-expanded', String(open));
  btn.querySelector('span').textContent = open ? 'Hide full review' : 'Read full review';
}

function expandEvidence(open = !state.evidenceOpen) {
  state.evidenceOpen = open;
  $('#evidenceDetail').hidden = !open;
  const btn = $('#evidenceToggle');
  btn.classList.toggle('open', open);
  btn.setAttribute('aria-expanded', String(open));
  btn.title = open ? 'Hide evidence' : 'Show evidence';
}

function expandDescription(open) {
  const card = $('#descCard');
  const next = open ?? !card.classList.contains('open');
  card.classList.toggle('open', next);
  const btn = $('#descToggle');
  btn.classList.toggle('open', next);
  btn.setAttribute('aria-expanded', String(next));
  btn.querySelector('span').textContent = next ? 'Hide full description' : 'Show full description';
}

/* ── Review bar ───────────────────────────────────────────────────────── */
const VOTE_HINTS = {
  none: 'Add a comment or choose a vote to submit',
  approve: 'Approving this pull request',
  suggestions: 'Approving with suggestions',
  wait: 'Marking this review as waiting',
  reject: 'Requesting changes',
};
const VOTE_CLASS = { none: '', approve: 'v-approve', suggestions: 'v-approve', wait: 'v-wait', reject: 'v-reject' };
const VOTE_DOT = { none: '', approve: 'green', suggestions: 'green', wait: 'amber', reject: 'red' };

function closeMenus() {
  $('#voteMenu').hidden = true;
  $('#voteBtn').setAttribute('aria-expanded', 'false');
  $('#moreMenu').hidden = true;
  $('#moreBtn').setAttribute('aria-expanded', 'false');
}

function syncSubmitState() {
  const n = state.draftCount;
  const voted = state.vote !== 'none';
  const submit = $('#submitReview');
  submit.disabled = state.submitted || (!voted && n === 0);
  const drafts = `${n} draft comment${n === 1 ? '' : 's'}`;
  const hint = !voted && n === 0
    ? VOTE_HINTS.none
    : !voted
      ? `${drafts} ready to submit`
      : n === 0
        ? VOTE_HINTS[state.vote]
        : `${VOTE_HINTS[state.vote]} · ${drafts}`;
  $('#submitHint').textContent = hint;
}

function setVote(vote) {
  if (!(vote in VOTE_HINTS)) return;
  state.vote = vote;
  const btn = $('#voteBtn');
  btn.className = `vote-btn ${VOTE_CLASS[vote]}`.trim();
  $('#voteLabel').textContent = vote === 'none' ? 'No vote' : vote === 'suggestions' ? 'Approve with suggestions' : vote === 'wait' ? 'Waiting' : vote === 'reject' ? 'Reject' : 'Approve';
  $$('#voteMenu .menu-item').forEach((item) => {
    const on = item.dataset.vote === vote;
    item.querySelector('.check').hidden = !on;
  });
  syncSubmitState();
  // Keep the reviewer cards in the rail in sync.
  $$('.vote-state').forEach((el) => {
    el.innerHTML = `<span class="v-dot ${VOTE_DOT[vote]}"></span>${vote === 'none' ? 'No vote' : $('#voteLabel').textContent}`;
  });
}

function setup() {
  // Tabs
  $$('.tab').forEach((b) => b.addEventListener('click', () => setTab(b.dataset.tab)));

  // Global close for menus
  document.addEventListener('click', (e) => {
    if (!e.target.closest('.vote-wrap')) {
      $('#voteMenu').hidden = true;
      $('#voteBtn').setAttribute('aria-expanded', 'false');
    }
    if (!e.target.closest('#moreBtn') && !e.target.closest('#moreMenu')) {
      $('#moreMenu').hidden = true;
      $('#moreBtn').setAttribute('aria-expanded', 'false');
    }
  });

  // Copy link / More menu
  $('#copyLink').addEventListener('click', () => {
    const btn = $('#copyLink');
    const old = btn.innerHTML;
    btn.innerHTML = '<svg class="i"><use href="#i-check"/></svg>';
    btn.classList.add('active');
    setTimeout(() => {
      btn.innerHTML = old;
      btn.classList.remove('active');
    }, 1400);
  });
  $('#moreBtn').addEventListener('click', (e) => {
    e.stopPropagation();
    const menu = $('#moreMenu');
    menu.hidden = !menu.hidden;
    $('#moreBtn').setAttribute('aria-expanded', String(!menu.hidden));
  });
  $$('#moreMenu .menu-item').forEach((item) => item.addEventListener('click', closeMenus));

  // Review summary
  $('#reviewToggle').addEventListener('click', () => expandReview());
  // Evidence thread
  $('#evidenceToggle').addEventListener('click', () => expandEvidence());
  $('#viewEvidence').addEventListener('click', () => {
    expandEvidence(true);
    $('#evidenceCard').scrollIntoView({ behavior: 'smooth', block: 'center' });
  });

  // Description
  $('#descToggle').addEventListener('click', () => expandDescription());

  // Conversation -> comment
  $('#jumpComposer').addEventListener('click', () => {
    $('#composerCard').scrollIntoView({ block: 'center' });
    $('#composerInput').focus();
  });

  // Right rail links
  $('#viewActivityFromChecks').addEventListener('click', () => setTab('activity'));
  $('#addReviewer').addEventListener('click', () => {
    const btn = $('#addReviewer');
    btn.textContent = 'Search…';
    btn.disabled = true;
    setTimeout(() => {
      btn.innerHTML = '<svg class="i"><use href="#i-plus"/></svg>Add';
      btn.disabled = false;
    }, 900);
  });
  $('#checksRefresh').addEventListener('click', () => {
    const btn = $('#checksRefresh');
    btn.classList.add('active');
    setTimeout(() => btn.classList.remove('active'), 600);
  });

  // Activity links
  $('#sinceMineActivity').addEventListener('click', () => setTab('files'));
  $('#activityOpenReview').addEventListener('click', (e) => {
    e.preventDefault();
    setTab('overview');
    setTimeout(() => $('#reviewCard').scrollIntoView({ behavior: 'smooth', block: 'start' }), 50);
  });

  // Composer
  const input = $('#composerInput');
  const commentBtn = $('#commentBtn');
  function syncComment() {
    commentBtn.disabled = !input.value.trim();
    input.style.height = 'auto';
    input.style.height = `${Math.min(input.scrollHeight, 120)}px`;
  }
  input.addEventListener('input', syncComment);
  input.addEventListener('keydown', (e) => {
    if (e.key === 'Enter' && (e.metaKey || e.ctrlKey)) {
      e.preventDefault();
      if (!commentBtn.disabled) commentBtn.click();
    }
  });
  commentBtn.addEventListener('click', () => {
    const text = input.value.trim();
    if (!text) return;
    const el = document.createElement('article');
    el.className = 'card thread-card posted-comment';
    el.innerHTML = `
      <div class="thread-head">
        <div class="thread-avatar-wrap"><span class="avatar sm av-v">VT</span></div>
        <div class="thread-who"><div class="thread-line1"><span class="author">Veronica Thomas</span><span class="thread-tag thread-tag-blue">Comment</span><span class="thread-verb">opened this thread</span><span class="thread-time">Just now</span></div></div>
        <div class="thread-head-right"><span class="pill pill-neutral">Draft</span></div>
      </div>
      <div class="thread-body"><div class="prose">${escapeHtml(text).replace(/\n/g, '<br>')}</div></div>`;
    $('#postedComments').appendChild(el);
    state.draftCount += 1;
    $('#draftLabel').textContent = `${state.draftCount} draft comment${state.draftCount === 1 ? '' : 's'}`;
    syncSubmitState();
    input.value = '';
    syncComment();
    input.focus();
    el.scrollIntoView({ behavior: 'smooth', block: 'nearest' });
  });

  // Review bar
  $('#voteBtn').addEventListener('click', (e) => {
    e.stopPropagation();
    const menu = $('#voteMenu');
    menu.hidden = !menu.hidden;
    $('#voteBtn').setAttribute('aria-expanded', String(!menu.hidden));
  });
  $$('#voteMenu .menu-item').forEach((item) => item.addEventListener('click', () => {
    setVote(item.dataset.vote);
    closeMenus();
  }));
  $('#submitReview').addEventListener('click', () => {
    const btn = $('#submitReview');
    state.submitted = true;
    syncSubmitState();
    btn.innerHTML = 'Submitted <svg class="i"><use href="#i-check"/></svg>';
    $('#submitHint').textContent = 'Review submitted (prototype only)';
  });
  $('#themeBtn').addEventListener('click', () => setTheme(state.theme === 'dark' ? 'light' : 'dark'));
  $('.draft-link').addEventListener('click', () => {
    $('#composerCard').scrollIntoView({ block: 'center' });
    $('#composerInput').focus();
  });

  // Files toolbar
  $$('.seg [data-diff]').forEach((b) => b.addEventListener('click', () => {
    state.diff = b.dataset.diff;
    $$('.seg [data-diff]').forEach((x) => x.classList.toggle('active', x === b));
    renderDiff();
  }));
  $('#sinceMine').addEventListener('click', () => {
    // The prototype only shows the "all changes" state; flash the control as feedback.
    const btn = $('#sinceMine');
    btn.classList.add('active');
    setTimeout(() => btn.classList.remove('active'), 700);
  });

  // Tree / file delegation
  $('#treeList').addEventListener('click', (e) => {
    const toggle = e.target.closest('[data-group-toggle]');
    if (toggle) {
      const id = toggle.dataset.groupToggle;
      if (state.collapsed.has(id)) state.collapsed.delete(id); else state.collapsed.add(id);
      renderTree();
      return;
    }
    const row = e.target.closest('.file-row');
    if (!row) return;
    const path = row.dataset.path;
    if (e.target.closest('.file-check')) {
      if (state.viewed.has(path)) state.viewed.delete(path); else state.viewed.add(path);
      renderTree();
      renderDiff();
      return;
    }
    selectFile(path);
  });
  $('#fileFilter').addEventListener('input', (e) => {
    state.query = e.target.value;
    renderTree();
  });
  $('#unreadOnly').addEventListener('click', () => {
    state.unreadOnly = !state.unreadOnly;
    $('#unreadOnly').classList.toggle('on', state.unreadOnly);
    $('#unreadOnly').setAttribute('aria-pressed', String(state.unreadOnly));
    renderTree();
    if (!$(`.file-row[data-path="${CSS.escape(state.selected)}"]`)) {
      const first = $('#treeList .file-row');
      if (first) selectFile(first.dataset.path);
    }
  });
  $('#markRead').addEventListener('click', () => {
    if (state.viewed.has(state.selected)) state.viewed.delete(state.selected); else state.viewed.add(state.selected);
    renderTree();
    renderDiff();
  });
  $('#prevFile').addEventListener('click', () => {
    const i = FILES.findIndex((f) => f.path === state.selected);
    selectFile(FILES[(i - 1 + FILES.length) % FILES.length].path);
    ensureSelectedVisible();
  });
  $('#nextFile').addEventListener('click', () => {
    const i = FILES.findIndex((f) => f.path === state.selected);
    selectFile(FILES[(i + 1) % FILES.length].path);
    ensureSelectedVisible();
  });

  // URL params: ?tab=files&theme=light&review=open&evidence=open
  syncSubmitState();
  syncThemeButton();
  const params = new URLSearchParams(location.search);
  if (params.get('theme') === 'light') setTheme('light');
  if (params.get('tab')) setTab(params.get('tab'));
  if (params.get('review') === 'open') expandReview(true);
  if (params.get('evidence') === 'open') expandEvidence(true);
  if (params.get('description') === 'open') expandDescription(true);
  if (params.get('file')) {
    const f = FILES.find((x) => x.path === params.get('file'));
    if (f) selectFile(f.path);
  } else {
    renderTree();
    renderDiff();
  }
}

window.proto = {
  setTab,
  setTheme,
  expandReview,
  expandEvidence,
  expandDescription,
  setVote,
  selectFile,
  state,
  files: () => FILES,
};

setup();
