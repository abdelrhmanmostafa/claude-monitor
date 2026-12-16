const test = require('node:test');
const assert = require('node:assert');
const fs = require('node:fs');
const vm = require('node:vm');

const source = fs.readFileSync(`${__dirname}/../ui/app.js`, 'utf8');
const MIN = 60_000;

// Runs app.js against a fake page, clock and backend.
function open(world) {
  const text = n => [n.textContent, ...(n.children || []).map(text)].filter(Boolean).join(' ');
  const element = () => ({
    children: [], style: { setProperty() {} }, setAttribute() {},
    append(...c) { this.children.push(...c); }, replaceChildren(...c) { this.children = c; },
  });
  const page = {};
  const timers = [];
  class FakeDate extends Date { static now() { return world.now; } }
  vm.runInNewContext(source, {
    Date: FakeDate,
    document: { getElementById: id => (page[id] ??= element()), createElement: element },
    localStorage: { getItem: () => world.saved ?? null, setItem: (_, v) => { world.saved = v; } },
    setInterval: (fn, ms) => timers.push([fn, ms]),
    window: { __TAURI__: { core: { invoke: async c => {
      if (c === 'get_agents') return [];
      world.requests++;
      if (world.fail) throw world.fail;
      return { five_hour: { utilization: 42, resets_at: new Date(world.now + 60 * MIN).toISOString() } };
    } } } },
  });
  const settle = () => new Promise(setImmediate);
  return {
    settle,
    usage: () => text(page.usage),
    async pass(minutes) {
      for (let i = 0; i < minutes; i++) { world.now += MIN; timers.find(t => t[1] === MIN)[0](); await settle(); }
    },
  };
}

test('keeps the last numbers, slows down when limited, and recovers', async () => {
  const world = { now: 1e12, requests: 0 };
  let app = open(world);
  await app.settle();
  assert.equal(world.requests, 1);
  assert.match(app.usage(), /42%/);

  await app.pass(4);
  assert.equal(world.requests, 1);

  world.fail = 'Usage request failed: HTTP 429 Too Many Requests';
  await app.pass(1);
  assert.equal(world.requests, 2);
  assert.match(app.usage(), /42%.*limiting.*from 5m ago.*Next try in 10m/);

  app = open(world); // reopening must not send a request
  await app.settle();
  assert.equal(world.requests, 2);
  assert.match(app.usage(), /42%/);

  await app.pass(10);
  assert.equal(world.requests, 3);
  await app.pass(19);
  assert.equal(world.requests, 3);

  world.fail = null;
  await app.pass(1);
  assert.equal(world.requests, 4);
  assert.doesNotMatch(app.usage(), /limiting/);
});

test('retries at once after reopening when signed out', async () => {
  const world = { now: 1e12, requests: 0, fail: 'Not logged in.' };
  await open(world).settle();
  world.fail = null;
  const app = open(world);
  await app.settle();
  assert.equal(world.requests, 2);
  assert.match(app.usage(), /42%/);
});
