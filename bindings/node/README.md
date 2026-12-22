# RattleJSON for Node.js

JSON with exact errors, lossless numbers, JSON Patch, canonical JSON and repair, for Node.js 20 and later. It is [RattleJSON](https://github.com/Layfate/RattleJSON) compiled to WebAssembly, so one package runs on every platform and compiles nothing when installed.

It isn't on npm. Install the package from the releases page, or build it from a checkout, which needs Rust and its `wasm32-unknown-unknown` target:

```sh
cd bindings/node && npm run build && npm pack
```

```js
import { JSONError, canonicalize, diff, parse, patch, repair, stringify } from 'rattlejson';

parse('{"id": 12345678901234567890}'); // { id: 12345678901234567890n }
parse('[1.10]', { number: String }); // ['1.10']
stringify({ b: 1n, a: 'é' }, { sortKeys: true }); // '{"a":"é","b":1}'

try {
  parse('[1, 2,]');
} catch (error) {
  if (!(error instanceof JSONError)) throw error;
  const { code, line, column, hint } = error; // 'trailing-comma', 1, 6, ...
}

const { text, fixes } = repair("{name: 'Ada',}"); // text is '{"name": "Ada"}'

canonicalize('{"b": 1.50, "a": 1e2}'); // '{"a":100,"b":1.5}'
const changes = diff('{"a":1}', '{"a":2}'); // '[{"op":"replace","path":"/a","value":2}]'
patch('{"a":1}', changes); // '{"a":2}'
```

For input that you don't trust, `parse(text, { untrusted: true })` refuses repeated keys, nesting past 64 levels and more than 16 MiB.

It differs from `JSON` in these ways:

- A whole number that a double can't hold exactly becomes a `BigInt`.
- `"__proto__"` is a key like any other, as in `JSON.parse`.
- Half a surrogate pair such as `"\ud800"` is an error, unless you pass `replaceSurrogates: true`.
- `stringify` throws on `undefined`, functions, `NaN`, dates and class instances, instead of leaving them out or converting them.

`JSON.parse` is faster, because the engine builds the values itself. Use this package for its errors, its numbers and its other operations.
