// RattleJSON for Node.js: the library's C interface, as WebAssembly.

import { readFileSync } from 'node:fs';

const module = new WebAssembly.Module(readFileSync(new URL('rattlejson.wasm', import.meta.url)));
/** @type {any} */
let wasm;

function start() {
  wasm = new WebAssembly.Instance(module, {}).exports;
}
start();

const STRICT = 1;
const UNTRUSTED = 2;
const REPLACE_SURROGATES = 4;
const PRETTY = 16;
const SORT_KEYS = 32;
const ASCII = 64;

// The event encoding of capi/src/events.rs.
const NULL = 0;
const FALSE = 1;
const TRUE = 2;
const NUMBER = 3;
const STRING = 4;
const KEY = 5;
const BEGIN_ARRAY = 6;
const END_ARRAY = 7;
const BEGIN_OBJECT = 8;
const END_OBJECT = 9;

const encoder = new TextEncoder();
// A byte order mark inside a string is part of it.
const decoder = new TextDecoder('utf-8', { ignoreBOM: true });

export class JSONError extends SyntaxError {
  constructor(message, { code, hint, offset, line, column }) {
    super(line === undefined ? message : `${message} at line ${line}, column ${column}`);
    this.name = 'JSONError';
    this.code = code;
    this.hint = hint;
    this.offset = offset;
    this.line = line;
    this.column = column;
  }
}

/** Text as UTF-8. Half a surrogate pair in a string becomes U+FFFD, as everywhere in JavaScript. */
function utf8(text) {
  if (typeof text === 'string') return encoder.encode(text);
  if (text instanceof Uint8Array) return text;
  throw new TypeError('JSON text must be a string or a Uint8Array');
}

/** Room in WebAssembly's memory. Its addresses arrive as signed numbers. */
const allocate = (length) => wasm.rattlejson_alloc(length) >>> 0;

/** What an accessor lends: bytes that stand in WebAssembly's memory until the result is freed. */
function borrowed(accessor, result) {
  const room = allocate(4);
  const address = accessor(result, room) >>> 0;
  const length = new DataView(wasm.memory.buffer).getUint32(room, true);
  wasm.rattlejson_dealloc(room, 4);
  return address === 0 ? undefined : new Uint8Array(wasm.memory.buffer, address, length);
}

function lent(accessor, result) {
  const bytes = borrowed(accessor, result);
  return bytes && decoder.decode(bytes);
}

/**
 * Makes a call with `inputs` copied into WebAssembly's memory, and returns
 * what `take` makes of its result, or throws its error.
 */
function call(name, inputs, flags, take) {
  const rooms = [];
  let result = 0;
  try {
    for (const input of inputs) {
      const room = allocate(input.length);
      rooms.push(room, input.length);
      // Taken anew each time: growing the memory detaches the old buffer.
      new Uint8Array(wasm.memory.buffer).set(input, room);
    }
    result = wasm[`rattlejson_${name}`](...rooms, ...flags);
    if (wasm.rattlejson_ok(result)) return take(result);
    const line = wasm.rattlejson_error_line(result) || undefined;
    throw new JSONError(lent(wasm.rattlejson_error_message, result), {
      code: lent(wasm.rattlejson_error_code, result),
      hint: lent(wasm.rattlejson_error_hint, result),
      offset: line && wasm.rattlejson_error_offset(result) >>> 0,
      line,
      column: line && wasm.rattlejson_error_column(result),
    });
  } catch (error) {
    if (error instanceof WebAssembly.RuntimeError) {
      // It ran out of memory, or has a bug. Either way its memory can't be
      // trusted any more, so the next call gets a new one.
      rooms.length = 0;
      result = 0;
      start();
      throw new Error('RattleJSON stopped: the document may be too large for memory', { cause: error });
    }
    throw error;
  } finally {
    if (result !== 0) wasm.rattlejson_free(result);
    for (let i = 0; i < rooms.length; i += 2) wasm.rattlejson_dealloc(rooms[i], rooms[i + 1]);
  }
}

const output = (result) => lent(wasm.rattlejson_output, result);

const reading = ({ strict, untrusted, replaceSurrogates } = {}) =>
  (strict ? STRICT : 0) | (untrusted ? UNTRUSTED : 0) | (replaceSurrogates ? REPLACE_SURROGATES : 0);

const writing = ({ pretty, sortKeys, ascii } = {}) =>
  (pretty ? PRETTY : 0) | (sortKeys ? SORT_KEYS : 0) | (ascii ? ASCII : 0);

/** A whole number that a double can't hold exactly becomes a BigInt. */
function defaultNumber(text) {
  const number = Number(text);
  if (Number.isSafeInteger(number) || /[.eE]/.test(text)) return number;
  return BigInt(text);
}

export function version() {
  return lent((_, room) => wasm.rattlejson_version(room), 0);
}

export function parse(text, options = {}) {
  const number = options.number ?? defaultNumber;
  // A copy, because `number` is the caller's code and could call back in here.
  const events = call('to_events', [utf8(text)], [reading(options)], (result) =>
    borrowed(wasm.rattlejson_output, result).slice(),
  );
  return build(events, number);
}

function build(events, number) {
  const view = new DataView(events.buffer);
  const root = [];
  const stack = [root];
  let top = root;
  let key;
  let i = 0;

  const put = (value) => {
    if (Array.isArray(top)) top.push(value);
    else if (key === '__proto__') {
      // Assigning to it would set the prototype and lose the member.
      Object.defineProperty(top, key, { value, writable: true, enumerable: true, configurable: true });
    } else top[key] = value;
  };

  while (i < events.length) {
    const tag = events[i++];
    if (tag === NUMBER || tag === STRING || tag === KEY) {
      const start = i + 4;
      i = start + view.getUint32(i, true);
      const text = decodeText(events, start, i);
      if (tag === KEY) key = text;
      else put(tag === STRING ? text : number(text));
    } else if (tag === BEGIN_ARRAY || tag === BEGIN_OBJECT) {
      const value = tag === BEGIN_ARRAY ? [] : {};
      put(value);
      stack.push(value);
      top = value;
    } else if (tag === END_ARRAY || tag === END_OBJECT) {
      stack.pop();
      top = stack[stack.length - 1];
    } else put(tag === NULL ? null : tag === TRUE);
  }
  return root[0];
}

/** Short ASCII texts are the common case, and faster without the decoder. */
function decodeText(bytes, start, end) {
  if (end - start > 24) return decoder.decode(bytes.subarray(start, end));
  let text = '';
  for (let i = start; i < end; i++) {
    if (bytes[i] > 0x7f) return decoder.decode(bytes.subarray(start, end));
    text += String.fromCharCode(bytes[i]);
  }
  return text;
}

export function stringify(value, options) {
  return call('from_events', [encode(value)], [writing(options)], output);
}

function encode(value) {
  let bytes = new Uint8Array(1024);
  let view = new DataView(bytes.buffer);
  let length = 0;

  const reserve = (count) => {
    if (length + count <= bytes.length) return;
    const larger = new Uint8Array(Math.max(bytes.length * 2, length + count));
    larger.set(bytes);
    bytes = larger;
    view = new DataView(bytes.buffer);
  };
  const push = (tag) => {
    reserve(1);
    bytes[length++] = tag;
  };
  const pushText = (tag, text) => {
    if (!text.isWellFormed()) throw new TypeError('a string holds half a surrogate pair, which has no JSON form');
    // UTF-8 takes at most three bytes for each unit of UTF-16.
    reserve(5 + text.length * 3);
    const { written } = encoder.encodeInto(text, bytes.subarray(length + 5));
    bytes[length] = tag;
    view.setUint32(length + 1, written, true);
    length += 5 + written;
  };

  const open = new Set();
  const stack = [];
  const pushValue = (item) => {
    if (item === null) push(NULL);
    else if (typeof item === 'boolean') push(item ? TRUE : FALSE);
    else if (typeof item === 'string') pushText(STRING, item);
    else if (typeof item === 'bigint') pushText(NUMBER, String(item));
    else if (typeof item === 'number') {
      if (!Number.isFinite(item)) throw new TypeError(`JSON has no ${item}`);
      pushText(NUMBER, Object.is(item, -0) ? '-0' : String(item));
    } else if (typeof item === 'object') {
      if (open.has(item)) throw new TypeError('a value holds itself');
      const array = Array.isArray(item);
      if (!array) {
        const prototype = Object.getPrototypeOf(item);
        if (prototype !== null && Object.getPrototypeOf(prototype) !== null) {
          throw new TypeError(`${item.constructor?.name ?? 'this object'} has no JSON form`);
        }
      }
      open.add(item);
      push(array ? BEGIN_ARRAY : BEGIN_OBJECT);
      stack.push({ item, array, keys: array ? undefined : Object.keys(item), next: 0 });
    } else throw new TypeError(`${typeof item} has no JSON form`);
  };

  pushValue(value);
  while (stack.length > 0) {
    const frame = stack[stack.length - 1];
    if (frame.next === (frame.array ? frame.item.length : frame.keys.length)) {
      push(frame.array ? END_ARRAY : END_OBJECT);
      open.delete(frame.item);
      stack.pop();
    } else if (frame.array) {
      pushValue(frame.item[frame.next++]);
    } else {
      const key = frame.keys[frame.next++];
      pushText(KEY, key);
      pushValue(frame.item[key]);
    }
  }
  return bytes.subarray(0, length);
}

export function format(text, { pretty = true, ...options } = {}) {
  return call('format', [utf8(text)], [reading(options) | writing({ pretty, ...options })], output);
}

export function canonicalize(text) {
  return call('canonicalize', [utf8(text)], [], output);
}

export function repair(text, options) {
  const [repaired, fixes] = call('repair', [utf8(text)], [reading(options)], (result) => [
    output(result),
    lent(wasm.rattlejson_fixes, result),
  ]);
  return { text: repaired, fixes: parse(fixes) };
}

export function patch(text, changes, options) {
  return call('patch', [utf8(text), utf8(changes)], [writing(options)], output);
}

export function diff(before, after, options) {
  return call('diff', [utf8(before), utf8(after)], [writing(options)], output);
}
