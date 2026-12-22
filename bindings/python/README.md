# RattleJSON for Python

JSON with exact errors, lossless numbers, JSON Patch, canonical JSON and repair, for Python 3.9 and later. It calls [RattleJSON](https://github.com/Layfate/RattleJSON) through its C interface.

It isn't on PyPI. Install it from a checkout, which needs Rust, or from a wheel on the releases page:

```sh
pip install ./bindings/python
```

```python
import rattlejson

rattlejson.loads('{"id": 12345678901234567890}')   # {'id': 12345678901234567890}
rattlejson.loads('1.10', decimal=True)             # Decimal('1.10')
rattlejson.dumps({"b": 1, "a": "é"}, sort_keys=True)  # '{"a":"é","b":1}'

try:
    rattlejson.loads('[1, 2,]')
except rattlejson.JSONError as error:
    error.code, error.line, error.column, error.hint   # ('trailing-comma', 1, 6, ...)

repaired = rattlejson.repair("{name: 'Ada',}")
repaired.text                                      # '{"name": "Ada"}'
[fix.kind for fix in repaired.fixes]

rattlejson.canonicalize('{"b": 1.50, "a": 1e2}')   # '{"a":100,"b":1.5}'
changes = rattlejson.diff('{"a": 1}', '{"a": 2}')  # '[{"op":"replace","path":"/a","value":2}]'
rattlejson.patch('{"a": 1}', changes)              # '{"a":2}'
```

For input that you don't trust, `loads(text, untrusted=True)` refuses repeated keys, nesting past 64 levels and more than 16 MiB.

It differs from the standard library's `json` in what it refuses: `NaN` and `Infinity`, half a surrogate pair such as `"\ud800"` (unless you pass `replace_surrogates=True`), and nesting past 512 levels. `dumps` also refuses keys that aren't strings, instead of converting them.

The standard library's `json` is faster on most documents, because it builds Python's values in C and this package builds them in Python. Use this one for its errors, its numbers and its other operations.
