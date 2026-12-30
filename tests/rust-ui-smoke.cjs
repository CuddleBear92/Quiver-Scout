const { chromium } = require('playwright');
const assert = require('node:assert/strict');
const path = require('node:path');
(async () => {
  const browser = await chromium.launch({
    ...(process.env.QUIVER_CHROMIUM_PATH ? { executablePath: process.env.QUIVER_CHROMIUM_PATH } : {}),
    headless: true,
    args: ['--no-sandbox'],
  });
  const page = await browser.newPage({ viewport: { width: 1450, height: 900 } });
  let errors = [];
  page.on('pageerror', (e) => errors.push(e.message));
  await page.addInitScript(() => {
    const rows = Array.from({ length: 10000 }, (_, i) => ({
      key: 'github.com/demo/repo' + i,
      url: 'https://github.com/demo/repo' + i,
      title: 'Project ' + String(i).padStart(5, '0'),
      game: 'Game ' + (i % 150),
      platform: i % 2 ? 'Nintendo 64' : 'PlayStation 2',
      method: 'Recomp',
      author: 'demo',
      sources: i % 3 ? ['recomplauncher'] : ['decompbuddy', 'unbaked'],
      pages: { recomplauncher: 'https://example.test/' + i },
      listings: { recomplauncher: { released: '2026-12-01', version: '1', extra: { stars: i } } },
      stars: i,
      released: i % 2 ? '2026-12-01' : '',
      runs_on: i % 4 ? 'PC' : 'Linux',
      first_seen: i < 50 ? '2026-12-29' : 'initial',
      in_quiver: [],
      same_app: [],
      same_game: [],
      supported_host: true,
      listed: true,
    }));
    rows.push(
      {
        ...rows[0],
        key: 'example.test/project',
        url: 'https://example.test/project',
        title: 'Unsupported project',
        supported_host: false,
      },
      {
        ...rows[0],
        key: 'github.com/down/repo',
        title: 'Down project',
        link: {
          status: 'gone',
          checked: '2026-12-29',
          replacements: [{ url: 'https://codeberg.org/down/repo', how: 'same name' }],
        },
      },
      {
        ...rows[0],
        key: 'github.com/wait/repo',
        title: 'Waiting demo',
        decision: { list: 'waiting', reason: 'release', note: 'waiting note' },
      },
    );
    const snap = {
      version: '0.2.2',
      rows,
      quiver: [
        {
          key: 'github.com/q/foo',
          url: 'https://github.com/q/foo',
          title: 'Quiver game',
          game: 'Game 1',
          slug: 'qfoo',
          page: 'https://quiverlauncher.com/qfoo',
        },
        {
          key: 'github.com/down/repo',
          url: 'https://github.com/down/repo',
          title: 'Down Quiver game',
          game: 'Game 2',
          slug: 'dqfoo',
          link: { status: 'gone', checked: '2026-12-29' },
        },
      ],
      settings: { theme: 'dark', twitter_accounts: ['Sample'], check_updates: false },
      stats: { refreshed_at: '2026-12-29' },
      logs: ['Started', 'Done'],
      twitter: {
        accounts: { Sample: { read: '2026-12-29', complete: true, posts_on_x: 1 } },
        posts: [
          {
            id: '1',
            account: 'Sample',
            author: 'Sample',
            date: '2026-12-29',
            text: 'Synthetic post',
            game: 'Game 1',
            links: [rows[1].url],
            url: 'https://x.com/Sample/status/1',
            likes: 3,
          },
        ],
      },
    };
    function mergeSettings(target, incoming) {
      for (const [key, value] of Object.entries(incoming)) {
        if (value && !Array.isArray(value) && typeof value === 'object' &&
            target[key] && !Array.isArray(target[key]) && typeof target[key] === 'object') {
          mergeSettings(target[key], value);
        } else target[key] = structuredClone(value);
      }
    }
    window.calls = [];
    window.__TAURI__ = {
      event: { listen: async () => () => {} },
      core: {
        invoke: async (cmd, { action, payload }) => {
          window.calls.push({ action, payload });
          switch (action) {
            case 'snapshot':
              return structuredClone(snap);
            case 'save_settings':
              mergeSettings(snap.settings, payload.settings);
              return {};
            case 'decision':
              for (const c of rows.filter((r) => payload.keys.includes(r.key))) {
                if (payload.kind === 'clear') delete c.decision;
                else {
                  c.decision = { list: payload.kind, reason: payload.reason, note: payload.note };
                  if (payload.kind === 'linked') {
                    c.decision.quiver = payload.app_slug;
                    c.linked_app = snap.quiver.find((q) => q.slug === payload.app_slug);
                  }
                }
              }
              return structuredClone(snap);
            case 'update_check':
              return {
                currentVersion: '0.2.2',
                channel: 'stable',
                available: false,
                status: 'upToDate',
                message: 'Newest build',
                releaseUrl: 'https://github.com/CuddleBear92/Quiver-Scout/releases/latest',
              };
            case 'tokens_status':
              return { github: { configured: true }, gitlab: { configured: false } };
            case 'test_token':
              return { message: 'Works: fixture' };
            case 'pick_file':
              return '/tmp/demo.csv';
            case 'refresh':
            case 'check_links':
            case 'live_check':
            case 'replacements':
            case 'twitter_account':
              return structuredClone(snap);
            default:
              return { message: 'Done' };
          }
        },
      },
    };
  });
  await page.route('http://quiver.test/**', (r) => {
    const name = new URL(r.request().url()).pathname.slice(1) || 'index.html';
    const ext = name.split('.').at(-1);
    return r.fulfill({
      path: path.join(__dirname, '..', 'ui', name),
      contentType:
        { html: 'text/html', js: 'text/javascript', css: 'text/css', png: 'image/png' }[ext] ||
        'application/octet-stream',
    });
  });
  await page.goto('http://quiver.test');
  await page.waitForFunction(() => document.querySelector('#tabs button .badge')?.textContent === '10,000');
  console.log(
    'initial',
    await page.locator('#tabs button').allTextContents(),
    'visible rows',
    await page.locator('#project-table tr.row').count(),
  );
  assert((await page.locator('#project-table tr.row').count()) < 100);
  assert((await page.locator('#version').textContent()).includes('0.2.2'));
  assert.equal(await page.evaluate(() => window.calls.filter(c => c.action === 'update_check').length), 0);
  await page.locator('#version').click();
  await page.locator('#modal-footer button').filter({hasText:'Release page'}).click();
  await page.waitForFunction(() => window.calls.some(c => c.action === 'open_url' && c.payload.url.endsWith('/releases/latest')));
  await page.locator('#modal-footer button').filter({hasText:'Close'}).click();
  // Use real mouse double-clicks: replacing the first-click target would
  // suppress the second click's native dblclick event.
  await page.locator('#project-table tr.row').first().dblclick();
  await page.waitForFunction(() => window.calls.some(c => c.action === 'open_url' &&
    c.payload.url === 'https://github.com/demo/repo0'));
  await page.locator('#project-table').evaluate((n) => (n.scrollTop = 220000));
  await page.waitForFunction(
    () => Number(document.querySelector('#project-table tr.row')?.dataset.index) > 6500,
  );
  assert((await page.locator('#project-table tr.row').count()) < 100);
  await page.locator('#search').fill('project 00001');
  await page.waitForTimeout(200);
  assert.equal(await page.locator('#project-table tr.row').count(), 1);
  await page.locator('#project-table tr.row').click();
  assert((await page.locator('#details').textContent()).includes('Project 00001'));
  await page.keyboard.press('w');
  await page.locator('#modal textarea').fill('Keep waiting');
  await page.locator('#modal-footer .primary').click();
  await page.waitForFunction(() => document.querySelector('#status-line').textContent.includes('Waiting 1'));
  await page.locator('#clear-filters').click();
  await page.locator('#tabs button[data-tab=waiting]').click();
  await page.locator('#project-table tr').filter({ hasText: 'Project 00001' }).click();
  assert((await page.locator('#details').textContent()).includes('Keep waiting'));
  await page.keyboard.press('Backspace');
  await page.waitForFunction(() => document.querySelector('#status-line').textContent.includes('Restored 1'));
  await page.locator('#tabs button[data-tab=missing]').click();
  await page.locator('#project-table th').filter({ hasText: 'Stars' }).click();
  assert((await page.locator('#project-table tr.row').first().textContent()).includes('Project 09999'));
  await page.locator('#project-table th').filter({ hasText: 'Stars' }).click();
  assert((await page.locator('#project-table tr.row').first().textContent()).includes('Project 00001'));
  await page.locator('#project-table th').filter({ hasText: 'Stars' }).click();
  assert((await page.locator('#project-table tr.row').first().textContent()).includes('Project 00000'));
  await page.locator('#source-filter').click();
  await page.locator('#menu-layer button').filter({ hasText: 'No sites' }).click();
  assert.equal(await page.locator('#project-table tr.row').count(), 0);
  await page.locator('#clear-filters').click();
  assert((await page.locator('#project-table tr.row').count()) > 10);
  await page.locator('#columns-btn').click();
  await page.locator('#menu-layer label').filter({ hasText: 'Version' }).locator('input').click();
  assert.equal(await page.locator('#project-table th').filter({ hasText: 'Version' }).count(), 0);
  await page.keyboard.press('Escape');
  // The native store merges settings recursively, so Reset must explicitly
  // persist defaults rather than merely deleting a key in memory.
  await page.waitForFunction(() => window.calls.some(c => c.action === 'save_settings' &&
    c.payload.settings.hidden_columns?.missing?.includes('version')));
  await page.locator('#columns-btn').click();
  await page.locator('#menu-layer button').filter({ hasText: 'Reset columns' }).click();
  await page.waitForFunction(() => {
    const saves = window.calls.filter(c => c.action === 'save_settings');
    const defaults = saves.at(-1)?.payload.settings;
    return defaults?.column_widths?.missing?.title > 0 && !defaults.hidden_columns.missing.includes('version');
  });
  await page.locator('#refresh-btn').click();
  await page.waitForFunction(() => window.calls.some(c => c.action === 'refresh') &&
    !document.getElementById('refresh-btn').disabled);
  assert.equal(await page.locator('#project-table th').filter({ hasText: 'Version' }).count(), 1);

  await page.locator('#tabs button[data-tab=twitter]').click();
  assert((await page.locator('#accounts-table tr.row').textContent()).includes('@Sample'));
  assert((await page.locator('#project-table tr.row').textContent()).includes('Synthetic post'));
  await page.locator('#project-table tr.row').click();
  assert((await page.locator('#details').textContent()).includes('Synthetic post'));
  await page.locator('#settings-btn').click();
  await page.locator('.settings-tabs button').filter({ hasText: 'API keys' }).click();
  assert.equal(await page.locator('input[type=password]').count(), 2);
  assert(
    (await page.locator('input[type=password]').first().getAttribute('placeholder')).includes('Configured'),
  );
  await page.locator('.settings-tabs button').filter({ hasText: 'Appearance' }).click();
  await page.locator('input[value=light]').check();
  await page.locator('#modal-footer .primary').click();
  await page.waitForFunction(() => document.documentElement.dataset.theme === 'light');
  await page.locator('#view-menu').click();
  await page.locator('#menu-layer button').filter({ hasText: 'Dark theme' }).click();
  await page.locator('#tabs button[data-tab=missing]').click();
  await page.locator('#project-table').evaluate((n) => {
    n.scrollTop = 0;
    n.scrollLeft = 0;
  });
  await page.locator('#project-table tr.row').first().click();
  if (process.env.QUIVER_UI_SCREENSHOT) await page.screenshot({ path: process.env.QUIVER_UI_SCREENSHOT });
  console.log('errors', errors, 'calls', await page.evaluate(() => window.calls.map((c) => c.action)));
  assert.deepEqual(errors, []);
  await browser.close();
})().catch((e) => {
  console.error(e);
  process.exit(1);
});
