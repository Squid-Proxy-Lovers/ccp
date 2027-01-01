// SPDX-License-Identifier: AGPL-3.0-or-later
// Optional real-server smoke test. Run with Node 24 and Playwright Chromium:
// node tests/panel_browser.mjs /path/to/compiled/server
// Set CCP_SETUP_SHOTS to a directory for screenshots of unclaimed setup only.
// The server and all records are disposable. Never pass an existing instance.
import {strict as assert} from 'node:assert';
import {spawn} from 'node:child_process';
import {once} from 'node:events';
import {mkdir, mkdtemp, rm} from 'node:fs/promises';
import {tmpdir} from 'node:os';
import {join, resolve} from 'node:path';
import {createInterface} from 'node:readline';
import {DatabaseSync} from 'node:sqlite';
import {test} from 'node:test';
import {chromium} from 'playwright';

async function pendingSetup(t) {
  const root = await mkdtemp(join(tmpdir(), 'ccp-panel-'));
  const browser = await chromium.launch();
  const env = {...process.env, CCP_MAX_CONNECTIONS: '73', CCP_MANAGER: 'local'};
  delete env.CCP_MANAGER_CHAT_SOCKET;
  const child = spawn(resolve(process.argv[2] ?? 'target/debug/server'), [
    'up', '--data-dir', root, '--https-listen', '127.0.0.1:0',
    '--mtls-listen', '127.0.0.1:0', '--name', '127.0.0.1',
  ], {env, stdio: ['ignore', 'pipe', 'ignore']});
  const exit = once(child, 'close');
  t.after(async () => {
    await browser.close();
    if (child.exitCode === null) child.kill('SIGINT');
    await exit;
    await rm(root, {recursive: true, force: true});
  });
  let address;
  for await (const line of createInterface({input: child.stdout})) {
    if (line.startsWith('Open: ')) { address = new URL(line.slice(6)); break; }
  }
  assert.equal(address?.hostname, '127.0.0.1');
  assert.equal(address.protocol, 'https:');
  const errors = [];
  async function open(path) {
    const context = await browser.newContext({
      ignoreHTTPSErrors: true, reducedMotion: 'reduce', viewport: {width: 1360, height: 880},
    });
    await context.route('**/*', route => new URL(route.request().url()).origin === address.origin
      ? route.continue() : route.abort());
    const page = await context.newPage();
    page.setDefaultTimeout(10000);
    page.on('pageerror', error => errors.push(error.name));
    await page.goto(new URL(path, address).href);
    return page;
  }
  return {page: await open(address), open, errors, dbPath: join(root, 'ccp.sqlite3')};
}

async function dismissWelcome(page, escape = false) {
  const welcome = page.getByRole('dialog', {name: 'Workspace created', exact: true});
  await welcome.waitFor();
  assert.equal(await welcome.count(), 1);
  assert.ok(await welcome.getByText(/sign in again with your workspace owner key/i).isVisible());
  assert.ok(await welcome.evaluate(el => !el.textContent.includes('ccp_admin_') && !el.querySelector('input')));
  assert.ok(await page.getByRole('button', {name: 'View keys'}).evaluate(el => el === document.activeElement));
  if (escape) await page.keyboard.press('Escape');
  else await button(welcome, 'View keys').click();
  await welcome.waitFor({state: 'hidden'});
  await page.waitForFunction(() => document.activeElement?.id === 'setup-title');
  assert.ok(await page.getByRole('heading', {name: 'Save both keys'}).isVisible());
  assert.equal(await page.getByRole('checkbox').isChecked(), false);
}

async function fixture(t) {
  const {page, open, errors, dbPath} = await pendingSetup(t);
  await page.locator('#setup-workspace').fill('Atlas');
  await page.locator('#setup-operator').fill('Sam');
  const claimed = page.waitForResponse(r => r.url().endsWith('/setup/claim'));
  await button(page, 'Create workspace').click();
  const {data} = await (await claimed).json();
  await dismissWelcome(page);
  const revisit = await open('/admin/setup');
  await revisit.getByRole('heading', {name: 'CCP is already set up'}).waitFor();
  assert.equal(await revisit.getByRole('dialog').count(), 0);
  await revisit.close();
  await page.getByRole('checkbox').check();
  assert.equal(await page.getByRole('dialog', {name: 'Workspace created'}).count(), 0);
  await button(page, 'Open workspace').click();
  await page.getByRole('heading', {name: 'Overview', exact: true}).waitFor();
  return {page, open, errors, account: data, dbPath};
}

const button = (area, name) => area.getByRole('button', {name, exact: true});
async function navigate(page, name) {
  const nav = page.getByRole('navigation', {name: 'Main'});
  await button(nav, name).click();
  await button(nav, name).and(page.locator('[aria-current="page"]')).waitFor();
}

test('help opens GitHub privately without interrupting setup or joining', {timeout: 45000}, async t => {
  const {page, open, errors} = await pendingSetup(t);
  for (const [form, topic, input] of [
    [page, 'server', '#setup-workspace'],
    [await open('/join'), 'join', '#join-link'],
  ]) {
    const field = form.locator(input);
    await field.fill('Keep this draft');
    const link = form.getByRole('link', {name: /guide \(opens in a new tab\)/i});
    assert.equal(await link.getAttribute('target'), '_blank');
    assert.ok((await link.getAttribute('rel')).split(' ').includes('noreferrer'));
    const href = await link.getAttribute('href');
    const url = new URL(href);
    assert.equal(url.origin, 'https://github.com');
    assert.ok(url.pathname.startsWith('/Squid-Proxy-Lovers/ccp/blob/'));
    assert.ok(url.pathname.endsWith('/getting-started/' + topic + '.md'));
    assert.equal(url.search + url.hash, '');
    assert.ok((await link.getAttribute('rel')).split(' ').includes('noopener'));
    assert.equal(await form.locator('main summary').filter({hasText: /guide|how to join|after enrollment/i}).count(), 0);
    const box = await field.boundingBox();
    // Intercept the external navigation so the test stays offline.
    let visited = false;
    await form.context().route(href, route => {
      visited = true;
      assert.equal(route.request().headers().referer, undefined);
      return route.fulfill({contentType: 'text/html', body: '<main>Guide</main>'});
    });
    const opened = form.context().waitForEvent('page');
    await link.click();
    const guide = await opened;
    await guide.getByText('Guide', {exact: true}).waitFor();
    assert.ok(visited);
    assert.equal(guide.url(), href);
    assert.equal(await guide.evaluate(() => window.opener === null && !document.referrer), true);
    await guide.close();
    assert.equal(await field.inputValue(), 'Keep this draft');
    assert.deepEqual(await field.boundingBox(), box);
  }
  assert.deepEqual(errors, []);
});

test('an unconfirmed workspace never announces success or retries a claim', {timeout: 30000}, async t => {
  const {page, errors} = await pendingSetup(t);
  let attempts = 0;
  await page.route('**/api/v1/setup/claim', route => {
    attempts++;
    return route.fulfill({json: {api_version: 1, data: {}}});
  });
  await page.locator('#setup-workspace').fill('Unconfirmed');
  await page.locator('#setup-operator').fill('Sam');
  await button(page, 'Create workspace').click();
  await page.getByRole('heading', {name: 'Check setup status'}).waitFor();
  assert.equal(await page.getByRole('dialog').count(), 0);
  await button(page, 'Check status').click();
  await page.locator('#setup-workspace').waitFor();
  assert.equal(await page.getByRole('dialog').count(), 0);
  assert.equal(attempts, 1);
  assert.deepEqual(errors, []);
});

test('first workspace previews a template without claiming or publishing', {timeout: 60000}, async t => {
  const {page, dbPath, errors} = await pendingSetup(t);
  const db = new DatabaseSync(dbPath, {readOnly: true});
  t.after(() => db.close());
  let claims = 0, previews = 0;
  page.on('request', request => {
    if (request.url().endsWith('/setup/claim')) claims++;
    if (request.url().endsWith('/setup/preview')) previews++;
  });
  const pending = () => {
    assert.equal(claims, 0);
    assert.equal(db.prepare('SELECT claimed_at FROM ccp_setup_reservation').get().claimed_at, null);
    assert.equal(db.prepare('SELECT count(*) AS n FROM ccp_workspaces').get().n, 0);
    assert.equal(db.prepare('SELECT count(*) AS n FROM ccp_admin_keys').get().n, 0);
  };
  // End at phone width so the controls are exercised there as well.
  async function checkLayout(stage) {
    for (const [width, height] of [[1360, 880], [320, 720], [390, 844]]) {
      await page.setViewportSize({width, height});
      await page.evaluate(async () => {
        await document.fonts.ready;
        window.scrollTo(0, 0);
        await new Promise(resolve => requestAnimationFrame(() => requestAnimationFrame(resolve)));
      });
      assert.ok(await page.evaluate(() => document.documentElement.scrollWidth <= innerWidth),
        `${stage} overflows at ${width}px`);
      const wordmark = page.getByText('Cephalopod Coordination Platform', {exact: true}).filter({visible: true});
      assert.ok(await wordmark.count(), 'full product name is present');
      // With no custom accent, the signed-out canvas, controls and mark stay neutral.
      const colors = await page.locator('.stage-grid').evaluate(element => {
        const style = getComputedStyle(element);
        const ctx = document.createElement('canvas').getContext('2d', {willReadFrequently: true});
        return ['--background', '--foreground', '--card', '--muted', '--primary', '--ring'].map(token => {
          ctx.fillStyle = style.getPropertyValue(token).trim();
          ctx.fillRect(0, 0, 1, 1);
          const [r, g, b] = ctx.getImageData(0, 0, 1, 1).data;
          return [token, r, g, b];
        });
      });
      for (const [token, r, g, b] of colors) {
        assert.ok(r === g && g === b, `${token} must be neutral in the default theme`);
      }
      if (stage === 'initial') {
        const footer = await page.locator('footer').boundingBox();
        assert.ok(footer && footer.height <= 44, 'setup help and sign-in stay on one line');
      }
      if (stage === 'picker') {
        const choices = await page.locator('main button[aria-pressed]').all();
        assert.equal(choices.length, 4);
        for (const choice of choices) {
          const bounds = await choice.boundingBox();
          assert.ok(bounds && bounds.y >= 0 && bounds.y + bounds.height <= height, 'picker fits the viewport');
        }
      }
      pending();
      if (process.env.CCP_SETUP_SHOTS) {
        assert.equal(await page.locator('#setup-owner-key, #setup-instance-key').count(), 0);
        const path = join(process.env.CCP_SETUP_SHOTS, `setup-${stage}-${width}.png`);
        await mkdir(process.env.CCP_SETUP_SHOTS, {recursive: true});
        await page.screenshot({path, fullPage: true});
      }
    }
  }

  await page.locator('#setup-template').waitFor();
  await checkLayout('initial');
  await page.locator('#setup-workspace').fill('Atlas');
  await page.locator('#setup-operator').fill('Sam');
  const trigger = page.locator('#setup-template');
  await trigger.press('Enter');
  const picker = page.getByRole('heading', {name: 'Choose a template'});
  await picker.waitFor();
  const active = page.locator('main button[aria-pressed="true"]');
  assert.equal(await active.getAttribute('id'), 'template-empty');
  await page.keyboard.press('Tab');
  assert.equal(await page.locator(':focus').getAttribute('id'), 'template-empty');
  await page.keyboard.press('Tab');
  assert.equal(await page.locator(':focus').getAttribute('id'), 'template-code-review');
  await page.keyboard.press('Shift+Tab');
  await page.keyboard.press('Shift+Tab');
  await page.keyboard.press('Enter');
  await picker.waitFor({state: 'hidden'});
  assert.equal(await page.locator(':focus').getAttribute('id'), 'setup-template');
  await trigger.press('Enter');
  for (const id of ['empty', 'code-review', 'research-handoff', 'hill-climbing']) {
    await page.locator('#template-' + id).waitFor();
  }
  await checkLayout('picker');

  await page.locator('#template-hill-climbing').click();
  const objective = page.locator('#template-objective');
  const preview = page.locator('#preview-template');
  assert.equal(await objective.inputValue(), '');
  if (await preview.isEnabled()) await preview.click();
  assert.ok(await preview.isDisabled() || await objective.evaluate(input =>
    !input.validity.valid || input.getAttribute('aria-invalid') === 'true'));
  assert.equal(previews, 0);
  await objective.fill('Reduce build time');
  await page.getByText('Experiment settings', {exact: true}).click();
  await page.locator('#template-runs').fill('5');
  await preview.click();
  await page.locator('#use-template').waitFor();
  const draftHint = page.getByText(/Guidance remains a draft/);
  const firstBook = page.locator('main details').first();
  const info = firstBook.getByRole('button', {name: 'About Guidance draft'});
  assert.ok(await info.isHidden());
  assert.ok(await draftHint.isHidden());
  assert.equal(await page.getByText(/Guidance stays in a draft/).count(), 0);
  await firstBook.locator('summary').click();
  await page.getByText(/Required runs: 5/).waitFor();
  assert.ok(await firstBook.getByText('Guidance draft', {exact: true}).isVisible());
  assert.ok(await draftHint.isHidden());
  await info.press('Enter');
  assert.equal(await draftHint.count(), 1);
  assert.ok(await draftHint.isVisible());
  assert.ok(await page.evaluate(() => document.documentElement.scrollWidth <= innerWidth));
  await page.keyboard.press('Escape');
  assert.ok(await draftHint.isHidden());
  assert.ok(await info.evaluate(el => el === document.activeElement));
  await firstBook.locator('summary').click();
  assert.ok(await draftHint.isHidden());
  await button(page, 'Back').click();
  assert.equal(await objective.inputValue(), 'Reduce build time');
  await button(page, 'Back').click();

  await page.locator('#template-research-handoff').click();
  await preview.click();
  await page.getByText('research: investigation', {exact: true}).waitFor();
  await page.locator('#use-template').click();
  await page.locator('#setup-template').click();
  assert.equal(await active.getAttribute('id'), 'template-research-handoff');
  await page.locator('#template-empty').click();
  await page.locator('#setup-template').getByText('Blank workspace').waitFor();
  await page.locator('#setup-template').click();
  assert.equal(previews, 2);
  pending();

  await page.setViewportSize({width: 1360, height: 880});
  await page.locator('#template-code-review').click();
  await page.locator('#template-scope').fill('Inbox sync');
  const response = page.waitForResponse(r => r.url().endsWith('/setup/preview'));
  await preview.click();
  const dryRun = await response;
  assert.equal(dryRun.status(), 200);
  assert.equal(dryRun.request().method(), 'POST');
  assert.deepEqual(dryRun.request().postDataJSON(), {name: 'code-review', variables: {scope: 'Inbox sync'}});
  const {data} = await dryRun.json();
  assert.equal(data.shelves.length, 1);
  const [shelf] = data.shelves;
  assert.equal(shelf.name, 'code-review: Inbox sync');
  assert.ok(shelf.books.some(book => book.seed_entries.some(seed => seed.name === 'Guidance draft')));
  await page.locator('#use-template').waitFor();
  await page.getByText(/Inbox sync/).first().waitFor();
  assert.equal(previews, 3);
  await checkLayout('preview');
  await page.locator('#use-template').click();
  assert.equal(await page.locator('#setup-workspace').inputValue(), 'Atlas');
  assert.equal(await page.locator('#setup-operator').inputValue(), 'Sam');
  pending();

  const claimed = page.waitForResponse(r => r.url().endsWith('/setup/claim'));
  await button(page, 'Create workspace').click();
  assert.equal((await claimed).status(), 200);
  await dismissWelcome(page, true);
  assert.equal(await page.getByText('Shown once. Keep both keys private.').count(), 0);
  const keyInfo = button(page, 'How to save your keys');
  const tip = page.getByText(/Save each key separately/);
  assert.ok(await tip.isHidden());
  await keyInfo.press('Enter');
  await tip.waitFor();
  await page.keyboard.press('Escape');
  assert.ok(await tip.isHidden());
  assert.ok(await keyInfo.evaluate(el => el === document.activeElement));
  // Never copy test keys to the system clipboard or expose them in test output.
  await page.evaluate(() => Object.defineProperty(navigator, 'clipboard', {value: {writeText: async () => {}}}));
  const ownerCopy = button(page, 'Copy workspace owner key');
  const adminCopy = button(page, 'Copy instance admin key');
  for (const input of ['#setup-owner-key', '#setup-instance-key']) {
    assert.ok(await page.locator(input).evaluate(field => field.value.includes('•')));
  }
  await ownerCopy.click();
  await ownerCopy.filter({hasText: 'Copied'}).waitFor();
  await adminCopy.click();
  await adminCopy.filter({hasText: 'Copied'}).waitFor();
  assert.equal((await ownerCopy.innerText()).trim(), 'Copy');
  assert.ok(await button(page, 'Open instance administration').isDisabled());
  assert.equal(claims, 1);
  assert.ok(await button(page, 'Open workspace').isDisabled());
  assert.equal(db.prepare('SELECT name FROM ccp_content_shelves').get().name, shelf.name);
  const actual = db.prepare('SELECT b.name AS book, e.name AS entry FROM ccp_content_entries e JOIN ccp_content_books b ON b.id=e.book_id').all();
  assert.deepEqual(actual.map(row => [row.book, row.entry]).sort(),
    shelf.books.flatMap(book => book.seed_entries.map(seed => [book.name, seed.name])).sort());
  assert.equal(db.prepare('SELECT count(*) AS n FROM ccp_guidance_versions').get().n, 0);
  await page.getByRole('checkbox').check();
  assert.equal(await page.getByRole('dialog', {name: 'Workspace created'}).count(), 0);
  await button(page, 'Open workspace').click();
  await page.getByRole('heading', {name: 'Overview', exact: true}).waitFor();
  assert.deepEqual(errors, []);
});

test('workspace, instance and migrated owner flows in the embedded panel', {timeout: 100000}, async t => {
  const {page, open, account, dbPath, errors} = await fixture(t);
  const db = new DatabaseSync(dbPath);
  t.after(() => db.close());
  // A migrated workspace may have no current owner. Only seed the test database.
  const unowned = crypto.randomUUID();
  db.prepare("INSERT INTO ccp_workspaces(id,name,state) VALUES(?,?,'archived')").run(unowned, 'Unassigned');

  await navigate(page, 'Context');
  for (const [kind, name] of [['shelf', 'Observations'], ['book', 'Visits']]) {
    await button(page, 'New ' + kind).click();
    await page.locator('#create-' + kind + '-name').fill(name);
    await button(page, 'Create ' + kind).click();
  }
  await button(page, 'New entry').click();
  await page.locator('#entry-name').fill('Day one');
  await page.locator('#entry-text').fill('First draft');
  await button(page, 'Create entry').click();
  await button(page, 'Edit entry').click();
  await page.locator('#entry-text').fill('Revised notes');
  await button(page, 'Save new revision').click();
  await page.getByText('Revised notes', {exact: true}).first().waitFor();
  await button(page, 'Archive entry').click();
  const confirm = page.getByRole('dialog');
  await confirm.getByText(/permanent/i).waitFor();
  await button(confirm, 'Archive entry').click();
  await page.getByText('Entry archived', {exact: true}).first().waitFor();
  await button(page, 'Archived entries').click();
  await page.getByText('Day one', {exact: true}).first().click();
  await button(page, 'Restore entry').click();
  await button(confirm, 'Restore entry').click();
  await button(page, 'Edit entry').waitFor();

  // A single active day still gets the daily graph. Comparison is optional.
  await navigate(page, 'Overview');
  const compare = button(page, 'Compare with previous period');
  const chart = page.getByRole('slider', {name: 'Inspect daily writes'});
  const activity = page.getByRole('region', {name: 'Entry activity'});
  const metric = activity.getByRole('button', {name: /^Activity metric,/});
  async function checkMetricLayout() {
    // The total belongs to its metric and each summary value to its own row.
    const total = await metric.getByText(/^[0-9,]+$/, {exact:true}).boundingBox();
    const unit = await metric.getByText(/^(entry writes?|entr(y|ies) created)$/).boundingBox();
    assert.ok(total.x + total.width <= unit.x && unit.x - total.x - total.width <= 12);
    assert.ok(Math.abs(total.y + total.height - unit.y - unit.height) < 8);
    const summary = activity.locator('dl > div');
    assert.equal(await summary.count(), 3);
    for (const row of await summary.all()) {
      const label = await row.locator('dt').boundingBox(), value = await row.locator('dd').boundingBox();
      assert.ok(value.x >= label.x + label.width && Math.abs(value.y - label.y) < 3);
    }
  }
  const counts = page.getByRole('region', {name: 'Workspace counts'});
  const writers = page.getByRole('region', {name: 'Top writers'});
  await chart.waitFor();
  assert.equal(await compare.getAttribute('aria-pressed'), 'true');
  assert.match(await chart.getAttribute('aria-valuetext'), /Entry writes 0/);
  await page.getByRole('region', {name: 'Reported work'}).waitFor({state: 'hidden'});
  assert.ok(await button(page.getByRole('navigation', {name: 'Main'}), 'Reported work').isVisible());
  assert.equal(await writers.getByRole('listitem').count(), 1);
  assert.ok((await counts.boundingBox()).x > (await activity.boundingBox()).x);
  await checkMetricLayout();
  // Keep each writer's time and totals beside the name, even for one writer.
  const actions = page.getByRole('region', {name: 'Writes by action'});
  const writer = writers.getByRole('listitem').first();
  async function checkWriterLayout() {
    const name = await writer.locator('bdi').boundingBox();
    const time = await writer.locator('time').boundingBox();
    assert.ok(Math.abs(name.x - time.x) < 1);
    assert.ok(time.y >= name.y + name.height && time.y - name.y - name.height <= 4);
    assert.match(await writer.innerText(), /4\s+writes/);
    assert.match(await writer.innerText(), /100%/);
  }
  await checkWriterLayout();
  const byAction = await actions.boundingBox(), ranking = await writers.boundingBox();
  const sidebar = await counts.boundingBox();
  assert.equal(ranking.x, sidebar.x);
  assert.equal(ranking.width, sidebar.width);
  assert.equal(byAction.x, (await activity.boundingBox()).x);
  assert.equal(byAction.width, (await activity.boundingBox()).width);
  assert.equal(ranking.y, byAction.y);
  assert.equal(ranking.x - (byAction.x + byAction.width), 32);
  const created = actions.getByRole('button', {name: /^Filter by created/});
  await created.click();
  assert.equal(await created.getAttribute('aria-pressed'), 'true');
  assert.equal(await metric.getAttribute('aria-label'), 'Activity metric, 1 entry created');
  await checkMetricLayout();
  await button(actions, 'All writes').click();
  assert.equal(await created.getAttribute('aria-pressed'), 'false');
  await compare.press('Space');
  assert.equal(await compare.getAttribute('aria-pressed'), 'false');
  assert.doesNotMatch(await chart.getAttribute('aria-valuetext'), /Entry writes/);
  await page.getByRole('tab', {name: '7 days'}).click();
  await chart.and(page.locator('[max="6"]')).waitFor();
  assert.equal(await compare.getAttribute('aria-pressed'), 'false');
  await compare.press('Enter');
  await chart.press('ArrowLeft');
  assert.equal(await chart.inputValue(), '5');
  assert.match(await chart.getAttribute('aria-valuetext'), /Entry writes 0/);
  await chart.press('Escape');

  await page.setViewportSize({width: 430, height: 820});
  const month = page.getByRole('tab', {name: '30 days'});
  const held = Promise.withResolvers();
  const hold = async route => { await held.promise; await route.fallback(); };
  const endpoint = '**/api/v1/admin/workspaces/overview';
  await page.route(endpoint, hold);
  const tabY = (await month.boundingBox()).y;
  try {
    await month.click();
    await chart.waitFor({state: 'hidden'});
    assert.equal((await month.boundingBox()).y, tabY);
  } finally {
    held.resolve();
    await page.unroute(endpoint, hold);
  }
  await chart.and(page.locator('[max="29"]')).waitFor();
  await compare.waitFor();
  await page.setViewportSize({width: 320, height: 820});
  await checkWriterLayout();
  await page.evaluate(() => scrollTo(0, 0));
  const actionY = (await actions.boundingBox()).y;
  await chart.focus();
  const readout = activity.locator('[data-inline-inspection]');
  await readout.waitFor();
  assert.equal((await actions.boundingBox()).y, actionY);
  const box = await readout.boundingBox();
  assert.ok(box.y + box.height <= actionY);
  await chart.press('Escape');
  await readout.waitFor({state: 'hidden'});
  await page.getByRole('tab', {name: '90 days'}).click();
  await chart.and(page.locator('[max="89"]')).waitFor();
  assert.equal(await compare.count(), 0);
  await checkMetricLayout();
  assert.ok((await counts.boundingBox()).y > (await activity.boundingBox()).y);
  assert.ok(await page.evaluate(() => document.documentElement.scrollWidth <= innerWidth));
  await button(page, 'Show table').press('Enter');
  await page.getByRole('region', {name: 'Activity table'}).waitFor();
  await button(page, 'Show chart').press('Enter');
  await chart.waitFor();
  await page.setViewportSize({width: 1360, height: 880});

  await navigate(page, 'Guidance');
  const guidance = page.locator('#guidance-workspace');
  await guidance.fill('# Field guide\n\nShare verified observations.');
  await page.getByRole('tab', {name: 'Preview', exact: true}).click();
  await page.getByRole('heading', {name: 'Field guide'}).waitFor();
  await button(page, 'Save guidance').click();
  await page.getByText(/^Saved revision/).first().waitFor();
  await navigate(page, 'Settings');
  assert.equal(await button(page, 'Server details').count(), 0);
  await button(page, 'Set up timed cleanup').click();
  await page.locator('#retention-duration').fill('21');
  await page.locator('#retention-card input[type=checkbox]').check();
  await button(page, 'Enable timed cleanup').click();
  await button(page, 'Disable timed cleanup').click();
  await button(confirm, 'Disable timed cleanup').click();
  await button(page, 'Set up timed cleanup').waitFor();

  const instance = await open('/admin/');
  await instance.locator('#key').fill(account.instance_admin_key.secret);
  await button(instance, 'Sign in').click();
  await navigate(instance, 'Server details');
  await instance.getByText('73', {exact: true}).waitFor();
  await navigate(instance, 'Workspaces');
  await button(instance, 'New workspace').click();
  await instance.locator('#create-workspace-name').fill('Estuary');
  await instance.locator('#create-workspace-identity').selectOption('existing');
  await instance.locator('#create-workspace-owner').fill(account.principal_id);
  await instance.locator('#create-workspace-expiry').selectOption('custom');
  const until = new Date(Date.now() + 3 * 86400000).toISOString().slice(0, 16);
  await instance.locator('#create-workspace-until').fill(until);
  await button(instance, 'Create workspace').click();
  await button(instance, "I've stored it, dismiss").click();
  const row = db.prepare("SELECT owner_admin_id, expires_at FROM ccp_workspaces w JOIN ccp_admin_keys k ON w.id=k.workspace_id WHERE w.name='Estuary'").get();
  assert.equal(row.owner_admin_id, account.principal_id);
  assert.ok(row.expires_at > Date.now() / 1000);

  await button(instance, 'Open Unassigned').click();
  await button(instance, 'Appoint a first owner').click();
  await button(instance, 'Appoint first owner').click();
  await instance.locator('#first-owner').fill('Ivy');
  const owner = () => db.prepare('SELECT owner_admin_id FROM ccp_workspaces WHERE id=?').get(unowned).owner_admin_id;
  await button(instance, 'Review appointment').click();
  await button(instance.getByRole('dialog'), 'Cancel').click();
  assert.equal(owner(), null);
  await button(instance, 'Review appointment').click();
  await button(instance.getByRole('dialog'), 'Appoint owner').click();
  await button(instance, "I've stored it, dismiss").click();
  assert.ok(owner());

  await navigate(instance, 'Workspaces');
  await instance.route('**/admin/workspaces/inspect', async route => {
    await new Promise(done => setTimeout(done, 500));
    await route.continue();
  }, {times: 1});
  await button(instance, 'Open Atlas').click();
  await instance.getByRole('heading', {name: 'Overview', exact: true}).waitFor();
  await navigate(instance, 'Settings');
  await instance.getByText('Connections', {exact: true}).waitFor();
  assert.deepEqual(errors, []);
});

test('Discord registration offers keyless sign-in and keeps direct recovery available', {timeout: 40000}, async t => {
  const {open, errors} = await fixture(t);
  const page = await open('/admin/');
  const key = page.locator('#key');
  await key.waitFor();
  const providers = '**/api/v1/admin/oauth/providers';
  const response = {api_version: 1, data: {providers: ['discord'], discord_signup: true}};
  await page.route(providers, route => route.fulfill({json: response}));
  await page.reload();
  const discord = button(page, 'Continue with Discord');
  await discord.waitFor();
  assert.equal(await page.locator('main p:visible').count(), 0);
  assert.ok(await discord.locator('svg').isVisible());
  assert.equal(await key.count(), 0);
  for (const width of [320, 390, 1280]) {
    await page.setViewportSize({width, height: 820});
    assert.ok(await discord.isVisible());
    assert.ok(await page.evaluate(() => document.documentElement.scrollWidth <= innerWidth));
  }
  await button(page, 'Use an admin key').click();
  await key.fill('draft');
  await button(page, 'Hide admin key').click();
  await button(page, 'Use an admin key').click();
  assert.equal(await key.inputValue(), '');
  await page.unroute(providers);
  await page.route(providers, route => route.abort());
  await page.reload();
  await key.waitFor();
  assert.equal(await discord.count(), 0);
  assert.deepEqual(errors, []);
});

test('Manager history reopens, continues, renames and deletes a scoped chat without replaying tools', {timeout:60000}, async t => {
  const {page, errors} = await fixture(t);
  const panel = page.getByRole('dialog', {name:'Manager',exact:true});
  const input = panel.getByLabel('How can I help?');
  const log = panel.getByRole('log');
  const write = async text => { await input.fill(text); await input.press('Enter'); };
  const list = () => button(panel, 'Chat history').click();
  const opened = title => button(panel, 'Open ' + title);
  const calls = [];
  page.on('request', r => {
    if (r.url().endsWith('/admin/manager/history')) calls.push(r.postDataJSON().operation);
  });
  const title = 'Which model are you?';
  await button(page, 'Open Manager').click();
  await write(title);
  await log.getByText(/No AI model/).waitFor();
  await list();
  await opened(title).waitFor();
  await button(panel, 'Rename ' + title).click();
  await panel.getByLabel('Chat title').fill('Release planning');
  await button(panel, 'Save').click();
  await opened('Release planning').waitFor();
  await button(panel,'New chat').click();
  await write('Show open invitations');
  await log.getByText('0 open').waitFor();
  await list();
  await opened('Show open invitations').waitFor();
  await button(panel,'Close Manager').click();
  await page.reload();
  await button(page, 'Open Manager').click();
  await list();
  await opened('Release planning').waitFor();
  assert.equal(await panel.locator('[data-chat]').count(), 2);
  const search = panel.getByRole('searchbox', {name:'Search chats'});
  await search.fill('no ai model');
  await opened('Show open invitations').waitFor({state:'hidden'});
  await opened('Release planning').click();
  await log.getByText(/No AI model/).waitFor();
  assert.equal(await log.getByText(/0 open/).count(), 0);
  await write('Workspace summary');
  await log.getByText('Active clients').waitFor();
  await list();
  await opened('Release planning').waitFor();
  await button(panel,'Temporary chat').click();
  const saves = () => calls.filter(c=>c==='append').length;
  assert.equal(saves(),6);
  await write('Another private question');
  await log.getByText('Another private question').waitFor();
  await button(panel, 'Close Manager').click();
  await button(page, 'Open Manager').click();
  await list();
  assert.equal(saves(),6);
  await opened('Release planning').waitFor();
  assert.equal(await panel.locator('[data-chat]').count(), 2);
  await opened('Release planning').click();
  await log.getByText('Saved result').waitFor();
  await log.getByText(/No AI model/).waitFor();
  assert.equal(saves(),6);
  assert.equal(await log.getByRole('button').count(),0);
  await list();
  await button(panel,'Delete Release planning').click();
  await button(panel,'Cancel').click();
  await button(panel,'Delete Release planning').click();
  await button(panel,'Delete chat').click();
  await button(panel,'Delete chat').waitFor({state:'hidden'});
  assert.equal(await panel.locator('[data-chat]').count(),1);
  await opened('Release planning').waitFor({state:'hidden'});
  await page.reload();
  await button(page, 'Open Manager').click();
  await list();
  await opened('Show open invitations').waitFor();
  assert.equal(await panel.locator('[data-chat]').count(),1);
  assert.deepEqual(errors, []);
});

test('Manager opens newer turns from another tab before continuing a saved chat', {timeout:60000}, async t => {
  const {page, errors} = await fixture(t);
  const setup = async tab => {
    await button(tab,'Open Manager').click();
    return tab.getByRole('dialog',{name:'Manager', exact:true});
  };
  const begin = async (panel, text) => {
    const input = panel.getByLabel('How can I help?');
    await input.fill(text);
    await input.press('Enter');
  };
  const owner = await setup(page);
  await begin(owner,'Which model are you?');
  await owner.getByRole('log').getByText(/No AI model/).waitFor();
  await button(owner,'Chat history').click();
  await button(owner,'Open Which model are you?').waitFor();
  await button(owner,'Back to chat').click();
  const second = await page.context().newPage();
  await second.goto(page.url());
  const other = await setup(second);
  await button(other,'Chat history').click();
  await button(other,'Open Which model are you?').click();
  await begin(other,'Show open invitations');
  await other.getByRole('log').getByText('0 open').waitFor();
  await button(other,'Chat history').click();
  await button(other,'Open Which model are you?').waitFor();
  await second.close();
  await button(owner,'Chat history').click();
  await button(owner,'Open Which model are you?').click();
  await owner.getByRole('log').getByText(/0 open/).waitFor();
  assert.equal(await owner.getByRole('log').getByText(/No AI model/).count(),1);
  assert.deepEqual(errors,[]);
});

test('trusted activity renews the key cookie and the open account details across tabs', {timeout:60000}, async t => {
  const {page, errors} = await fixture(t);
  const origin = new URL(page.url()).origin;
  const status = origin + '/api/v1/admin/session';
  const path = status + '/activity';
  const activity = [];
  page.context().on('request', request => {
    if (request.url() === path) activity.push([request.method(), request.postData()]);
  });
  const expiry = async () => (await (await page.request.get(status)).json()).data.expires_at;
  const original = await expiry();
  const adminCookie = async () => (await page.context().cookies(origin)).find(c => c.name.startsWith('__Host-ccp_admin_'));
  const before = await adminCookie();
  assert.ok(before && before.secure && before.httpOnly);
  assert.equal(before.sameSite, 'Strict');
  const other = await page.context().newPage();
  await other.goto(origin + '/admin/');
  await other.getByRole('heading', {name:'Overview',exact:true}).waitFor();
  await page.bringToFront();
  const passive = page.waitForResponse(r => r.url() === status);
  await page.evaluate(() => {
    window.dispatchEvent(new Event('focus'));
    window.dispatchEvent(new KeyboardEvent('keydown',{key:'a'}));
    window.dispatchEvent(new MouseEvent('click'));
    window.dispatchEvent(new WheelEvent('wheel'));
  });
  await passive;
  // CCP issues UTC timestamps at one-second resolution.
  await page.waitForTimeout(1100);
  assert.equal(await expiry(), original);
  assert.deepEqual(activity, []);

  const account = page.getByRole('button', {name:/^Account,/});
  const renewal = page.waitForResponse(r => r.url() === path);
  await account.click();
  const renewed = (await (await renewal).json()).data.expires_at;
  assert.ok(renewed > original);
  assert.equal(await expiry(), renewed);
  const after = await adminCookie();
  assert.ok(after.expires > before.expires);
  assert.equal(await page.getByText('24 hours',{exact:true}).count(),1);
  await page.getByRole('menuitem',{name:'Account details'}).click();
  const dialog = page.getByRole('dialog',{name:'Account details'});
  await dialog.getByText('Idle sign-out').waitFor();
  const timestamp = dialog.locator('time');
  assert.equal(Date.parse(await timestamp.getAttribute('datetime')),renewed * 1000);
  await other.bringToFront();
  await other.waitForTimeout(1100);
  const again = other.waitForResponse(r => r.url() === path);
  await other.keyboard.press('Tab');
  const newest = (await (await again).json()).data.expires_at;
  assert.ok(newest > renewed);
  await page.bringToFront();
  await page.evaluate(() => window.dispatchEvent(new Event('focus')));
  await timestamp.and(page.locator('[datetime="' + new Date(newest*1000).toISOString() + '"]')).waitFor();
  assert.deepEqual(activity, [['POST','{}'],['POST','{}']]);
  assert.deepEqual(errors, []);
  await other.close();
});

test('an unattended panel rechecks its deadline and locks without sending activity', {timeout:45000}, async t => {
  const {page, errors} = await fixture(t);
  const status = new URL('/api/v1/admin/session', page.url()).href;
  let renewals = 0;
  page.on('request', request => {
    if (request.url() === status + '/activity') renewals++;
  });
  await page.clock.install();
  await page.reload();
  await page.getByRole('heading', {name:'Overview',exact:true}).waitFor();
  await page.getByRole('button',{name:/^Account,/}).waitFor();
  // The simulated clock controls panel timers, not Chromium's real cookie jar.
  await page.context().clearCookies();
  const expired = page.waitForResponse(r => r.url() === status && r.status() === 401);
  await page.clock.fastForward(86_405_000);
  await expired;
  await page.getByRole('heading', {name:'Sign in again',exact:true}).waitFor();
  assert.equal(renewals,0);
  assert.deepEqual(errors,[]);
});
