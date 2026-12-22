import assert from 'node:assert/strict';
import { readdirSync, readFileSync } from 'node:fs';
import { test } from 'node:test';

import {
  JSONError,
  canonicalize,
  diff,
  format,
  parse,
  patch,
  repair,
  stringify,
  version,
} from '../index.js';

const suite = new URL('../../../tests/data/JSONTestSuite/test_parsing/', import.meta.url);

/** Whether a function throws a JSONError with this code. */
const code = (expected) => (error) => error instanceof JSONError && error.code === expected;

test('values', () => {
  assert.deepEqual(parse('{"a": [1, -2.5, true, false, null, "\\u00e9\\n"], "": {}}'), {
    a: [1, -2.5, true, false, null, 'é\n'],
    '': {},
  });
  assert.deepEqual(parse(new TextEncoder().encode('[]')), []);
  assert.equal(parse('"\\ufeffx"'), '\ufeffx');
  assert.throws(() => parse(1), TypeError);
});

test('numbers keep their digits', () => {
  assert.equal(parse('12345678901234567890'), 12345678901234567890n);
  assert.equal(parse('9007199254740991'), 9007199254740991);
  assert.equal(parse('-9007199254740993'), -9007199254740993n);
  assert.equal(parse('1.5e3'), 1500);
  assert.ok(Object.is(parse('-0'), -0));
  assert.deepEqual(parse('[1.50, 1e400]', { number: String }), ['1.50', '1e400']);
  // The caller's function may call back in.
  assert.deepEqual(parse('[1, 2]', { number: (n) => parse(`[${n}]`) }), [[1], [2]]);
});

test('__proto__ is a key like any other', () => {
  const value = parse('{"__proto__": {"admin": true}, "a": 1}');
  assert.equal(Object.getPrototypeOf(value), Object.prototype);
  assert.equal(value.admin, undefined);
  assert.deepEqual(Object.keys(value), ['__proto__', 'a']);
  assert.equal(stringify(value), '{"__proto__":{"admin":true},"a":1}');
});

test('errors', () => {
  assert.throws(
    () => parse('{\n  "é": [1,]\n}'),
    (error) => {
      assert.ok(error instanceof SyntaxError);
      assert.deepEqual([error.code, error.line, error.column, error.offset], ['trailing-comma', 2, 10, 12]);
      assert.match(error.message, /line 2, column 10/);
      assert.ok(error.hint);
      return true;
    },
  );
  assert.throws(() => parse(''), code('empty-input'));
  assert.throws(() => parse('{"a":1,"a":2}', { strict: true }), code('duplicate-key'));
  assert.throws(() => parse('"\\ud800"'), JSONError);
  assert.equal(parse('"\\ud800"', { replaceSurrogates: true }), '\ufffd');
  assert.throws(() => parse('['.repeat(1e6)), code('depth-limit'));
  assert.throws(() => parse('['.repeat(65), { untrusted: true }), code('depth-limit'));
});

test('stringify', () => {
  const value = { a: [1, 2.5, null, true, 'é\n"\\😀'], b: 10n ** 30n, c: {}, d: [] };
  assert.equal(
    stringify(value),
    '{"a":[1,2.5,null,true,"é\\n\\"\\\\😀"],"b":1000000000000000000000000000000,"c":{},"d":[]}',
  );
  assert.equal(stringify({ b: 1, a: 'é' }, { sortKeys: true, ascii: true }), '{"a":"\\u00e9","b":1}');
  assert.equal(stringify([1], { pretty: true }), '[\n  1\n]');
  assert.equal(stringify('x'.repeat(100_000)).length, 100_002);
  const loop = [];
  loop.push(loop);
  for (const bad of [undefined, NaN, Infinity, () => 0, Symbol('s'), new Date(), new Map(), '\ud800', loop, [undefined]]) {
    assert.throws(() => stringify(bad), TypeError);
  }
  const shared = [1];
  assert.equal(stringify([shared, shared]), '[[1],[1]]');
});

test('texts', () => {
  assert.equal(format('{"b":1.50,"a":[]}', { sortKeys: true }), '{\n  "a": [],\n  "b": 1.50\n}');
  assert.equal(format('[ 1.50 ]', { pretty: false }), '[1.50]');
  assert.equal(canonicalize('{"b": 1.50, "a": 1e2}'), '{"a":100,"b":1.5}');
  const repaired = repair("{name: 'Ada', on: True,}");
  assert.deepEqual(JSON.parse(repaired.text), { name: 'Ada', on: true });
  assert.ok(repaired.fixes.length > 3 && repaired.fixes[0].line === 1);
  const [before, after] = ['{"a":1,"b":[1]}', '{"a":2,"b":[1,2]}'];
  assert.equal(patch(before, diff(before, after)), after);
  assert.throws(
    () => patch(before, '[{"op":"remove","path":"/x"}]'),
    (error) => error instanceof JSONError && error.line === undefined,
  );
  assert.match(version(), /^\d+\.\d+\.\d+/);
});

test('agrees with JSON.parse on JSONTestSuite, but for documented differences', () => {
  let checked = 0;
  for (const name of readdirSync(suite)) {
    const data = readFileSync(new URL(encodeURIComponent(name), suite));
    let theirs;
    let ours;
    try {
      theirs = { value: JSON.parse(new TextDecoder('utf-8', { fatal: true, ignoreBOM: true }).decode(data)) };
    } catch {}
    try {
      ours = { value: parse(data, { number: Number }) };
    } catch (error) {
      assert.ok(error instanceof JSONError, `${name}: ${error}`);
    }
    // RFC 8259 leaves these open: JSON.parse keeps half a surrogate pair and refuses a byte order mark.
    const open = data.includes('\\u') || data.subarray(0, 3).equals(Buffer.from([0xef, 0xbb, 0xbf]));
    if (name.startsWith('i_') && open && !ours !== !theirs) continue;
    assert.deepEqual(ours, theirs, name);
    checked++;
  }
  assert.ok(checked > 290, `${checked}`);
});

test('agrees with JSON on random values', () => {
  let seed = 8259;
  const random = (n) => {
    seed = (Math.imul(seed, 1103515245) + 12345) >>> 0;
    return (seed >>> 8) % n;
  };
  const text = () => Array.from({ length: random(8) }, () => ['a', '"', '\\', '\n', '\u0001', 'é', '😀', '\u2028'][random(8)]).join('');
  const value = (depth) => {
    switch (random(depth ? 6 : 4)) {
      case 0:
        return [null, true, false][random(3)];
      case 1:
        return (random(2 ** 24) - 2 ** 23) * 10 ** (random(40) - 20);
      case 2:
      case 3:
        return text();
      case 4:
        return Array.from({ length: random(5) }, () => value(depth - 1));
      default:
        return Object.fromEntries(Array.from({ length: random(5) }, () => [text(), value(depth - 1)]));
    }
  };
  for (let i = 0; i < 2000; i++) {
    const v = value(4);
    const written = stringify(v);
    assert.deepEqual(JSON.parse(written), v);
    // A double beyond 2^53 is written as digits, which read back as a BigInt.
    assert.deepEqual(parse(written, { number: Number }), v);
    assert.deepEqual(parse(JSON.stringify(v), { number: Number }), JSON.parse(JSON.stringify(v)));
  }
});

test('memory does not grow with use', () => {
  const big = JSON.stringify(Array.from({ length: 5000 }, (_, i) => ({ id: i, name: `n${i}` })));
  for (let i = 0; i < 20; i++) parse(big);
  const before = process.memoryUsage().arrayBuffers;
  for (let i = 0; i < 200; i++) {
    parse(big);
    try {
      parse(big.slice(0, -1));
    } catch {}
  }
  assert.ok(process.memoryUsage().arrayBuffers - before < 64 * 2 ** 20);
});
