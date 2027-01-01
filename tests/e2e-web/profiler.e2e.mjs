/** Both profiler web UIs in real browsers: the CLI's `serve` page and the
 * server-rendered atto-profiler-web. */
import test, { before } from 'node:test';
import assert from 'node:assert/strict';
import { mkdtempSync, writeFileSync } from 'node:fs';
import { connect } from 'node:net';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import { ENGINES, build, openPage, start } from './harness.mjs';

// Two branches join: 1 -> 3 -> 4 costs 5+40+7, 1 -> 2 -> 4 costs 5+30+7.
const TRACE = JSON.stringify({ complete: true, dropped: 0, segments: [
  { id: 1, work_ns: 5, predecessors: [] }, { id: 2, work_ns: 30, predecessors: [1] },
  { id: 3, work_ns: 40, predecessors: [1] }, { id: 4, work_ns: 7, predecessors: [2, 3] }] });
const file = join(mkdtempSync(join(tmpdir(), 'atto-profiler-')), 'trace.json');
let web, cli;
before(() => {
  writeFileSync(file, TRACE);
  web = build('web/Cargo.toml', 'atto-profiler-web');
  cli = build('cli/Cargo.toml', 'atto-profiler');
});

async function serveWeb(t) {
  const server = await start(web, [file, '0'], /Open (http:\/\/127\.0\.0\.1:\d+)\/ .*Bearer ([0-9a-f]{64})/);
  t.after(server.stop);
  return { origin: server.match[1], token: server.match[2] };
}

for (const engine of ENGINES) {
  test(engine + ': the report page shows the longest branch, styled, without errors', async t => {
    const { origin } = await serveWeb(t);
    const page = await openPage(t, engine);
    await page.goto(origin + '/');
    const cell = name => page.locator('tr', { has: page.getByRole('rowheader', { name, exact: true }) }).locator('td').textContent();
    assert.equal(await cell('segment_count'), '4');
    assert.equal(await cell('total_work_ns'), '82');
    assert.equal(await cell('critical_path_work_ns'), '52');
    assert.match(await page.locator('body').textContent(), /Critical path: 1 → 3 → 4/);
    assert.equal(await page.locator('table').evaluate(node => getComputedStyle(node).borderCollapse), 'collapse',
      'the stylesheet is allowed by the page policy');
    assert.deepEqual(page.problems, []);
  });

  test(engine + ': pasting a trace and pressing Analyze shows its result', {
    // Referrer-Policy: no-referrer makes browsers send "Origin: null" with the
    // form, and the server answers 403 to any Origin that is not its own.
    todo: 'known bug: the Analyze form is refused in every browser'
  }, async t => {
    const { origin } = await serveWeb(t);
    const page = await openPage(t, engine);
    await page.goto(origin + '/');
    await page.fill('#trace', JSON.stringify({ complete: true, dropped: 0, segments: [{ id: 9, work_ns: 11, predecessors: [] }] }));
    const [response] = await Promise.all([page.waitForNavigation(), page.click('button[type=submit]')]);
    assert.equal(response.status(), 200, 'sent Origin: ' + (await response.request().allHeaders()).origin);
    assert.match(await page.locator('body').textContent(), /Critical path: 9/);
  });

  test(engine + ': `atto-profiler serve` loads the report with the token from its link', async t => {
    const server = await start(cli, ['serve', '--trace', file, '--port', '0'], /(http:\/\/127\.0\.0\.1:\d+\/)#token=\S+/);
    t.after(server.stop);
    const page = await openPage(t, engine);
    await page.goto(server.match[0]);
    await page.waitForFunction(() => document.getElementById('out').textContent !== 'loading…');
    assert.equal(JSON.parse(await page.locator('#out').textContent()).critical_path_work_ns, 52);

    await page.goto('about:blank');
    await page.goto(server.match[1]);
    await page.waitForFunction(() => document.getElementById('out').textContent !== 'loading…');
    assert.match(await page.locator('#out').textContent(), /missing or bad token/, 'no token, no report');
  });
}

const form = body => ({ method: 'POST', body, headers: { 'content-type': 'application/x-www-form-urlencoded' } });

test('the analyze endpoint accepts JSON and form bodies and rejects bad traces', async t => {
  const { origin } = await serveWeb(t);
  const post = async body => { const r = await fetch(origin + '/analyze', form(body)); return [r.status, await r.text()]; };
  for (const body of [TRACE, 'trace=' + encodeURIComponent(TRACE), new URLSearchParams({ trace: TRACE }).toString()]) {
    const [status, text] = await post(body);
    assert.equal(status, 200);
    assert.match(text, /<td>52<\/td>/);
  }
  assert.match((await post('trace=%7Bnot-json'))[1], /Trace rejected/);
  assert.equal((await post('other=1'))[0], 400);
  const cycle = JSON.stringify({ complete: true, dropped: 0, segments: [
    { id: 1, work_ns: 1, predecessors: [2] }, { id: 2, work_ns: 1, predecessors: [1] }] });
  assert.match((await post(cycle))[1], /Trace rejected/);
});

/** Send bytes that fetch() would refuse to send, and return whatever comes back. */
function raw(origin, body) {
  const { hostname, port, host } = new URL(origin);
  return new Promise((resolve, reject) => {
    const socket = connect(Number(port), hostname);
    let reply = '';
    socket.setTimeout(5_000, () => socket.destroy());
    socket.on('data', chunk => { reply += chunk; });
    socket.on('error', reject);
    socket.on('close', () => resolve(reply));
    socket.end('POST /analyze HTTP/1.1\r\nHost: ' + host + '\r\nConnection: close\r\nContent-Length: ' +
      Buffer.byteLength(body) + '\r\n\r\n' + body);
  });
}

test('a stray percent sign before a non-ASCII character still gets an answer', {
  todo: 'known bug: url_decode slices inside the character and panics, so the connection drops with no reply'
}, async t => {
  const { origin } = await serveWeb(t);
  assert.match(await raw(origin, 'trace=%é1'), /^HTTP\/1\.1 [24]00 /);
});

test('the report API needs the right token, once, and never through the address', async t => {
  const { origin, token } = await serveWeb(t);
  const get = (path, headers = {}) => fetch(origin + path, { headers }).then(response => response.status);
  assert.equal(await get('/api/report'), 401);
  assert.equal(await get('/api/report', { authorization: 'Bearer ' + 'f'.repeat(64) }), 401);
  assert.equal(await get('/api/report', { authorization: 'Bearer ' + token }), 200);
  assert.equal(await get('/api/report?token=' + token, { authorization: 'Bearer ' + token }), 400);
  assert.equal(await get('/', { origin: 'http://attacker.test' }), 403);
});
