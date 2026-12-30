import {
  COL,
  ACCOUNT_COLUMNS,
  TABS,
  DEFAULT_HIDDEN,
  EXTERNAL,
  WAIT_REASONS,
  BLACKLIST_REASONS
} from './constants.js';
const $ = (id) => document.getElementById(id);
const asArray = (x) => (Array.isArray(x) ? x : []);
const str = (x) => (x == null ? '' : String(x));
const esc = (x) =>
  str(x).replace(
    /[&<>"']/g,
    (c) => ({ '&': '&amp;', '<': '&lt;', '>': '&gt;', '"': '&quot;', "'": '&#39;' })[c]
  );
const nfmt = (n) => Number(n || 0).toLocaleString();
const unique = (v) => [...new Set(v.filter(Boolean))];
const SITE_TABS = new Set(['missing', 'other', 'taken']);
const QUIVER_TABS = new Set(['quiver', 'qdown']);
const DOWN = new Set(['gone', 'blocked', 'disabled', 'unreachable']);
const LABELS = {
  gone: 'gone',
  blocked: 'blocked (DMCA)',
  disabled: 'disabled',
  unreachable: 'unreachable',
  archived: 'archived',
  moved: 'moved',
  ok: 'ok',
  suspect: ''
};
const TITLES = { ...Object.fromEntries(Object.entries(TABS).map(([k, v]) => [k, v[0]])), log: 'Log' };
const DESCRIPTIONS = {
  missing: 'Projects on supported hosts that Quiver has not listed',
  other: 'Projects on sites Quiver does not support yet',
  taken: 'Repositories reported gone, blocked, disabled or unreachable',
  waiting: 'Projects to revisit when they are ready',
  blacklist: 'Projects intentionally excluded from the catalog',
  linked: 'Projects manually associated with an existing Quiver app',
  quiver: 'The current Quiver catalog and source overlap',
  twitter: 'Followed accounts and the project links in their posts',
  qdown: 'Live Quiver apps with taken-down repositories',
  log: 'Source refreshes, link checks and diagnostics'
};
const ICONS = {
  missing: '◈',
  other: '◇',
  taken: '⚠',
  waiting: '◷',
  blacklist: '⊘',
  linked: '↔',
  quiver: '✓',
  qdown: '⚠',
  twitter: '𝕏',
  log: '≡'
};
const ROW_H = 32;
let snapshot = {
  rows: [],
  quiver: [],
  settings: {},
  stats: {},
  logs: [],
  twitter: { accounts: {}, posts: [] }
};
let settings = {},
  tab = 'missing',
  busy = false,
  currentLists = {},
  allLists = {},
  candidateByKey = new Map();
let filters = { source: new Set(), platform: new Set(), system: new Set() },
  filterOptions = { source: [], platform: [], system: [] },
  filterAll = { source: true, platform: true, system: true };
let updateInfo = null,
  activeDialog = null,
  searchTimer,
  settingsTimer,
  saving = null,
  settingsDirty = false,
  menuOwner = null,
  lastSnapshotAt = 0,
  snapshotPending = null;
const tablePositions = new Map();
const selectionByTab = new Map();
function list(x) {
  if (Array.isArray(x)) return x;
  return str(x)
    .split(',')
    .map((s) => s.trim())
    .filter(Boolean);
}
function canon(value) {
  try {
    const u = new URL(str(value).includes('://') ? value : 'https://' + value);
    let host = u.hostname.toLowerCase().replace(/^www\./, '');
    let path = u.pathname.split('/').filter(Boolean);
    if (
      [
        'github.com',
        'bitbucket.org',
        'codeberg.org',
        'sourcehut.org',
        'git.sr.ht',
        'raw.githubusercontent.com'
      ].includes(host) ||
      host.endsWith('.github.com')
    )
      path = path.slice(0, 2);
    else {
      const ix = path.findIndex(
        (s, i) =>
          i >= 2 &&
          [
            '-',
            'tree',
            'blob',
            'src',
            'raw',
            'releases',
            'release',
            'tags',
            'tag',
            'issues',
            'pulls',
            'pull',
            'merge_requests',
            'wiki',
            'wikis',
            'actions',
            'commits',
            'commit',
            'branches',
            'archive',
            'packages',
            'pipelines',
            'jobs',
            'activity',
            'milestones',
            'labels',
            'projects',
            'discussions',
            'security',
            'settings'
          ].includes(s.toLowerCase())
      );
      if (ix >= 2) path = path.slice(0, ix);
    }
    if (host === 'raw.githubusercontent.com') host = 'github.com';
    if (path.length) path[path.length - 1] = path[path.length - 1].replace(/\.git$/i, '');
    return (host + '/' + path.join('/')).toLowerCase().replace(/\/$/, '');
  } catch {
    return '';
  }
}
function stateText(row) {
  let d = row.decision || {};
  if (d.list === 'linked') return row.linked_app ? '' : 'app not in Quiver now';
  if (asArray(row.in_quiver).length) return 'in Quiver now';
  if (!row.listed) return 'no longer listed';
  return '';
}
function reasonLabel(d) {
  if (!d?.reason) return '';
  return (d.list === 'waiting' ? WAIT_REASONS : BLACKLIST_REASONS)[d.reason] || d.reason;
}
function fromCategory(c) {
  let d = c.decision?.list;
  if (['waiting', 'blacklist', 'linked'].includes(d)) return d;
  if (c.in_quiver?.length || c.in_quiver === true) return 'quiver';
  if (c.listed === false) return '';
  if (c.taken_down || DOWN.has(c.link?.status)) return 'taken';
  return c.supported_host === false ? 'other' : 'missing';
}
function linkValues(link) {
  let found = asArray(link?.replacements),
    status = link?.status || '';
  return {
    link:
      status === 'moved' && link.moved_to
        ? 'moved → ' + str(link.moved_to).replace(/^https?:\/\/[^/]+\//, '')
        : (LABELS[status] ?? status),
    checked: link?.checked || '',
    replacement: found.length
      ? str(found[0].url).replace(/^https?:\/\//, '') +
        (found.length > 1 ? ' (+' + (found.length - 1) + ')' : '')
      : link?.replacements_checked
        ? 'none found'
        : ''
  };
}
function labelSource(s) {
  return EXTERNAL[s] || s;
}
function sourceId(s) {
  return Object.keys(EXTERNAL).find((k) => EXTERNAL[k].toLowerCase() === str(s).toLowerCase()) || s;
}
function firstSeenNew(c) {
  return (
    c.is_new ??
    c.new ??
    (!!c.first_seen && c.first_seen !== 'initial' && c.first_seen === snapshot.stats?.refreshed_at)
  );
}
function normalizeCandidate(raw) {
  const c = { ...raw };
  c.key = c.key || canon(c.url);
  c.id = c.key;
  c.sources = list(raw.sources).map(sourceId);
  c.pages = c.pages || {};
  c.listings = c.listings || {};
  c.in_quiver = Array.isArray(c.in_quiver) ? c.in_quiver : c.in_quiver === true ? [{}] : [];
  c.same_app = Array.isArray(c.same_app) ? c.same_app : [];
  c.same_game = Array.isArray(c.same_game) ? c.same_game : [];
  c.listed = c.listed ?? !!c.sources.length;
  c.platforms = list(c.platforms || c.platform);
  c.systems = list(c.systems || c.runs_on);
  if (/android/i.test([c.url, c.title, c.game].join(' ')) && !c.systems.includes('Android'))
    c.systems.push('Android');
  c.host = c.host || c.key.split('/')[0];
  c.new = firstSeenNew(c);
  c.linkObj = c.link && typeof c.link === 'object' ? c.link : (snapshot.links || {})[c.key] || null;
  c.link = c.linkObj;
  c.category =
    { in_quiver: 'quiver', other_sites: 'other', taken_down: 'taken', quiver_down: 'qdown' }[
      c.tab || c.category
    ] ||
    c.tab ||
    c.category ||
    fromCategory(c);
  c.decision = c.decision || null;
  const values = {
    ...c,
    ...linkValues(c.linkObj),
    sources: c.sources.map(labelSource).join(', '),
    first_seen: c.first_seen === 'initial' ? '' : c.first_seen,
    reason: reasonLabel(c.decision),
    note: c.decision?.note || '',
    since: c.decision?.date || '',
    by: c.decision?.by || '',
    state: stateText(c),
    quiver_app: c.linked_app?.title || c.decision?.quiver_title || '',
    same_app: c.same_app.length
      ? 'likely: ' +
        str(c.same_app[0]?.url).replace(/^https?:\/\/[^/]+\//, '') +
        (c.same_app.length > 1 ? ' (+' + (c.same_app.length - 1) + ')' : '')
      : '',
    same_game: c.same_game.length ? 'yes (' + c.same_game.length + ')' : ''
  };
  c.values = values;
  c.searchText = [
    c.title,
    c.game,
    c.url,
    c.author,
    c.platform,
    c.method,
    c.decision?.note,
    c.decision?.by,
    values.reason
  ]
    .map(str)
    .join(' ')
    .toLowerCase();
  c.color =
    c.category === 'taken' || (c.category === 'linked' && !c.linked_app)
      ? 'warn'
      : ['waiting', 'blacklist'].includes(c.category)
        ? c.in_quiver.length
          ? 'good'
          : !c.listed
            ? 'dim'
            : ''
        : c.new
          ? 'new'
          : '';
  return c;
}
function normalizeQuiver(q) {
  let c = candidateByKey.get(q.key),
    also = q.also_on || c?.sources || [];
  if (!Array.isArray(also)) also = list(also);
  const linkObj = q.link && typeof q.link === 'object' ? q.link : (snapshot.links || {})[q.key] || c?.linkObj;
  return {
    ...q,
    key: q.key || canon(q.url),
    id: 'q:' + str(q.slug || q.key || q.url),
    linkObj,
    category: 'quiver',
    candidate: c,
    searchText: [q.title, q.game, q.url, q.slug, q.author].map(str).join(' ').toLowerCase(),
    color: DOWN.has(linkObj?.status) ? 'warn' : '',
    values: {
      ...q,
      ...linkValues(linkObj),
      also_on: also.map(labelSource).join(', '),
      ...Object.fromEntries(
        ['stars', 'downloads', 'players', 'score', 'reports'].map((k) => [k, q[k] ?? c?.[k]])
      )
    }
  };
}
function statusOf(c) {
  if (!c) return '';
  return (
    {
      waiting: 'Waiting',
      blacklist: 'Blacklisted',
      linked: 'In Quiver',
      quiver: 'In Quiver',
      taken: 'Taken down',
      missing: 'Missing',
      other: 'Other sites'
    }[c.category] || ''
  );
}
function shortAgo(v) {
  if (!v) return '';
  let ms = Date.now() - Date.parse(v);
  if (!Number.isFinite(ms)) return '';
  let d = Math.max(0, Math.floor(ms / 86400000));
  return d === 0
    ? 'today'
    : d < 30
      ? d + 'd'
      : d < 365
        ? Math.floor(d / 30) + 'mo'
        : Math.floor(d / 365) + 'y';
}
function prepare() {
  candidateByKey = new Map();
  let rawRows = Array.isArray(snapshot.rows)
    ? snapshot.rows
    : Object.entries(snapshot.rows || {}).flatMap(([k, rows]) =>
        asArray(rows).map((row) => ({ ...row, tab: row.tab || k }))
      );
  const rows = rawRows.map(normalizeCandidate);
  rows.forEach((c) => candidateByKey.set(c.key, c));
  const alsoByKey = new Map();
  for (const c of rows)
    for (const q of c.in_quiver)
      if (q?.key) {
        let a = alsoByKey.get(q.key) || [];
        alsoByKey.set(q.key, unique([...a, ...c.sources]));
      }
  const quiver = asArray(snapshot.quiver).map((q) =>
    normalizeQuiver({ ...q, also_on: q.also_on || alsoByKey.get(q.key) })
  );
  allLists = Object.fromEntries(Object.keys(TABS).map((k) => [k, []]));
  allLists.log = [];
  for (const c of rows)
    if (c.category in allLists && !QUIVER_TABS.has(c.category) && c.category !== 'twitter')
      allLists[c.category].push(c);
  allLists.quiver = quiver;
  allLists.qdown = quiver
    .filter((q) => DOWN.has(q.linkObj?.status) || q.taken_down)
    .map((q) => ({ ...q, color: q.linkObj?.replacements?.length ? 'good' : 'warn' }));
  const posts = asArray(snapshot.twitter?.posts || snapshot.posts);
  allLists.twitter = [];
  for (const p of posts) {
    const links = asArray(p.links).length ? p.links : [p.project_url || p.link || ''];
    links.forEach((u, i) => {
      let c = candidateByKey.get(canon(u));
      const who =
        '@' +
        str(p.account).replace(/^@/, '') +
        (p.author && str(p.author).toLowerCase() !== str(p.account).toLowerCase()
          ? ' ↻ @' + str(p.author).replace(/^@/, '')
          : '');
      allLists.twitter.push({
        ...p,
        id: 'p:' + str(p.id || p.url) + ':' + i,
        key: c?.key || canon(u),
        url: u || p.url,
        postUrl: p.url,
        candidate: c,
        color: !u ? 'dim' : c?.category === 'missing' ? 'new' : '',
        searchText: [p.text, p.game, p.account, p.url, u].map(str).join(' ').toLowerCase(),
        values: {
          posted: p.date,
          account: who,
          game: p.game,
          status: statusOf(c) || (!u ? 'no project link' : ''),
          post: p.text,
          likes: p.likes,
          views: p.views,
          url: u
        }
      });
    });
  }
  const rawAccounts = snapshot.twitter?.accounts || snapshot.accounts || {};
  const map = Array.isArray(rawAccounts)
    ? Object.fromEntries(rawAccounts.map((a) => [a.handle || a.account || a.acct || a.name, a]))
    : rawAccounts;
  const names = unique(
    Array.isArray(settings.twitter_accounts) ? settings.twitter_accounts : Object.keys(map)
  );
  const byAcct = new Map();
  posts.forEach((p) => {
    let a = str(p.account).toLowerCase().replace(/^@/, '');
    let l = byAcct.get(a) || [];
    l.push(p);
    byAcct.set(a, l);
  });
  allLists.xaccounts = names.map((name) => {
    const t = map[name] || map[str(name).toLowerCase()] || {},
      ps = byAcct.get(str(name).toLowerCase().replace(/^@/, '')) || [],
      keys = unique(ps.flatMap((p) => asArray(p.links)).map(canon)),
      statuses = keys.map((k) => statusOf(candidateByKey.get(k))),
      staleError = t.error && str(t.tried) >= str(t.read);
    let stat = staleError
      ? 'FxTwitter did not answer (' + str(t.tried) + '); will try again'
      : t.read
        ? (t.complete ? 'whole history read' : 'reading history; more next refresh') +
          ' · ' +
          (t.new || 0) +
          ' new last time'
        : 'read on next refresh';
    return {
      ...t,
      id: 'x:' + name,
      name,
      acct: name,
      values: {
        acct: '@' + str(name).replace(/^@/, ''),
        acct_name: t.name || t.acct_name,
        posts_read: t.posts_read ?? ps.length,
        posts_x: t.posts_on_x ?? t.posts_x,
        last_post: t.last_post,
        ago: shortAgo(t.last_post),
        projects: keys.length,
        in_quiver_n: statuses.filter((s) => s === 'In Quiver').length,
        missing_n: statuses.filter((s) => s === 'Missing').length,
        waiting_n: statuses.filter((s) => s === 'Waiting').length,
        black_n: statuses.filter((s) => s === 'Blacklisted').length,
        last_read: t.read,
        acct_status: stat
      },
      color: staleError ? 'warn' : !t.read ? 'dim' : ''
    };
  });
  updateFilterOptions(rows);
  const l = snapshot.logs || [];
  $('logs').textContent =
    asArray(l)
      .map((x) =>
        typeof x === 'string'
          ? x
          : [x.time || x.date || '', x.message || x.text || JSON.stringify(x)].filter(Boolean).join('  ')
      )
      .join('\n') || 'No activity recorded yet.';
  if (snapshot.stats?.errors?.length)
    $('logs').textContent += '\n' + snapshot.stats.errors.map((e) => 'Error: ' + e).join('\n');
  $('updated').textContent = snapshot.stats?.refreshed_at
    ? 'Last refresh: ' + snapshot.stats.refreshed_at
    : 'No refresh yet';
  $('global-counts').textContent =
    nfmt(rows.filter((r) => r.listed).length) +
    ' listed elsewhere · ' +
    nfmt(allLists.missing.length) +
    ' missing · ' +
    nfmt([...allLists.missing, ...allLists.other].filter((r) => r.new).length) +
    ' new';
  $('sync-label').textContent = snapshot.stats?.refreshed_at ? 'Cached catalog' : 'Ready to refresh';
  $('sync-dot').classList.add('ready');
}
function updateFilterOptions(rows) {
  const counts = (type) => {
    const map = new Map();
    for (const r of rows) {
      let ls = r[type];
      if (!ls?.length) ls = ['Not known'];
      ls.forEach((s) => map.set(s, (map.get(s) || 0) + 1));
    }
    return [...map].sort((a, b) => b[1] - a[1] || a[0].localeCompare(b[0]));
  };
  filterOptions.source = Object.entries(EXTERNAL).map(([k, v]) => [
    k,
    rows.filter((r) => r.sources.includes(k)).length,
    v
  ]);
  filterOptions.platform = counts('platforms');
  filterOptions.system = counts('systems');
  for (const k of Object.keys(filterOptions)) {
    let keys = filterOptions[k].map((x) => x[0]);
    filters[k] = filterAll[k] ? new Set(keys) : new Set([...filters[k]].filter((v) => keys.includes(v)));
    updateFilterLabel(k);
  }
}
function updateFilterLabel(k) {
  const n = filters[k].size,
    count = filterOptions[k].length,
    noun = k === 'source' ? 'sites' : k === 'platform' ? 'platforms' : 'systems';
  $(k + '-filter').textContent =
    (filterAll[k] || n === count
      ? 'All ' + noun
      : n === 0
        ? 'No ' + noun
        : n === 1
          ? k === 'source'
            ? labelSource([...filters[k]][0])
            : [...filters[k]][0]
          : n + ' ' + noun) + ' ▾';
}
function matchesFilter(c, kind) {
  if (filterAll[kind]) return true;
  const vals = kind === 'source' ? c.sources : kind === 'platform' ? c.platforms : c.systems;
  if (kind === 'source' && !vals.length) return true;
  return (vals.length ? vals : ['Not known']).some((v) => filters[kind].has(v));
}
function applyFilters() {
  const words = $('search').value.trim().toLowerCase().split(/\s+/).filter(Boolean);
  const filter = (r, k) => {
    if (k !== 'xaccounts' && !words.every((w) => r.searchText?.includes(w))) return false;
    if (
      k === 'twitter' &&
      accountGrid.selection.size &&
      !accountGrid.selection.has('x:' + r.account) &&
      ![...accountGrid.selection].some((a) => a.slice(2).toLowerCase() === str(r.account).toLowerCase())
    )
      return false;
    if (!SITE_TABS.has(k)) return true;
    return (
      matchesFilter(r, 'source') &&
      matchesFilter(r, 'platform') &&
      matchesFilter(r, 'system') &&
      (!$('new-filter').checked || r.new) &&
      (!$('release-filter').checked || r.released) &&
      (!$('app-filter').checked || !r.same_app.length) &&
      (!$('multi-filter').checked || r.sources.length >= 2)
    );
  };
  for (const k of Object.keys(allLists)) currentLists[k] = allLists[k].filter((r) => filter(r, k));
  renderTabs();
  renderCurrent();
}
function renderTabs() {
  const node = $('tabs');
  node.innerHTML = '';
  for (const k of [...Object.keys(TABS), 'log']) {
    if (k === 'quiver' || k === 'log') node.append(el('div', 'nav-divider'));
    let b = el('button', k === tab ? 'active' : '');
    b.dataset.tab = k;
    b.type = 'button';
    b.setAttribute('aria-current', k === tab ? 'page' : 'false');
    const total = allLists[k]?.length || 0,
      visible = currentLists[k]?.length || 0;
    b.innerHTML =
      '<span class="navicon">' +
      esc(ICONS[k]) +
      '</span><span>' +
      esc(TITLES[k]) +
      '</span>' +
      (k === 'log'
        ? ''
        : '<span class="badge">' +
          nfmt(visible) +
          (visible !== total ? ' / ' + nfmt(total) : '') +
          '</span>');
    b.onclick = () => switchTab(k);
    node.append(b);
  }
}
function switchTab(k) {
  if (!(k in TITLES)) return;
  if (tab === k) return;
  tablePositions.set(tab, mainGrid.host.scrollTop);
  selectionByTab.set(tab, new Set(mainGrid.selection));
  tab = k;
  applyFilters();
  mainGrid.host.scrollTop = tablePositions.get(tab) || 0;
  mainGrid.renderBody();
}
function renderCurrent() {
  $('view-title').textContent = TITLES[tab];
  $('view-description').textContent = DESCRIPTIONS[tab];
  $('site-filters').hidden = !SITE_TABS.has(tab);
  $('columns-btn').hidden = tab === 'log';
  $('twitter-panel').hidden = tab !== 'twitter';
  $('project-table').hidden = tab === 'log';
  $('log-panel').hidden = tab !== 'log';
  $('actions').hidden = tab === 'log';
  $('filters').hidden = tab === 'log';
  if (tab !== 'log') {
    if (tab === 'twitter') {
      accountGrid.set('xaccounts', currentLists.xaccounts || []);
      $('account-count').textContent = nfmt(allLists.xaccounts.length) + ' followed';
      $('posts-label').textContent = accountGrid.selection.size
        ? 'Posts of ' + [...accountGrid.selection].map((a) => '@' + a.slice(2)).join(', ')
        : 'Posts of every account';
    }
    const prior = mainGrid.tab === tab ? mainGrid.selection : selectionByTab.get(tab);
    mainGrid.set(tab, currentLists[tab] || [], prior);
    updateSelection();
  } else $('details').hidden = true;
}
function el(tag, cls, text) {
  const x = document.createElement(tag);
  if (cls) x.className = cls;
  if (text !== undefined) x.textContent = text;
  return x;
}
function getSaved(k, t, d) {
  return settings[k]?.[t] ?? d;
}
function setSaved(k, t, v) {
  settings[k] = { ...(settings[k] || {}), [t]: v };
  queueSettings();
}
function orderedColumns(t) {
  const original = t === 'xaccounts' ? ACCOUNT_COLUMNS : TABS[t]?.[1] || [];
  let order = asArray(getSaved('column_order', t, [])).filter((c) => original.includes(c));
  original.forEach((c, i) => {
    if (!order.includes(c)) order.splice(Math.min(i, order.length), 0, c);
  });
  return order;
}
function visibleColumns(t) {
  let all = orderedColumns(t),
    hidden = new Set(getSaved('hidden_columns', t, DEFAULT_HIDDEN[t] || []));
  let show = all.filter((c) => !hidden.has(c));
  return show.length ? show : all;
}
function colWidth(t, c) {
  return Math.max(50, Math.min(1200, Number(getSaved('column_widths', t, {})[c]) || COL[c][1]));
}
function value(r, c) {
  let v = r.values?.[c];
  if (v == null || v === '') return '';
  if (COL[c]?.[2] === 'num') {
    if (!Number(v) && c !== 'score' && r.id?.startsWith('x:') === false) return '';
    if (c === 'score' && !r.reports && r.values?.reports == null) return '';
    return Number(v).toLocaleString();
  }
  return str(v);
}
function sortedRows(rows, t) {
  let s = getSaved('sort', t, null);
  if (!Array.isArray(s) || !s[0] || !COL[s[0]]) return [...rows];
  let [col, desc] = s,
    numeric = COL[col][2] === 'num';
  let vals = rows.map((r, i) => ({ r, i, v: value(r, col) === '' ? '' : r.values[col] }));
  vals.sort((a, b) => {
    let av = a.v,
      bv = b.v;
    if (av === '' && bv === '') return a.i - b.i;
    if (av === '') return 1;
    if (bv === '') return -1;
    let d = numeric
      ? Number(str(av).replaceAll(',', '')) - Number(str(bv).replaceAll(',', ''))
      : str(av).localeCompare(str(bv), undefined, { sensitivity: 'base' });
    return d === 0 ? a.i - b.i : desc ? -d : d;
  });
  return vals.map((x) => x.r);
}
class Grid {
  constructor(host, select, context, dblclick) {
    Object.assign(this, {
      host,
      select,
      context,
      dblclick,
      tab: null,
      rows: [],
      selection: new Set(),
      anchor: null,
      focus: null,
      cols: [],
      frame: null
    });
    this.host.addEventListener('scroll', () => {
      if (!this.frame)
        this.frame = requestAnimationFrame(() => {
          this.frame = null;
          this.renderBody();
        });
    });
    this.host.addEventListener('click', (e) => {
      let tr = e.target.closest('tr[data-index]');
      if (tr) this.click(Number(tr.dataset.index), e);
    });
    this.host.addEventListener('dblclick', (e) => {
      let tr = e.target.closest('tr[data-index]');
      if (tr) this.dblclick?.();
    });
    this.host.addEventListener('contextmenu', (e) => {
      let tr = e.target.closest('tr[data-index]');
      if (!tr) return;
      e.preventDefault();
      let r = this.rows[Number(tr.dataset.index)];
      if (!this.selection.has(r.id)) {
        this.selection = new Set([r.id]);
        this.anchor = r.id;
        this.focus = r.id;
        this.change();
      }
      this.context?.(e);
    });
    this.host.addEventListener('keydown', (e) => {
      if (['ArrowDown', 'ArrowUp', 'Home', 'End', 'PageDown', 'PageUp'].includes(e.key)) {
        e.preventDefault();
        let ix = this.rows.findIndex((r) => r.id === this.focus),
          jump = Math.max(1, Math.floor(this.host.clientHeight / ROW_H) - 1);
        let n =
          e.key === 'Home'
            ? 0
            : e.key === 'End'
              ? this.rows.length - 1
              : Math.max(
                  0,
                  Math.min(
                    this.rows.length - 1,
                    ix + { ArrowDown: 1, ArrowUp: -1, PageDown: jump, PageUp: -jump }[e.key]
                  )
                );
        if (this.rows[n]) {
          this.click(n, e);
          this.scrollTo(n);
        }
      }
    });
  }
  set(t, rows, prior) {
    let changed = this.tab !== t;
    this.tab = t;
    this.rows = sortedRows(rows, t);
    const allowed = new Set(this.rows.map((r) => r.id));
    this.selection = new Set([...(prior || (!changed ? this.selection : []))].filter((k) => allowed.has(k)));
    if (!this.selection.has(this.focus)) this.focus = [...this.selection].at(-1) || null;
    this.anchor = this.focus;
    if (changed || !this.body) this.renderHeader();
    else this.host.querySelector('table')?.setAttribute('aria-rowcount', String(this.rows.length));
    if (changed) this.host.scrollTop = 0;
    this.renderBody();
  }
  selected() {
    return this.rows.filter((r) => this.selection.has(r.id));
  }
  click(i, e) {
    let r = this.rows[i];
    if (!r) return;
    if (e.shiftKey && this.anchor) {
      let a = this.rows.findIndex((x) => x.id === this.anchor);
      if (a >= 0) {
        if (!(e.ctrlKey || e.metaKey)) this.selection.clear();
        for (let j = Math.min(a, i); j <= Math.max(a, i); j++) this.selection.add(this.rows[j].id);
      } else this.selection = new Set([r.id]);
    } else if (e.ctrlKey || e.metaKey) {
      if (this.selection.has(r.id)) this.selection.delete(r.id);
      else this.selection.add(r.id);
      this.anchor = r.id;
    } else {
      this.selection = new Set([r.id]);
      this.anchor = r.id;
    }
    this.focus = r.id;
    this.host.focus({ preventScroll: true });
    this.change();
  }
  change() {
    // Retain mounted rows on a selection-only change. Replacing the click
    // target here prevents WebView from recognizing a subsequent double-click.
    for (const tr of this.body?.querySelectorAll('tr[data-index]') || []) {
      const row = this.rows[Number(tr.dataset.index)];
      const selected = this.selection.has(row.id);
      tr.classList.toggle('selected', selected);
      tr.setAttribute('aria-selected', String(selected));
    }
    this.select?.();
  }
  scrollTo(i) {
    let a = this.host.scrollTop,
      b = a + this.host.clientHeight;
    if (i * ROW_H < a) this.host.scrollTop = i * ROW_H;
    else if ((i + 2) * ROW_H > b) this.host.scrollTop = (i + 2) * ROW_H - this.host.clientHeight;
    this.renderBody();
  }
  selectIds(ids) {
    this.selection = new Set(ids);
    this.focus = [...ids].at(-1) || null;
    this.anchor = this.focus;
    this.change();
    let ix = this.rows.findIndex((r) => r.id === this.focus);
    if (ix >= 0) this.scrollTo(ix);
  }
  reorder(c, before) {
    const order = orderedColumns(this.tab).filter((x) => x !== c);
    order.splice(before && order.includes(before) ? order.indexOf(before) : order.length, 0, c);
    setSaved('column_order', this.tab, order);
    this.renderHeader();
    this.renderBody();
  }
  move(c, delta) {
    let shown = visibleColumns(this.tab),
      i = shown.indexOf(c),
      j = Math.max(0, Math.min(shown.length - 1, i + delta));
    if (i !== j) {
      let order = orderedColumns(this.tab).filter((x) => x !== c),
        target = shown[j];
      order.splice(order.indexOf(target) + (delta > 0 ? 1 : 0), 0, c);
      setSaved('column_order', this.tab, order);
      this.renderHeader();
      this.renderBody();
    }
  }
  toggle(c) {
    let hidden = new Set(getSaved('hidden_columns', this.tab, DEFAULT_HIDDEN[this.tab] || []));
    if (hidden.has(c)) hidden.delete(c);
    else hidden.add(c);
    setSaved('hidden_columns', this.tab, [...hidden]);
    this.renderHeader();
    this.renderBody();
  }
  reset() {
    // Settings are merged recursively by the backend. Missing keys would
    // leave old preferences on disk, so write defaults explicitly.
    const columns = this.tab === 'xaccounts' ? ACCOUNT_COLUMNS : TABS[this.tab][1];
    setSaved('hidden_columns', this.tab, DEFAULT_HIDDEN[this.tab] || []);
    setSaved('column_order', this.tab, []);
    setSaved('column_widths', this.tab, Object.fromEntries(columns.map((c) => [c, COL[c][1]])));
    this.renderHeader();
    this.renderBody();
  }
  sort(c) {
    let prior = getSaved('sort', this.tab, null),
      first = !!COL[c][2],
      next = !prior || prior[0] !== c ? [c, first] : prior[1] === first ? [c, !first] : null;
    setSaved('sort', this.tab, next);
    this.rows = sortedRows(currentLists[this.tab] || [], this.tab);
    this.host.scrollTop = 0;
    this.renderHeader();
    this.renderBody();
  }
  renderHeader() {
    if (!this.tab) return;
    this.cols = visibleColumns(this.tab);
    const t = el('table');
    t.setAttribute('role', 'grid');
    t.setAttribute('aria-rowcount', String(this.rows.length));
    let cg = el('colgroup'),
      head = el('thead'),
      hr = el('tr'),
      s = getSaved('sort', this.tab, null);
    let width = 0;
    for (const c of this.cols) {
      const col = el('col'),
        w = colWidth(this.tab, c);
      col.style.width = w + 'px';
      width += w;
      cg.append(col);
      let th = el('th');
      th.draggable = true;
      th.scope = 'col';
      th.setAttribute('aria-sort', s?.[0] === c ? (s[1] ? 'descending' : 'ascending') : 'none');
      th.innerHTML =
        esc(COL[c][0]) + (s?.[0] === c ? '<span class="sort">' + (s[1] ? '↓' : '↑') + '</span>' : '');
      th.onclick = () => {
        if (!this.resizeActive && !this.didDrag) this.sort(c);
        this.didDrag = false;
      };
      th.oncontextmenu = (e) => {
        e.preventDefault();
        showColumnMenu(this, c, e.clientX, e.clientY);
      };
      th.ondragstart = (e) => {
        if (this.resizeActive) {
          e.preventDefault();
          return;
        }
        this.dragCol = c;
        this.didDrag = true;
        e.dataTransfer.setData('text/plain', c);
        th.classList.add('dragging');
      };
      th.ondragover = (e) => {
        e.preventDefault();
        if (this.dragCol !== c) th.classList.add('dragover');
      };
      th.ondragleave = () => th.classList.remove('dragover');
      th.ondrop = (e) => {
        e.preventDefault();
        let from = this.dragCol;
        if (from && from !== c) this.reorder(from, c);
        this.dragCol = null;
      };
      th.ondragend = () => {
        this.dragCol = null;
        th.classList.remove('dragging');
        setTimeout(() => (this.didDrag = false), 100);
      };
      let rs = el('span', 'resize');
      rs.title = 'Drag to resize column';
      rs.onpointerdown = (e) => {
        e.preventDefault();
        e.stopPropagation();
        this.resizeActive = true;
        const x = e.clientX,
          start = colWidth(this.tab, c);
        rs.setPointerCapture(e.pointerId);
        const move = (ev) => {
          let w = Math.max(50, Math.min(1200, start + ev.clientX - x));
          col.style.width = w + 'px';
          t.style.width = width - start + w + 'px';
        };
        const end = (ev) => {
          rs.removeEventListener('pointermove', move);
          rs.removeEventListener('pointerup', end);
          rs.removeEventListener('pointercancel', end);
          setSaved('column_widths', this.tab, {
            ...getSaved('column_widths', this.tab, {}),
            [c]: Math.max(50, Math.min(1200, start + ev.clientX - x))
          });
          setTimeout(() => (this.resizeActive = false), 100);
        };
        rs.addEventListener('pointermove', move);
        rs.addEventListener('pointerup', end);
        rs.addEventListener('pointercancel', end);
      };
      rs.onclick = (e) => e.stopPropagation();
      th.append(rs);
      hr.append(th);
    }
    head.append(hr);
    let body = el('tbody');
    t.style.width = width + 'px';
    t.append(cg, head, body);
    let pos = this.host.scrollTop,
      left = this.host.scrollLeft;
    this.host.replaceChildren(t);
    this.body = body;
    this.renderBody(pos);
    this.host.scrollTop = pos;
    this.host.scrollLeft = left;
  }
  renderBody(restoreScroll = null) {
    if (!this.body || !this.cols.length) return;
    let count = this.rows.length;
    if (!count) {
      this.body.innerHTML =
        '<tr><td class="empty" colspan="' +
        this.cols.length +
        '">No matching entries. Refresh or adjust your filters.</td></tr>';
      return;
    }
    let start = Math.max(0, Math.floor((restoreScroll ?? this.host.scrollTop) / ROW_H) - 8),
      end = Math.min(count, start + Math.ceil((this.host.clientHeight || 450) / ROW_H) + 18);
    if (start >= count) {
      start = Math.max(0, count - 35);
      end = count;
      this.host.scrollTop = start * ROW_H;
    }
    let html = '';
    const spacer = (h) =>
      h
        ? '<tr class="spacer" aria-hidden="true"><td colspan="' +
          this.cols.length +
          '" style="height:' +
          h +
          'px"></td></tr>'
        : '';
    html += spacer(start * ROW_H);
    for (let i = start; i < end; i++) {
      let r = this.rows[i],
        className = [
          'row',
          i % 2 ? 'alt' : '',
          r.color || '',
          this.selection.has(r.id) ? 'selected' : ''
        ].join(' ');
      html +=
        '<tr data-index="' +
        i +
        '" class="' +
        className +
        '" role="row" aria-rowindex="' +
        (i + 1) +
        '" aria-selected="' +
        this.selection.has(r.id) +
        '">';
      for (const c of this.cols) {
        let v = value(r, c);
        html +=
          '<td class="' +
          (COL[c][2] === 'num' ? 'num' : c === 'url' ? 'url' : '') +
          '" title="' +
          esc(v) +
          '">' +
          esc(v) +
          '</td>';
      }
      html += '</tr>';
    }
    html += spacer((count - end) * ROW_H);
    this.body.innerHTML = html;
  }
}
const invoke = (action, payload = {}) => {
  const api = window.__TAURI__?.core?.invoke;
  if (!api)
    return Promise.reject(new Error('Native backend unavailable. Launch Quiver Scout to use this feature.'));
  return api('scout_call', { action, payload });
};
function notify(message, error = false) {
  $('status-line').textContent = str(message);
  $('status-line').classList.toggle('warn', error);
}
function syncBusy(value, message = '') {
  busy = value;
  $('refresh-btn').disabled = value;
  $('refresh-options').disabled = value;
  $('settings-btn').disabled = value;
  $('sync-dot').classList.toggle('busy', value);
  $('sync-label').textContent = value
    ? 'Working…'
    : snapshot.stats?.refreshed_at
      ? 'Cached catalog'
      : 'Ready to refresh';
  $('progress-area').hidden = !value;
  if (value) {
    $('progress').removeAttribute('value');
    $('progress-text').textContent = message;
    notify(message);
  }
  updateSelection();
}
function unwrap(data) {
  return data?.snapshot || data;
}
function installSnapshot(data) {
  let incoming = unwrap(data);
  if (!incoming || (!Array.isArray(incoming.rows) && !incoming.rows && !incoming.candidates)) return false;
  snapshot = {
    ...incoming,
    rows: incoming.rows || incoming.candidates || [],
    stats: incoming.stats || incoming.refresh || {},
    twitter: incoming.twitter || { accounts: incoming.accounts || {}, posts: incoming.posts || [] }
  };
  if (!settingsDirty && !saving) settings = { ...snapshot.settings };
  if (snapshot.version) $('version').textContent = 'Version ' + snapshot.version;
  document.documentElement.dataset.theme = settings.theme || 'system';
  prepare();
  applyFilters();
  return true;
}
async function loadSnapshot(quiet = false) {
  if (snapshotPending) return snapshotPending;
  snapshotPending = (async () => {
    try {
      let d = await invoke('snapshot');
      installSnapshot(d);
      lastSnapshotAt = Date.now();
      if (!quiet) notify('Catalog loaded.');
    } catch (e) {
      if (!quiet) notify(e, true);
      throw e;
    }
  })();
  try {
    return await snapshotPending;
  } finally {
    snapshotPending = null;
  }
}
function queueSettings() {
  settingsDirty = true;
  clearTimeout(settingsTimer);
  if (!busy) settingsTimer = setTimeout(flushSettings, 250);
}
async function flushSettings(force = false) {
  if (busy && !force) return;
  if (!settingsDirty) return saving;
  if (saving) {
    await saving;
    return flushSettings(force);
  }
  settingsDirty = false;
  let copy = JSON.parse(JSON.stringify(settings));
  saving = invoke('save_settings', { settings: copy })
    .catch((e) => {
      notify('Could not save preferences: ' + e, true);
    })
    .finally(() => (saving = null));
  await saving;
  if (settingsDirty) return flushSettings(force);
}
async function run(action, payload = {}, message = 'Working…', { reload = true } = {}) {
  if (busy) {
    notify('Wait for the current operation to finish.');
    return null;
  }
  syncBusy(true, message);
  try {
    await flushSettings(true);
    let result = await invoke(action, payload);
    if (reload && !installSnapshot(result)) await loadSnapshot(true);
    notify(typeof result?.message === 'string' ? result.message : 'Done.');
    return result;
  } catch (e) {
    notify(e, true);
    return null;
  } finally {
    syncBusy(false);
    if (settingsDirty) queueSettings();
  }
}
async function openUrls(urls) {
  urls = unique(urls).filter((u) => /^https?:\/\//i.test(u));
  if (!urls.length) {
    notify('No links available for this selection.');
    return;
  }
  if (
    urls.length > 10 &&
    !(await confirmDialog('Open links', 'Open ' + urls.length + ' pages in your browser?', 'Open'))
  )
    return;
  try {
    for (const url of urls) await invoke('open_url', { url });
  } catch (e) {
    notify(e, true);
  }
}
function candidateOf(r) {
  return QUIVER_TABS.has(tab) ? null : r?.candidate || (tab !== 'twitter' ? r : null);
}
function selectedCandidates() {
  const uniqueRows = new Map(
    mainGrid
      .selected()
      .map(candidateOf)
      .filter(Boolean)
      .map((c) => [c.key, c])
  );
  return [...uniqueRows.values()];
}
function selectedURLs() {
  return mainGrid
    .selected()
    .map((r) => r.url)
    .filter(Boolean);
}
function selectedPages() {
  return unique(
    mainGrid.selected().flatMap((r) => {
      const c = r.candidate || candidateOf(r);
      return [QUIVER_TABS.has(tab) ? r.page : null, r.postUrl, ...Object.values(c?.pages || {})];
    })
  );
}
function quiverPages() {
  return unique(
    mainGrid
      .selected()
      .flatMap((r) =>
        QUIVER_TABS.has(tab)
          ? [r.page]
          : ((r.candidate || r).in_quiver?.length
              ? (r.candidate || r).in_quiver
              : (r.candidate || r).same_app?.length
                ? (r.candidate || r).same_app
                : (r.candidate || r).same_game || []
            ).map((q) => q.page || q.url)
      )
  );
}
function downKeys() {
  return unique(
    mainGrid
      .selected()
      .map((r) => (QUIVER_TABS.has(tab) ? r : r.candidate || r))
      .filter((r) => DOWN.has((r.linkObj || r.link)?.status) || r.taken_down)
      .map((r) => r.key)
  );
}
function updateSelection() {
  if (!mainGrid) return;
  const selected = mainGrid.selected(),
    canDecision = selectedCandidates().length > 0 && !QUIVER_TABS.has(tab),
    canWait = canDecision && tab !== 'linked';
  $('open-repo').disabled = !selectedURLs().length;
  $('open-pages').disabled = !selectedPages().length;
  $('open-quiver').disabled = !quiverPages().length;
  $('copy-urls').disabled = !selectedURLs().length;
  $('wait-selected').disabled = !canWait || busy;
  $('wait-selected').textContent = tab === 'waiting' ? 'Change why…' : 'Wait…';
  $('link-selected').disabled = !canDecision || busy;
  $('link-selected').textContent = tab === 'linked' ? 'Change linked app…' : 'Mark in Quiver…';
  $('blacklist-selected').disabled = !canWait || busy;
  $('blacklist-selected').textContent = tab === 'blacklist' ? 'Change reason…' : 'Blacklist…';
  $('clear-selected').disabled = !canDecision || busy || !selectedCandidates().some((c) => c.decision);
  $('selected-summary').textContent =
    nfmt(mainGrid.rows.length) +
    ' entries' +
    (selected.length ? ' · ' + nfmt(selected.length) + ' selected' : '');
  showDetails();
}
function linkHtml(url, label) {
  return /^https?:\/\//i.test(str(url))
    ? '<button type="button" class="linkbtn" data-url="' + esc(url) + '">' + esc(label || url) + '</button>'
    : esc(label || url);
}
function detailRow(label, text) {
  return text
    ? '<div class="detail-line"><span class="detail-label">' +
        esc(label) +
        '</span><div class="detail-content">' +
        text +
        '</div></div>'
    : '';
}
function appLinks(apps) {
  return asArray(apps)
    .filter((q) => q.title || q.page || q.url)
    .slice(0, 10)
    .map((q) => '<span class="detail-chip">' + linkHtml(q.page || q.url, q.title || q.url) + '</span>')
    .join('');
}
function linkDetails(l) {
  if (!l?.status || l.status === 'suspect') return '';
  let text =
    '<span class="' +
    (DOWN.has(l.status) ? 'warn' : l.status === 'ok' ? 'good' : '') +
    '">' +
    esc(LABELS[l.status] || l.status) +
    '</span>';
  if (l.moved_to) text += ' → ' + linkHtml(l.moved_to);
  text +=
    ' <span class="muted">' +
    esc([l.detail, l.checked && 'checked ' + l.checked, l.by && 'by ' + l.by].filter(Boolean).join(' · ')) +
    '</span>';
  let html = detailRow('Link', text);
  if (DOWN.has(l.status)) {
    const replacements = asArray(l.replacements);
    html += detailRow(
      'Possible replacements',
      replacements.length
        ? replacements
            .slice(0, 6)
            .map(
              (r) =>
                '<span class="detail-chip">' +
                linkHtml(r.url, r.url.replace(/^https?:\/\//, '')) +
                ' <span class="muted">' +
                esc([r.how, r.where].filter(Boolean).join(', ')) +
                '</span></span>'
            )
            .join('')
        : esc(
            l.replacements_checked
              ? 'none found (' + l.replacements_checked + ')'
              : 'Not searched yet; right-click for replacements.'
          )
    );
  }
  return html;
}
function showDetails() {
  let selected = mainGrid.selected();
  $('details').hidden = !selected.length || tab === 'log';
  if (!selected.length) return;
  if (selected.length !== 1) {
    $('details').textContent = nfmt(selected.length) + ' selected';
    return;
  }
  const row = selected[0],
    c = tab === 'twitter' ? row.candidate : row;
  let html = '';
  if (tab === 'twitter')
    html +=
      '<div class="detail-title">' +
      esc(row.values.account) +
      '<small>' +
      esc(row.date || '') +
      '</small></div>' +
      detailRow('Post', esc(row.text)) +
      detailRow('Post link', linkHtml(row.postUrl));
  if (c) {
    html +=
      '<div class="detail-title">' +
      esc(c.title || '(no name)') +
      '<small>' +
      esc([c.game, c.platform].filter(Boolean).join(' · ')) +
      '</small></div>' +
      detailRow(
        'Repository',
        linkHtml(c.url) +
          (c.forge
            ? ' <span class="good">' + esc(c.forge) + ' server</span>'
            : c.supported_host === false
              ? ' <span class="warn">Host not supported by Quiver</span>'
              : '') +
          (c.extra?.live ? ' <span class="good">Changed in Quiver live catalog</span>' : '')
      );
    if (QUIVER_TABS.has(tab)) {
      html +=
        detailRow('Quiver page', linkHtml(c.page)) +
        detailRow(
          'About',
          esc(
            [
              c.released && 'Latest release ' + str(c.version) + ' on ' + c.released,
              c.added && 'added ' + c.added,
              c.author && 'by ' + c.author
            ]
              .filter(Boolean)
              .join(' · ')
          )
        );
      let listed = c.candidate;
      html += detailRow(
        'Also listed on',
        asArray(listed?.sources)
          .map((s) => '<span class="detail-chip">' + linkHtml(listed.pages?.[s], labelSource(s)) + '</span>')
          .join('')
      );
    } else {
      html += detailRow(
        'About',
        esc(
          [c.method, c.author && 'by ' + c.author, c.runs_on && 'runs on ' + c.runs_on]
            .filter(Boolean)
            .join(' · ')
        )
      );
      for (const s of c.sources || []) {
        const i = c.listings?.[s] || {},
          x = i.extra || {};
        let parts = [
          i.released && 'release ' + (i.version || '?') + ' on ' + i.released,
          i.pushed && 'last push ' + i.pushed,
          i.added && 'listed ' + i.added,
          ...Object.entries(x)
            .filter(([k]) =>
              ['builds', 'stars', 'status', 'completeness', 'ai', 'state', 'runs_on'].includes(k)
            )
            .map(([k, v]) => k.replace('_', ' ') + ' ' + str(v)),
          x.downloads && nfmt(x.downloads) + ' downloads',
          x.players && 'played on ' + nfmt(x.players) + ' PCs in 90 days',
          x.reports && 'score ' + x.score + ' from ' + nfmt(x.reports) + ' reports'
        ].filter(Boolean);
        html += detailRow(
          labelSource(s),
          (c.pages?.[s] ? linkHtml(c.pages[s], 'Page ↗') + ' · ' : '') +
            esc(parts.join(' · ')) +
            (s === 'decompbuddy' && !x.builds ? ' <span class="warn">No builds published</span>' : '')
        );
      }
      if (!c.listed) html += detailRow('Listed on', 'No listing site has it any more.');
      if (c.in_quiver?.length && c.decision?.list !== 'linked')
        html += detailRow(
          'In Quiver as',
          appLinks(c.in_quiver) + ' <span class="good">You can take it off this list.</span>'
        );
      else {
        html += detailRow('Likely same app', appLinks(c.same_app));
        html += detailRow(
          'Same game',
          appLinks(asArray(c.same_game).filter((q) => !asArray(c.same_app).some((a) => a.key === q.key)))
        );
      }
    }
    html += linkDetails(c.linkObj);
    let d = c.decision;
    if (d) {
      if (d.list === 'linked')
        html += detailRow(
          'Marked in Quiver',
          c.linked_app
            ? appLinks([c.linked_app])
            : '<span class="warn">' + esc(d.quiver_title || d.quiver) + ' is not in Quiver now</span>'
        );
      html += detailRow(
        d.list === 'waiting' ? 'Waiting for' : d.list === 'blacklist' ? 'Blacklisted' : 'Decision',
        esc(
          [reasonLabel(d), d.note, d.date && 'since ' + d.date, d.by && 'by ' + d.by]
            .filter(Boolean)
            .join(' · ')
        )
      );
    }
  }
  $('details').innerHTML = html || '<span class="muted">No project attached to this post.</span>';
}
$('details').addEventListener('click', (e) => {
  let b = e.target.closest('[data-url]');
  if (b) openUrls([b.dataset.url]);
});
function closeMenu() {
  if (!$('menu-layer').hidden) {
    $('menu-layer').hidden = true;
    $('menu-layer').replaceChildren();
    menuOwner = null;
  }
}
function menuButton(menu, label, fn, disabled = false) {
  let b = el('button', '', label);
  b.type = 'button';
  b.setAttribute('role', 'menuitem');
  b.disabled = disabled;
  b.onclick = () => {
    closeMenu();
    fn();
  };
  menu.append(b);
  return b;
}
function menuSeparator(menu) {
  menu.append(el('hr'));
}
function showMenu(x, y, builder, owner = null) {
  closeMenu();
  let menu = $('menu-layer');
  menuOwner = owner;
  builder(menu);
  menu.hidden = false;
  const rect = menu.getBoundingClientRect();
  menu.style.left = Math.max(3, Math.min(x, innerWidth - rect.width - 5)) + 'px';
  menu.style.top = Math.max(3, Math.min(y, innerHeight - rect.height - 5)) + 'px';
}
function buttonMenu(button, builder) {
  if (menuOwner === button) {
    closeMenu();
    return;
  }
  const r = button.getBoundingClientRect();
  showMenu(r.left, r.bottom + 3, builder, button);
}
function menuGroup(parent, label, items) {
  let d = el('details'),
    s = el('summary', '', label);
  d.append(s);
  d.setAttribute('role', 'group');
  for (const [l, fn, disabled] of items) menuButton(d, l, fn, disabled);
  parent.append(d);
}
function showColumnMenu(grid, c, x, y) {
  showMenu(x, y, (m) => {
    if (c) {
      menuButton(m, 'Move left', () => grid.move(c, -1));
      menuButton(m, 'Move right', () => grid.move(c, 1));
      menuButton(m, 'Hide ' + COL[c][0], () => grid.toggle(c));
      menuSeparator(m);
    }
    const order = orderedColumns(grid.tab),
      visible = new Set(visibleColumns(grid.tab));
    for (const id of order) {
      let label = el('label'),
        input = el('input');
      input.type = 'checkbox';
      input.checked = visible.has(id);
      input.onchange = () => grid.toggle(id);
      label.append(input, document.createTextNode(COL[id][0]));
      m.append(label);
    }
    menuSeparator(m);
    menuButton(m, 'Reset columns', () => grid.reset());
  });
}
function showFilter(k, button) {
  buttonMenu(button, (m) => {
    const noun = k === 'source' ? 'sites' : k === 'platform' ? 'platforms' : 'systems';
    for (const [key, count, label] of filterOptions[k]) {
      let l = el('label'),
        input = el('input');
      input.type = 'checkbox';
      input.checked = filters[k].has(key);
      input.onchange = () => {
        if (input.checked) filters[k].add(key);
        else filters[k].delete(key);
        filterAll[k] = filters[k].size === filterOptions[k].length;
        updateFilterLabel(k);
        applyFilters();
      };
      l.append(input, document.createTextNode((label || key) + ' (' + nfmt(count) + ')'));
      m.append(l);
    }
    menuSeparator(m);
    menuButton(m, 'All ' + noun, () => setFilterAll(k, true));
    menuButton(m, 'No ' + noun, () => setFilterAll(k, false));
  });
}
function setFilterAll(k, on) {
  filterAll[k] = on;
  filters[k] = new Set(on ? filterOptions[k].map((x) => x[0]) : []);
  updateFilterLabel(k);
  applyFilters();
}
function rowContext(e) {
  showMenu(e.clientX, e.clientY, (m) => {
    menuButton(m, 'Open repository', () => openUrls(selectedURLs()));
    menuButton(m, 'Open listing pages', () => openUrls(selectedPages()), !selectedPages().length);
    menuButton(m, 'Open in Quiver', () => openUrls(quiverPages()), !quiverPages().length);
    menuButton(m, 'Copy URLs', copyURLs);
    menuButton(
      m,
      'Check link now',
      () =>
        run(
          'check_links',
          { keys: unique(mainGrid.selected().map((r) => r.key)) },
          'Checking selected links…'
        ),
      busy
    );
    if (QUIVER_TABS.has(tab))
      menuButton(m, 'Check live in Quiver', () => liveCheck(mainGrid.selected()), busy);
    menuButton(
      m,
      'Find replacements now',
      () => run('replacements', { keys: downKeys() }, 'Finding possible replacements…'),
      busy || !downKeys().length
    );
    if (downKeys().length === 1) {
      let r = mainGrid.selected()[0],
        c = r.candidate || r;
      for (const p of asArray(c.linkObj?.replacements).slice(0, 6))
        menuButton(
          m,
          'Open replacement: ' + str(p.url).replace(/^https?:\/\//, '') + ' (' + str(p.how) + ')',
          () => openUrls([p.url])
        );
    }
    const c = selectedCandidates()[0];
    if (c) {
      menuSeparator(m);
      const apps = uniqueApps([...c.same_app, ...c.same_game]);
      menuGroup(
        m,
        tab === 'linked' ? 'Link to another Quiver app' : 'Mark as in Quiver',
        apps
          .slice(0, 10)
          .map((q) => ['As ' + (q.title || q.url), () => applyDecision('linked', '', '', q), busy])
          .concat([['As another Quiver app…', linkDialog, busy]])
      );
      if (tab !== 'linked') {
        menuGroup(
          m,
          tab === 'waiting' ? 'Change why…' : 'Wait for…',
          Object.entries(WAIT_REASONS)
            .map(([k, v]) => [
              v,
              () => applyDecision('waiting', k, c.decision?.list === 'waiting' ? c.decision.note || '' : ''),
              busy
            ])
            .concat([['With a note…', () => decisionDialog('waiting'), busy]])
        );
        menuGroup(
          m,
          tab === 'blacklist' ? 'Change reason to…' : 'Blacklist for…',
          Object.entries(BLACKLIST_REASONS)
            .map(([k, v]) => [
              v,
              () =>
                applyDecision('blacklist', k, c.decision?.list === 'blacklist' ? c.decision.note || '' : ''),
              busy
            ])
            .concat([['With a note…', () => decisionDialog('blacklist'), busy]])
        );
      }
      if (c.decision) menuButton(m, 'Back to the list', () => applyDecision('clear'), busy);
      if (c.same_app.length || c.same_game.length) {
        menuSeparator(m);
        for (const q of apps.slice(0, 10))
          menuButton(m, 'Quiver: ' + str(q.title), () => openUrls([q.page || q.url]));
      }
    }
  });
}
function accountMenu(e) {
  let accounts = accountGrid.selected();
  showMenu(e.clientX, e.clientY, (m) => {
    menuButton(m, 'Open on X', () => openURLsAccounts(accounts), !accounts.length);
    menuButton(
      m,
      'Read whole history on next refresh',
      () => accountAction('reread', accounts),
      !accounts.length || busy
    );
    menuSeparator(m);
    menuButton(
      m,
      'Stop following',
      async () => {
        if (
          await confirmDialog(
            'Stop following',
            'Remove ' +
              accounts.map((a) => '@' + a.name).join(', ') +
              '? Their posts leave the list on the next refresh.',
            'Remove'
          )
        )
          await accountAction('remove', accounts);
      },
      !accounts.length || busy
    );
  });
}
function openURLsAccounts(accounts = accountGrid.selected()) {
  return openUrls(accounts.map((a) => 'https://x.com/' + encodeURIComponent(a.name.replace(/^@/, ''))));
}
async function accountAction(action, accounts) {
  if (busy) return;
  syncBusy(true, 'Updating followed accounts…');
  try {
    await flushSettings(true);
    for (const a of accounts)
      await invoke('twitter_account', { action, account: typeof a === 'string' ? a : a.name });
    await loadSnapshot(true);
    notify(
      action === 'reread' ? 'History will be read again on next refresh.' : 'Followed accounts updated.'
    );
  } catch (e) {
    notify(e, true);
  } finally {
    syncBusy(false);
    if (settingsDirty) queueSettings();
  }
}
const mainGrid = new Grid($('project-table'), updateSelection, rowContext, () => openUrls(selectedURLs()));
const accountGrid = new Grid(
  $('accounts-table'),
  () => {
    if (tab === 'twitter') applyFilters();
  },
  accountMenu,
  () => openURLsAccounts()
);
$('accounts-table').tabIndex = 0;
function uniqueApps(a) {
  let m = new Map();
  for (const q of a) if (q?.slug || q?.key || q?.url) m.set(q.slug || q.key || q.url, q);
  return [...m.values()];
}
async function copyURLs() {
  let urls = unique(selectedURLs());
  if (!urls.length) return;
  const text = urls.join('\n');
  try {
    await invoke('copy_text', { text });
    notify('Copied ' + urls.length + ' URL(s).');
  } catch {
    try {
      await navigator.clipboard.writeText(text);
      notify('Copied ' + urls.length + ' URL(s).');
    } catch (e) {
      notify('Clipboard unavailable: ' + e, true);
    }
  }
}
function showDialog(title, body, buttons = []) {
  closeMenu();
  const d = $('modal');
  if (d.open) d.close();
  $('modal-title').textContent = title;
  $('modal-body').replaceChildren();
  if (typeof body === 'string') $('modal-body').textContent = body;
  else $('modal-body').append(body);
  $('modal-footer').replaceChildren();
  for (const [label, fn, primary] of buttons) {
    let b = el('button', primary ? 'primary' : '', label);
    b.type = 'button';
    b.onclick = fn;
    $('modal-footer').append(b);
  }
  d.showModal();
  return d;
}
function closeDialog() {
  if ($('modal').open) $('modal').close();
}
function confirmDialog(title, text, yes = 'Confirm') {
  return new Promise((resolve) => {
    let finish = (v) => {
      activeDialog = null;
      closeDialog();
      resolve(v);
    };
    activeDialog = () => finish(false);
    showDialog(title, el('p', '', text), [
      ['Cancel', () => finish(false)],
      [yes, () => finish(true), true]
    ]);
  });
}
$('dialog-close').onclick = () => {
  if (activeDialog) activeDialog();
  else closeDialog();
};
$('modal').addEventListener('cancel', (e) => {
  if (activeDialog) {
    e.preventDefault();
    activeDialog();
  }
});
$('modal-form').addEventListener('submit', (e) => e.preventDefault());
function decisionDialog(kind) {
  let cs = selectedCandidates();
  if (!cs.length || busy) return;
  let table = kind === 'waiting' ? WAIT_REASONS : BLACKLIST_REASONS;
  const body = el('div', 'form-stack');
  body.append(
    el('p', 'muted', cs.length === 1 ? cs[0].title || cs[0].url : nfmt(cs.length) + ' selected projects')
  );
  let list = el('div', 'choice-list');
  let selected =
      cs.length === 1 && cs[0].decision?.list === kind ? cs[0].decision.reason : Object.keys(table)[0],
    nodes = [];
  Object.entries(table).forEach(([k, v], i) => {
    let l = el('label'),
      inpt = el('input');
    inpt.type = 'radio';
    inpt.name = 'reason';
    inpt.value = k;
    inpt.checked = k === selected;
    nodes.push(inpt);
    l.append(inpt, document.createTextNode((i < 9 ? i + 1 : i === 9 ? 0 : '') + (i < 10 ? '. ' : '') + v));
    list.append(l);
  });
  body.append(list);
  let note = el('textarea');
  note.placeholder = 'Optional note';
  if (cs.length === 1 && cs[0].decision?.list === kind) note.value = cs[0].decision.note || '';
  body.append(note);
  const save = () => {
    let reason = nodes.find((x) => x.checked)?.value || 'other';
    closeDialog();
    applyDecision(kind, reason, note.value.trim());
  };
  showDialog(kind === 'waiting' ? 'Wait for project' : 'Blacklist project', body, [
    ['Cancel', closeDialog],
    [kind === 'waiting' ? 'Wait' : 'Blacklist', save, true]
  ]);
  body.addEventListener('keydown', (e) => {
    if (e.target === note) return;
    const i = e.key === '0' ? 9 : Number(e.key) - 1;
    if (Number.isInteger(i) && nodes[i]) {
      e.preventDefault();
      nodes[i].checked = true;
      nodes[i].focus();
    }
    if (e.key === 'Enter') {
      e.preventDefault();
      save();
    }
  });
}
async function applyDecision(kind, reason = '', note = '', app = null) {
  if (busy) return;
  const selected = selectedCandidates();
  if (!selected.length) return;
  const selectedIds = new Set(mainGrid.selected().map((r) => r.id));
  let ix = -1;
  mainGrid.rows.forEach((r, i) => {
    if (selectedIds.has(r.id)) ix = i;
  });
  let next =
    mainGrid.rows.slice(ix + 1).find((r) => !selectedIds.has(r.id))?.id ||
    [...mainGrid.rows.slice(0, ix)].reverse().find((r) => !selectedIds.has(r.id))?.id;
  let res = await run(
    'decision',
    { keys: selected.map((c) => c.key), kind, reason, note, app_key: app?.key, app_slug: app?.slug },
    'Saving decision…'
  );
  if (res !== null) {
    if (next && mainGrid.rows.some((r) => r.id === next)) mainGrid.selectIds([next]);
    else mainGrid.selectIds([]);
    mainGrid.host.focus({ preventScroll: true });
    notify(
      (kind === 'clear'
        ? 'Restored'
        : kind === 'linked'
          ? 'Linked'
          : kind === 'waiting'
            ? 'Waiting'
            : 'Blacklisted') +
        ' ' +
        selected.length +
        ' project(s).'
    );
  }
}
function linkDialog() {
  let cs = selectedCandidates();
  if (!cs.length || busy) return;
  let body = el('div', 'form-stack'),
    query = el('input'),
    items = el('div', 'choice-list'),
    note = el('textarea');
  query.type = 'search';
  query.placeholder = 'Search all Quiver apps';
  query.value = cs.length === 1 ? cs[0].game || '' : '';
  note.placeholder = 'Optional note';
  let chosen = null;
  let candidates = uniqueApps([...cs[0].same_app, ...cs[0].same_game, ...asArray(allLists.quiver)]);
  const render = () => {
    let terms = query.value.toLowerCase().trim().split(/\s+/).filter(Boolean),
      match = candidates.filter((q) =>
        terms.every((t) => [q.title, q.game, q.slug, q.url].map(str).join(' ').toLowerCase().includes(t))
      );
    items.replaceChildren();
    if (match.length > 300)
      items.append(
        el('p', 'hint', 'Showing first 300 of ' + match.length + ' matching apps. Narrow search for more.')
      );
    for (const q of match.slice(0, 300)) {
      let l = el('label'),
        r = el('input');
      r.type = 'radio';
      r.name = 'app';
      r.checked = chosen && (chosen.slug || chosen.key) === (q.slug || q.key);
      r.onchange = () => (chosen = q);
      let s = el('span', '', q.title || q.url);
      s.append(el('small', '', q.game + ' · ' + q.url));
      l.append(r, s);
      items.append(l);
    }
    if (!match.length) items.append(el('p', 'muted', 'No matching Quiver app.'));
  };
  query.oninput = render;
  body.append(
    el(
      'p',
      'muted',
      'Choose the app that represents ' + (cs.length === 1 ? cs[0].title : cs.length + ' projects') + '.'
    ),
    query,
    items,
    note
  );
  render();
  showDialog('Mark as in Quiver', body, [
    ['Cancel', closeDialog],
    [
      'Link',
      () => {
        if (!chosen) {
          notify('Choose a Quiver app.');
          return;
        }
        closeDialog();
        applyDecision('linked', '', note.value.trim(), chosen);
      },
      true
    ]
  ]);
  query.focus();
}
function liveCheck(rows) {
  return run(
    'live_check',
    rows?.length ? { keys: rows.map((r) => r.key), slugs: rows.map((r) => r.slug).filter(Boolean) } : {},
    'Checking live Quiver catalog…'
  );
}
function pickPath(kind, extra = {}) {
  return invoke('pick_file', { kind, ...extra }).then((r) => (typeof r === 'string' ? r : r?.path || null));
}
async function exportData(kind) {
  if (tab === 'log' && kind === 'view') return;
  try {
    const csv = ['view', 'all', 'quiver'].includes(kind),
      name =
        kind === 'view'
          ? tab + '.csv'
          : kind === 'all'
            ? 'all-projects.csv'
            : kind === 'quiver'
              ? 'quiver-catalog.csv'
              : kind + '.json';
    let path = await pickPath(csv ? 'export_csv' : 'export_json', { name, default_name: name });
    if (!path) return;
    const rows = kind === 'view' ? mainGrid.rows : [];
    let result = await invoke('export', {
      kind,
      path,
      rows: tab === 'twitter' ? rows.map((r) => ({ ...r.values, post_url: r.postUrl })) : [],
      keys: rows.map((r) => (QUIVER_TABS.has(tab) ? r.slug || r.key : r.key)),
      tab
    });
    notify(
      result?.message ||
        'Exported ' + (result?.count ?? (kind === 'view' ? rows.length : 'data')) + ' to ' + path
    );
  } catch (e) {
    notify(e, true);
  }
}
async function importShared() {
  try {
    let path = await pickPath('import');
    if (path) await run('import', { path }, 'Merging shared file…');
  } catch (e) {
    notify(e, true);
  }
}
function theme(mode) {
  settings.theme = mode;
  document.documentElement.dataset.theme = mode;
  queueSettings();
}
function textField(label, value = '', hint = '') {
  let w = el('label'),
    i = el('input');
  i.type = 'text';
  i.value = str(value);
  w.append(el('strong', '', label));
  if (hint) w.append(el('small', 'hint', hint));
  w.append(i);
  return [w, i];
}
function checkField(label, on) {
  let w = el('label', 'check'),
    i = el('input');
  i.type = 'checkbox';
  i.checked = !!on;
  w.append(i, document.createTextNode(label));
  return [w, i];
}
async function settingsDialog() {
  const working = JSON.parse(JSON.stringify(settings));
  working.sources = { ...working.sources };
  let body = el('div', 'form-stack'),
    tabsNode = el('div', 'settings-tabs'),
    panel = el('div', 'form-stack');
  body.append(tabsNode, panel);
  const pages = {
    sites: el('div', 'form-stack'),
    sharing: el('div', 'form-stack'),
    keys: el('div', 'form-stack'),
    appearance: el('div', 'form-stack')
  };
  let src = pages.sites,
    checkboxes = {};
  src.append(
    el('h3', '', 'Sites to read on refresh'),
    el('p', '', 'Quiver always reads its own catalog; select the listings to compare it against.')
  );
  for (const [s, label] of Object.entries(EXTERNAL)) {
    let [l, i] = checkField(label, working.sources?.[s] !== false);
    src.append(l);
    checkboxes[s] = i;
  }
  const checks = [
    [
      'unbaked_full_scan',
      'unbaked: read every game record, not only recent additions',
      false,
      'First full scan may need thousands of requests. Later only new pushes are checked.'
    ],
    [
      'include_clones',
      'Include clones (not ports of the original games)',
      false,
      'OSGameClones, Cloned Games and OSGL list many clones.'
    ],
    [
      'check_links',
      'Check links that are due after each refresh',
      true,
      'Needs a GitHub token for efficient batch checks. Without it use File → Check links.'
    ]
  ];
  const opts = {};
  for (const [k, l, def, hint] of checks) {
    let [w, i] = checkField(l, working[k] ?? def);
    src.append(w, el('small', 'hint', hint));
    opts[k] = i;
  }
  let paths = {};
  function pathField(parent, k, label, hint) {
    let [wrap, i] = textField(label, working[k] || '', hint),
      group = el('div', 'input-group');
    i.remove();
    group.append(i);
    let b = el('button', '', 'Browse…'),
      clear = el('button', '', 'Clear');
    b.type = clear.type = 'button';
    b.onclick = async () => {
      try {
        let p = await pickPath(k);
        if (p) i.value = p;
      } catch (e) {
        notify(e, true);
      }
    };
    clear.onclick = () => (i.value = '');
    group.append(b, clear);
    wrap.append(group);
    parent.append(wrap);
    paths[k] = i;
  }
  pathField(
    src,
    'quiver_csv',
    'Quiver catalog CSV',
    'Empty: read Quiver API. Choose a CSV containing a URL (and optionally title, game, slug).'
  );
  let share = pages.sharing;
  pathField(
    share,
    'decisions_path',
    'Decisions file',
    'Waiting, Blacklist and Linked. Empty: local decisions.json. Use a shared file to collaborate.'
  );
  pathField(
    share,
    'taken_down_path',
    'Taken-down list',
    'Empty: local taken-down.json. A shared list lets maintainers reuse recent link checks.'
  );
  let [nameWrap, nameInput] = textField(
    'Your name',
    working.your_name,
    'Appears on shared decisions and link checks.'
  );
  share.append(nameWrap);
  share.append(
    el('h3', '', 'Data and migration'),
    el(
      'p',
      'hint',
      'Quiver Scout keeps its own data folder. On first launch it can migrate your old library, leaving the original intact. Import decisions or taken-down lists using File → Import. To use a different data folder, set QUIVER_SCOUT_HOME or launch with --data-dir. Do not run two clients against the same writable folder at the same time.'
    )
  );
  let folder = el('button', '', 'Open data folder');
  folder.type = 'button';
  folder.onclick = () => invoke('open_data').catch((e) => notify(e, true));
  share.append(folder);
  let keyPage = pages.keys;
  keyPage.append(
    el('h3', '', 'Tokens for checking links'),
    el(
      'p',
      'hint',
      'Tokens stay in tokens.json, separate from shareable settings. Blank fields preserve existing tokens unless Clear is selected. Nothing is revealed in the app interface.'
    )
  );
  const tokens = {},
    tokenEdited = new Set(),
    tokenStatus = {};
  for (const [site, title, url, hint] of [
    [
      'github',
      'GitHub token',
      'https://github.com/settings/tokens/new?description=Quiver%20Scout',
      'Classic token, no scopes needed. Checks up to 50 repositories at a time.'
    ],
    [
      'gitlab',
      'GitLab token',
      'https://gitlab.com/-/user_settings/personal_access_tokens?name=Quiver+Scout&scopes=read_api',
      'Optional: raises GitLab limits.'
    ]
  ]) {
    let [wrap, i] = textField(title, '', hint);
    i.type = 'password';
    i.placeholder = 'Not configured';
    let group = el('div', 'input-group');
    i.remove();
    group.append(i);
    let create = el('button', '', 'Create ↗'),
      show = el('button', '', 'Show'),
      clear = el('button', '', 'Clear'),
      test = el('button', '', 'Test');
    for (const b of [create, show, clear, test]) b.type = 'button';
    create.onclick = () => openUrls([url]);
    show.onclick = () => {
      i.type = i.type === 'password' ? 'text' : 'password';
      show.textContent = i.type === 'password' ? 'Show' : 'Hide';
    };
    i.oninput = () => tokenEdited.add(site);
    clear.onclick = () => {
      i.value = '';
      tokenEdited.add(site);
      i.placeholder = 'Will be cleared on Save';
    };
    let status = el('small', 'hint', '');
    test.onclick = async () => {
      test.disabled = true;
      status.textContent = 'Testing…';
      try {
        const payload = { site };
        if (tokenEdited.has(site)) payload.token = i.value.trim();
        let r = await invoke('test_token', payload);
        status.textContent =
          typeof r === 'string' ? r : r?.message || 'Works' + (r?.login ? ': ' + r.login : '');
        status.className = 'good';
      } catch (e) {
        status.textContent = str(e);
        status.className = 'warn';
      } finally {
        test.disabled = false;
      }
    };
    group.append(show, create, test, clear);
    wrap.append(group, status);
    keyPage.append(wrap);
    tokens[site] = i;
    tokenStatus[site] = status;
  }
  const [updates, updatesInput] = checkField(
    'Check for newer builds on startup',
    working.check_updates !== false
  );
  keyPage.append(updates);
  const appearance = pages.appearance;
  appearance.append(el('h3', '', 'Theme'));
  let modes = el('div', 'choice-list'),
    themeInputs = [];
  for (const [mode, name] of [
    ['system', 'Same as system'],
    ['light', 'Light'],
    ['dark', 'Dark']
  ]) {
    let l = el('label'),
      i = el('input');
    i.type = 'radio';
    i.name = 'theme-mode';
    i.value = mode;
    i.checked = (working.theme || 'system') === mode;
    themeInputs.push(i);
    l.append(i, document.createTextNode(name));
    modes.append(l);
  }
  appearance.append(
    modes,
    el('p', 'hint', 'Column order, sorting, visibility and widths are saved independently per view.')
  );
  let current = 'sites';
  const select = (k) => {
    current = k;
    tabsNode.replaceChildren();
    for (const [id, label] of Object.entries({
      sites: 'Sites',
      sharing: 'Sharing',
      keys: 'API keys',
      appearance: 'Appearance'
    })) {
      let b = el('button', id === current ? 'active' : '', label);
      b.type = 'button';
      b.onclick = () => select(id);
      tabsNode.append(b);
    }
    panel.replaceChildren(pages[k]);
  };
  select('sites');
  let save = async () => {
    for (const [k, i] of Object.entries(checkboxes)) working.sources[k] = i.checked;
    for (const [k, i] of Object.entries(opts)) working[k] = i.checked;
    for (const [k, i] of Object.entries(paths)) working[k] = i.value.trim();
    working.your_name = nameInput.value.trim();
    working.check_updates = updatesInput.checked;
    working.theme = themeInputs.find((i) => i.checked)?.value || 'system';
    try {
      await flushSettings();
      await invoke('save_settings', { settings: working });
      settings = working;
      const edited = Object.fromEntries([...tokenEdited].map((s) => [s, tokens[s].value.trim()]));
      if (Object.keys(edited).length) await invoke('save_tokens', edited);
      closeDialog();
      await loadSnapshot(true);
      notify('Settings saved. Refresh (F5) to read with the new settings.');
    } catch (e) {
      notify('Could not save settings: ' + e, true);
      let x = el('p', 'warn', str(e));
      panel.append(x);
    }
  };
  showDialog('Settings', body, [
    ['Cancel', closeDialog],
    ['Save', save, true]
  ]);
  try {
    let status = await invoke('tokens_status');
    for (const site of Object.keys(tokens)) {
      let v = status?.[site];
      if (v === true || v?.configured || v?.present || (typeof v === 'string' && v !== ''))
        tokens[site].placeholder = 'Configured (leave blank to preserve)';
      tokenStatus[site].textContent =
        v?.source === 'environment' ? 'Configured by environment variable.' : '';
    }
  } catch {
    /* optional status */
  }
}
function showShortcuts() {
  let body = el('div', 'form-stack');
  body.replaceChildren(
    ...[
      ['F5 / Shift+F5', 'Refresh changed items / full refresh'],
      ['Enter / double-click', 'Open repository'],
      ['Ctrl+Enter', 'Open listing pages'],
      ['Q', 'Open corresponding Quiver apps'],
      ['Ctrl+C', 'Copy selected URLs'],
      ['W', 'Wait or change why'],
      ['L', 'Mark as in Quiver'],
      ['Delete / Backspace', 'Blacklist / back to the list'],
      ['Ctrl+A', 'Select every matching row'],
      ['Ctrl+1…9', 'Switch views'],
      ['Ctrl+F / Esc', 'Search / clear search'],
      ['Ctrl+L / Ctrl+E', 'Check links due / export view as CSV'],
      ['Arrow keys, Page Up/Down', 'Navigate selection'],
      ['Ctrl / Shift+click', 'Toggle selection / select range'],
      ['Right-click a row', 'Additional actions'],
      ['Click heading', 'Sort, reverse, restore default order'],
      ['Drag heading / divider', 'Reorder / resize columns'],
      ['Right-click heading', 'Move, hide, show or reset columns']
    ].map(([k, v]) => {
      let r = el('div', 'detail-line');
      r.append(el('strong', 'muted', k), el('span', '', v));
      return r;
    })
  );
  showDialog('Keyboard shortcuts', body, [['Close', closeDialog, true]]);
}
function about() {
  const body = el('div', 'form-stack');
  let info = el(
    'p',
    '',
    'Quiver Scout finds recomps and ports listed on other sites that Quiver Launcher does not have yet. Native Rust/Tauri desktop application.'
  );
  body.append(
    el('h3', '', updateInfo?.currentVersion ? 'Version ' + updateInfo.currentVersion : 'Quiver Scout'),
    info
  );
  const link = el('button', '', 'Project on GitHub ↗');
  link.type = 'button';
  link.onclick = () => openUrls(['https://github.com/CuddleBear92/Quiver-Scout']);
  const open = el('button', '', 'Open data folder');
  open.type = 'button';
  open.onclick = () => invoke('open_data').catch((e) => notify(e, true));
  body.append(link, open);
  showDialog('About Quiver Scout', body, [['Close', closeDialog, true]]);
}
async function checkUpdates(manual = true) {
  if (!manual && settings.check_updates === false) return;
  try {
    const info = await invoke('update_check', { manual });
    if (!info) return;
    updateInfo = info;
    $('version').textContent = 'Version ' + (info.currentVersion || info.current_version || 'preview');
    $('update-chip').hidden = !info.available;
    $('update-chip').textContent = info.available ? '↑ ' + str(info.version) + ' available' : '';
    if (info.available) {
      if (!manual && settings.skip_update_version === info.version) return;
      if (manual || info.status === 'available') showUpdate(info);
    } else if (manual) {
      let body = el('div', 'form-stack');
      body.append(el('p', '', info.message || 'You are using the latest build.'));
      if (info.channel) body.append(el('p', 'hint', 'Channel: ' + info.channel));
      const buttons = info.releaseUrl ? [['Release page ↗', () => openUrls([info.releaseUrl])]] : [];
      buttons.push(['Close', closeDialog, true]);
      showDialog('Updates', body, buttons);
    }
  } catch (e) {
    if (manual) notify('Update check failed: ' + e, true);
  }
}
function showUpdate(info) {
  if (!info) {
    checkUpdates();
    return;
  }
  const body = el('div', 'form-stack');
  body.append(
    el('h3', '', 'Version ' + str(info.version || 'unknown')),
    el('p', 'muted', info.message || 'A newer build is available.')
  );
  if (info.notes) {
    let p = el('pre', '', info.notes);
    p.style.maxHeight = '310px';
    p.style.overflow = 'auto';
    body.append(p);
  }
  let buttons = [
    [
      'Not now',
      () => {
        settings.skip_update_version = info.version;
        queueSettings();
        closeDialog();
      }
    ]
  ];
  if (info.releaseUrl) buttons.push(['Release page ↗', () => openUrls([info.releaseUrl])]);
  if (info.kind === 'installer' && info.available)
    buttons.push([
      'Download & restart',
      async () => {
        closeDialog();
        await run('update_install', { version: info.version }, 'Downloading verified update…', {
          reload: false
        });
      },
      true
    ]);
  else buttons.push(['Close', closeDialog, true]);
  showDialog('Quiver Scout update', body, buttons);
}
function fileMenu(btn) {
  buttonMenu(btn, (m) => {
    menuButton(m, 'Refresh (F5)', () => run('refresh', { full: false }, 'Refreshing changed sources…'), busy);
    menuButton(m, 'Full refresh (Shift+F5)', () => fullRefresh(), busy);
    menuSeparator(m);
    menuButton(
      m,
      'Check links (new and due)',
      () => run('check_links', { all: false }, 'Checking links due…'),
      busy
    );
    menuButton(m, 'Check every link again', () => confirmAllLinks(), busy);
    menuButton(
      m,
      'Check taken-down links again',
      () => run('check_links', { taken_only: true }, 'Rechecking taken-down links…'),
      busy
    );
    menuButton(m, 'Check Down in Quiver against live Quiver', () => liveCheck(), busy);
    menuSeparator(m);
    menuButton(m, 'Export this list as CSV…', () => exportData('view'), tab === 'log');
    menuButton(m, 'Export every project as CSV…', () => exportData('all'));
    menuButton(m, 'Export Quiver catalog as CSV…', () => exportData('quiver'));
    menuSeparator(m);
    menuButton(m, 'Import decisions or taken-down list…', importShared, busy);
    menuButton(m, 'Export decisions…', () => exportData('decisions'));
    menuButton(m, 'Export taken-down list…', () => exportData('taken-down'));
    menuSeparator(m);
    menuButton(m, 'Settings…', settingsDialog, busy);
    menuButton(m, 'Open data folder', () => invoke('open_data').catch((e) => notify(e, true)));
    menuButton(
      m,
      'Quit',
      async () => {
        if (busy && !(await confirmDialog('Quit', 'A job is currently running. Exit anyway?', 'Quit')))
          return;
        await flushSettings();
        try {
          await invoke('quit');
        } catch {
          window.close();
        }
      },
      false
    );
  });
}
async function fullRefresh() {
  if (
    await confirmDialog(
      'Full refresh',
      'Read every enabled source again, ignoring cached validators. Large sites can take a while. Continue?',
      'Refresh all'
    )
  )
    run('refresh', { full: true }, 'Refreshing all sources…');
}
async function confirmAllLinks() {
  if (
    await confirmDialog(
      'Check every link',
      'Check every repository again, regardless of when it was last checked? This may take a while.',
      'Check links'
    )
  )
    run('check_links', { all: true }, 'Checking every link…');
}
function viewMenu(btn) {
  buttonMenu(btn, (m) => {
    for (const [mode, label] of [
      ['system', 'System theme'],
      ['light', 'Light theme'],
      ['dark', 'Dark theme']
    ])
      menuButton(m, ((settings.theme || 'system') === mode ? '✓ ' : '') + label, () => theme(mode));
    menuSeparator(m);
    menuButton(
      m,
      'Choose columns…',
      () =>
        showColumnMenu(mainGrid, null, btn.getBoundingClientRect().left, btn.getBoundingClientRect().bottom),
      tab === 'log'
    );
    menuButton(m, 'Reset columns', () => mainGrid.reset(), tab === 'log');
  });
}
function helpMenu(btn) {
  buttonMenu(btn, (m) => {
    menuButton(m, 'Check for updates…', () => checkUpdates(true));
    menuButton(m, 'Keyboard shortcuts', showShortcuts);
    menuButton(m, 'About', about);
  });
}
$('file-menu').onclick = () => fileMenu($('file-menu'));
$('view-menu').onclick = () => viewMenu($('view-menu'));
$('help-menu').onclick = () => helpMenu($('help-menu'));
$('settings-btn').onclick = settingsDialog;
$('version').onclick = () => checkUpdates(true);
$('update-chip').onclick = () => showUpdate(updateInfo);
$('refresh-btn').onclick = () => run('refresh', { full: false }, 'Refreshing changed sources…');
$('refresh-options').onclick = () =>
  buttonMenu($('refresh-options'), (m) => {
    menuButton(
      m,
      'Refresh changed sources',
      () => run('refresh', { full: false }, 'Refreshing changed sources…'),
      busy
    );
    menuButton(m, 'Full refresh…', fullRefresh, busy);
    menuButton(m, 'Check links due', () => run('check_links', { all: false }, 'Checking links due…'), busy);
  });
for (const k of ['source', 'platform', 'system'])
  $(k + '-filter').onclick = () => showFilter(k, $(k + '-filter'));
for (const id of ['new-filter', 'release-filter', 'app-filter', 'multi-filter'])
  $(id).onchange = applyFilters;
$('columns-btn').onclick = () =>
  showColumnMenu(
    mainGrid,
    null,
    $('columns-btn').getBoundingClientRect().left,
    $('columns-btn').getBoundingClientRect().bottom
  );
$('search').oninput = () => {
  clearTimeout(searchTimer);
  searchTimer = setTimeout(applyFilters, 120);
};
$('clear-filters').onclick = () => {
  $('search').value = '';
  for (const k of Object.keys(filters)) {
    filterAll[k] = true;
    filters[k] = new Set(filterOptions[k].map((x) => x[0]));
    updateFilterLabel(k);
  }
  for (const id of ['new-filter', 'release-filter', 'app-filter', 'multi-filter']) $(id).checked = false;
  applyFilters();
};
$('open-repo').onclick = () => openUrls(selectedURLs());
$('open-pages').onclick = () => openUrls(selectedPages());
$('open-quiver').onclick = () => openUrls(quiverPages());
$('copy-urls').onclick = copyURLs;
$('wait-selected').onclick = () => decisionDialog('waiting');
$('link-selected').onclick = linkDialog;
$('blacklist-selected').onclick = () => decisionDialog('blacklist');
$('clear-selected').onclick = () => applyDecision('clear');
$('add-account-btn').onclick = async () => {
  const value = $('add-account').value.trim();
  if (!value) {
    notify('Enter an X handle or profile URL.');
    return;
  }
  await accountAction('add', [value]);
  $('add-account').value = '';
};
$('add-account').onkeydown = (e) => {
  if (e.key === 'Enter') $('add-account-btn').click();
};
$('all-accounts-btn').onclick = () => accountGrid.selectIds([]);
document.addEventListener('pointerdown', (e) => {
  if (!$('menu-layer').contains(e.target) && !(menuOwner && menuOwner.contains(e.target))) closeMenu();
});
document.addEventListener('keydown', (e) => {
  if (e.key === 'Escape' && !$('menu-layer').hidden) {
    e.preventDefault();
    closeMenu();
    return;
  }
  if ($('modal').open) return;
  let ctrl = e.ctrlKey || e.metaKey,
    key = e.key.toLowerCase(),
    editing = /^(INPUT|TEXTAREA|SELECT)$/.test(e.target.tagName) || e.target.isContentEditable;
  if (e.altKey && ['f', 'v', 'h'].includes(key)) {
    e.preventDefault();
    (key === 'f' ? fileMenu : key === 'v' ? viewMenu : helpMenu)(
      $(key === 'f' ? 'file-menu' : key === 'v' ? 'view-menu' : 'help-menu')
    );
    return;
  }
  if (e.key === 'F5') {
    e.preventDefault();
    e.shiftKey ? fullRefresh() : run('refresh', { full: false }, 'Refreshing changed sources…');
    return;
  }
  if (ctrl && key === 'f') {
    e.preventDefault();
    $('search').focus();
    $('search').select();
    return;
  }
  if (ctrl && key === 'e') {
    e.preventDefault();
    exportData('view');
    return;
  }
  if (ctrl && key === 'l') {
    e.preventDefault();
    run('check_links', { all: false }, 'Checking links due…');
    return;
  }
  if (ctrl && /^[1-9]$/.test(key)) {
    e.preventDefault();
    switchTab(Object.keys(TABS)[Number(key) - 1]);
    return;
  }
  if (e.key === 'Escape') {
    $('search').value = '';
    applyFilters();
    return;
  }
  if (editing || tab === 'log') return;
  const accountFocus = $('accounts-table').contains(document.activeElement);
  if (ctrl && key === 'a') {
    e.preventDefault();
    let g = accountFocus ? accountGrid : mainGrid;
    g.selection = new Set(g.rows.map((r) => r.id));
    g.change();
    return;
  }
  if (accountFocus) {
    if (e.key === 'Enter') {
      e.preventDefault();
      openURLsAccounts();
    }
    return;
  }
  if (ctrl && key === 'c') {
    e.preventDefault();
    copyURLs();
    return;
  }
  if (e.key === 'Enter') {
    e.preventDefault();
    openUrls(ctrl ? selectedPages() : selectedURLs());
    return;
  }
  if (key === 'q') {
    e.preventDefault();
    openUrls(quiverPages());
    return;
  }
  if (key === 'w' && !busy && tab !== 'linked') {
    e.preventDefault();
    decisionDialog('waiting');
    return;
  }
  if (key === 'l' && !busy) {
    e.preventDefault();
    linkDialog();
    return;
  }
  if (e.key === 'Delete' && !busy) {
    e.preventDefault();
    if (SITE_TABS.has(tab) || tab === 'twitter') decisionDialog('blacklist');
    else if (['waiting', 'blacklist', 'linked'].includes(tab)) applyDecision('clear');
    return;
  }
  if (e.key === 'Backspace' && ['waiting', 'blacklist', 'linked'].includes(tab) && !busy) {
    e.preventDefault();
    applyDecision('clear');
  }
});
async function start() {
  try {
    const events = window.__TAURI__?.event;
    if (events?.listen) {
      await events.listen('scout-progress', (e) => {
        let v = e.payload || {};
        $('progress-area').hidden = false;
        $('progress-text').textContent = v.message || 'Working…';
        if (Number(v.total) > 0) {
          $('progress').max = Number(v.total);
          $('progress').value = Number(v.done) || 0;
        } else $('progress').removeAttribute('value');
        notify(v.message || 'Working…');
      });
      await events.listen('update-progress', (e) => {
        let v = e.payload || {};
        $('progress-area').hidden = false;
        $('progress-text').textContent = 'Downloading verified update…';
        if (v.total) {
          $('progress').max = v.total;
          $('progress').value = v.downloaded || 0;
        }
      });
      await events.listen('update-state', (e) => {
        if (e.payload?.phase === 'installing') $('progress-text').textContent = 'Installing verified update…';
      });
    }
    await loadSnapshot();
    checkUpdates(false);
  } catch (e) {
    prepare();
    applyFilters();
    notify('Could not load catalog: ' + e, true);
  }
}
window.addEventListener('focus', () => {
  if (Date.now() - lastSnapshotAt > 3000 && !busy && !$('modal').open && !settingsDirty && !saving)
    loadSnapshot(true).catch(() => {});
});
start();
