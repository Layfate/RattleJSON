"""JSON with exact errors, lossless numbers, JSON Patch, canonical JSON and repair.

>>> import rattlejson
>>> rattlejson.loads('{"id": 12345678901234567890, "tags": ["a", "b"]}')
{'id': 12345678901234567890, 'tags': ['a', 'b']}
>>> rattlejson.repair("{name: 'Ada',}").text
'{"name": "Ada"}'

The parser is RattleJSON's, called through its C interface.
"""

from __future__ import annotations

import ctypes
import math
from dataclasses import dataclass
from decimal import Decimal
from typing import Any, List, Union

from ._library import load

__all__ = [
    "Fix",
    "JSONError",
    "Repaired",
    "canonicalize",
    "diff",
    "dumps",
    "format",
    "loads",
    "patch",
    "repair",
    "version",
]

Text = Union[str, bytes, bytearray, memoryview]

_STRICT, _UNTRUSTED, _REPLACE_SURROGATES = 1, 2, 4
_PRETTY, _SORT_KEYS, _ASCII = 16, 32, 64

# The event encoding of capi/src/events.rs.
_NULL, _FALSE, _TRUE, _NUMBER, _STRING, _KEY = range(6)
_BEGIN_ARRAY, _END_ARRAY, _BEGIN_OBJECT, _END_OBJECT = range(6, 10)

_lib = load()


class JSONError(ValueError):
    """What is wrong with a text, and where.

    `code` is a stable name such as "trailing-comma". `line` and `column`
    count from 1, in characters, and `offset` counts bytes of UTF-8 from 0.
    All three are None if the error has no place, as for a patch that doesn't
    apply. `hint` may be None.
    """

    def __init__(self, message, code, hint=None, offset=None, line=None, column=None):
        place = "" if line is None else f" at line {line}, column {column}"
        super().__init__(f"{message}{place}")
        self.message = message
        self.code = code
        self.hint = hint
        self.offset = offset
        self.line = line
        self.column = column

    def __reduce__(self):
        return type(self), (self.message, self.code, self.hint, self.offset, self.line, self.column)


@dataclass(frozen=True)
class Fix:
    """One change that `repair` made."""

    kind: str
    description: str
    offset: int
    line: int
    column: int


@dataclass(frozen=True)
class Repaired:
    """Valid JSON, and the changes that made it so."""

    text: str
    fixes: List[Fix]


def version() -> str:
    """The version of the library that does the parsing."""
    length = ctypes.c_size_t()
    return ctypes.string_at(_lib.rattlejson_version(ctypes.byref(length)), length.value).decode()


def _utf8(text: Text) -> bytes:
    if isinstance(text, str):
        # Half a surrogate pair has no UTF-8. Python's own encoding of it
        # reaches the parser, which then says where it stands.
        return text.encode("utf-8", "surrogatepass")
    if isinstance(text, (bytes, bytearray, memoryview)):
        return bytes(text)
    raise TypeError(f"JSON text must be str or bytes, not {type(text).__name__}")


def _read(function, result) -> bytes | None:
    length = ctypes.c_size_t()
    address = function(result, ctypes.byref(length))
    return None if address is None else ctypes.string_at(address, length.value)


def _call(function, *arguments) -> tuple[bytes, bytes | None]:
    """Makes a call and takes its output and list of fixes, or raises its error."""
    result = function(*arguments)
    try:
        if _lib.rattlejson_ok(result):
            return _read(_lib.rattlejson_output, result) or b"", _read(_lib.rattlejson_fixes, result)
        hint = _read(_lib.rattlejson_error_hint, result)
        line = _lib.rattlejson_error_line(result) or None
        raise JSONError(
            _read(_lib.rattlejson_error_message, result).decode(),
            _read(_lib.rattlejson_error_code, result).decode(),
            hint.decode() if hint is not None else None,
            _lib.rattlejson_error_offset(result) if line else None,
            line,
            _lib.rattlejson_error_column(result) if line else None,
        )
    finally:
        _lib.rattlejson_free(result)


def _reading(strict: bool, untrusted: bool, replace_surrogates: bool) -> int:
    return strict * _STRICT | untrusted * _UNTRUSTED | replace_surrogates * _REPLACE_SURROGATES


def _writing(pretty: bool, sort_keys: bool, ascii: bool) -> int:
    return pretty * _PRETTY | sort_keys * _SORT_KEYS | ascii * _ASCII


def loads(
    text: Text,
    *,
    decimal: bool = False,
    strict: bool = False,
    untrusted: bool = False,
    replace_surrogates: bool = False,
) -> Any:
    """Parses a JSON text.

    A number with no fraction or exponent is an `int`, with every digit. Any
    other is a `float`, or with `decimal=True` a `Decimal`, which keeps every
    digit too.

    `strict` refuses repeated keys, of which otherwise the last one wins.
    `untrusted` also sets tight limits: depth 64, strings of 1 MiB and 16 MiB
    of input. `replace_surrogates` reads half a surrogate pair, such as
    "\\ud800", as U+FFFD, where otherwise it is an error.
    """
    data = _utf8(text)
    events, _ = _call(_lib.rattlejson_to_events, data, len(data), _reading(strict, untrusted, replace_surrogates))
    return _build(events, Decimal if decimal else float)


def _build(events: bytes, number) -> Any:
    # A list with one slot for the document stands under everything.
    root: list = []
    stack: list = [root]
    top: Any = root
    key = None
    i, end = 0, len(events)
    while i < end:
        tag = events[i]
        i += 1
        if tag <= _TRUE:
            value: Any = None if tag == _NULL else tag == _TRUE
        elif tag <= _KEY:
            start = i + 4
            i = start + int.from_bytes(events[i:start], "little")
            text = events[start:i].decode()
            if tag == _KEY:
                key = text
                continue
            if tag == _STRING:
                value = text
            elif "." in text or "e" in text or "E" in text:
                value = number(text)
            else:
                value = int(text)
        elif tag == _BEGIN_ARRAY or tag == _BEGIN_OBJECT:
            value = [] if tag == _BEGIN_ARRAY else {}
            if type(top) is list:
                top.append(value)
            else:
                top[key] = value
            stack.append(value)
            top = value
            continue
        else:
            stack.pop()
            top = stack[-1]
            continue
        if type(top) is list:
            top.append(value)
        else:
            top[key] = value
    return root[0]


def dumps(value: Any, *, pretty: bool = False, sort_keys: bool = False, ascii: bool = False) -> str:
    """Writes None, bools, ints, floats, Decimals, strings, lists, tuples and
    dicts with string keys as JSON.

    NaN and the infinities raise a `ValueError`, since JSON doesn't have them,
    and so does a container that holds itself.
    """
    data = _events(value)
    output, _ = _call(_lib.rattlejson_from_events, data, len(data), _writing(pretty, sort_keys, ascii))
    return output.decode()


def _events(value: Any) -> bytes:
    out = bytearray()

    def text(tag: int, content: str) -> None:
        data = content.encode()
        out.append(tag)
        out.extend(len(data).to_bytes(4, "little"))
        out.extend(data)

    # What is left of each open container: an iterator, its end and its id.
    stack: list = []
    opened: set = set()
    while True:
        if value is None:
            out.append(_NULL)
        elif value is True or value is False:
            out.append(_TRUE if value else _FALSE)
        elif isinstance(value, str):
            text(_STRING, value)
        elif isinstance(value, int):
            text(_NUMBER, int.__repr__(value))
        elif isinstance(value, float):
            if not math.isfinite(value):
                raise ValueError(f"JSON has no {value!r}")
            text(_NUMBER, float.__repr__(value))
        elif isinstance(value, Decimal):
            if not value.is_finite():
                raise ValueError(f"JSON has no {value!r}")
            text(_NUMBER, str(value))
        elif isinstance(value, (list, tuple, dict)):
            if id(value) in opened:
                raise ValueError("a container holds itself")
            opened.add(id(value))
            if isinstance(value, dict):
                out.append(_BEGIN_OBJECT)
                stack.append((iter(value.items()), _END_OBJECT, value))
            else:
                out.append(_BEGIN_ARRAY)
                stack.append((iter(value), _END_ARRAY, value))
        else:
            raise TypeError(f"{type(value).__name__} has no JSON form")

        # The next value to write, after closing every container that is done.
        while stack:
            items, closing, container = stack[-1]
            try:
                item = next(items)
            except StopIteration:
                out.append(closing)
                opened.discard(id(container))
                stack.pop()
                continue
            if closing == _END_OBJECT:
                key, value = item
                if not isinstance(key, str):
                    raise TypeError(f"a JSON key must be a str, not {type(key).__name__}")
                text(_KEY, key)
            else:
                value = item
            break
        else:
            return bytes(out)


def format(
    text: Text,
    *,
    pretty: bool = True,
    sort_keys: bool = False,
    ascii: bool = False,
    strict: bool = False,
    untrusted: bool = False,
) -> str:
    """Writes a JSON text again, indented unless `pretty` is false. Numbers keep every digit."""
    data = _utf8(text)
    flags = _reading(strict, untrusted, False) | _writing(pretty, sort_keys, ascii)
    return _call(_lib.rattlejson_format, data, len(data), flags)[0].decode()


def canonicalize(text: Text) -> str:
    """Writes a JSON text as RFC 8785's canonical JSON, for hashing and signing."""
    data = _utf8(text)
    return _call(_lib.rattlejson_canonicalize, data, len(data))[0].decode()


def repair(text: Text, *, untrusted: bool = False) -> Repaired:
    """Turns broken JSON into valid JSON, and lists each change."""
    data = _utf8(text)
    output, fixes = _call(_lib.rattlejson_repair, data, len(data), untrusted * _UNTRUSTED)
    return Repaired(output.decode(), [Fix(**fix) for fix in loads(fixes or b"[]")])


def patch(text: Text, changes: Text, *, pretty: bool = False) -> str:
    """Applies an RFC 6902 JSON Patch, all of it or none. Both are JSON texts, and so is the result."""
    data, by = _utf8(text), _utf8(changes)
    return _call(_lib.rattlejson_patch, data, len(data), by, len(by), pretty * _PRETTY)[0].decode()


def diff(before: Text, after: Text, *, pretty: bool = False) -> str:
    """Writes the RFC 6902 JSON Patch that turns one JSON text into another."""
    old, new = _utf8(before), _utf8(after)
    return _call(_lib.rattlejson_diff, old, len(old), new, len(new), pretty * _PRETTY)[0].decode()
