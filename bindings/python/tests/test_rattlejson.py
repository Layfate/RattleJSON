"""Tests the installed package, or a checkout's with PYTHONPATH=bindings/python."""

import json
import math
import pickle
import random
import unittest
from decimal import Decimal
from pathlib import Path

import rattlejson
from rattlejson import JSONError, canonicalize, diff, dumps, format, loads, patch, repair

SUITE = Path(__file__).resolve().parents[3] / "tests" / "data" / "JSONTestSuite" / "test_parsing"


def refuse(name):
    raise ValueError(f"{name} isn't JSON")


class Loads(unittest.TestCase):
    def test_values(self):
        self.assertEqual(
            loads('{"a": [1, -2.5, true, false, null, "\\u00e9\\n"], "": {}}'),
            {"a": [1, -2.5, True, False, None, "é\n"], "": {}},
        )
        self.assertEqual(loads(b"[]"), [])
        self.assertEqual(loads(bytearray(b'"x"')), "x")

    def test_numbers_keep_their_digits(self):
        self.assertEqual(loads("12345678901234567890123"), 12345678901234567890123)
        self.assertIsInstance(loads("1"), int)
        self.assertIsInstance(loads("1.0"), float)
        exact = "0.1000000000000000055511151231257827"
        self.assertEqual(loads(exact, decimal=True), Decimal(exact))
        self.assertEqual(loads("1e400"), math.inf)
        self.assertEqual(loads("1e400", decimal=True), Decimal("1e400"))

    def test_repeated_keys(self):
        self.assertEqual(loads('{"a": 1, "a": 2}'), {"a": 2})
        with self.assertRaises(JSONError) as caught:
            loads('{"a": 1, "a": 2}', strict=True)
        self.assertEqual(caught.exception.code, "duplicate-key")

    def test_errors(self):
        with self.assertRaises(JSONError) as caught:
            loads('{\n  "é": [1,]\n}')
        error = caught.exception
        self.assertEqual((error.code, error.line, error.column, error.offset), ("trailing-comma", 2, 10, 12))
        self.assertIn("line 2, column 10", str(error))
        self.assertTrue(error.hint)
        self.assertIsInstance(error, ValueError)
        self.assertEqual(pickle.loads(pickle.dumps(error)).code, "trailing-comma")
        with self.assertRaises(TypeError):
            loads(1)

    def test_surrogates(self):
        for text in ('"\\ud800"', '"\ud800"'):
            with self.assertRaises(JSONError):
                loads(text)
        self.assertEqual(loads('"\\ud800"', replace_surrogates=True), "\ufffd")
        self.assertEqual(loads('"\\ud83d\\ude00"'), "😀")

    def test_depth(self):
        self.assertEqual(loads("[" * 512 + "]" * 512)[0][0], loads("[" * 510 + "]" * 510))
        for text, untrusted in (("[" * 513, False), ("[" * 65, True), ("[" * 1_000_000, False)):
            with self.assertRaises(JSONError) as caught:
                loads(text, untrusted=untrusted)
            self.assertEqual(caught.exception.code, "depth-limit")

    def test_agrees_with_the_standard_library(self):
        """On every JSONTestSuite file, but for documented differences."""
        checked = 0
        for path in sorted(SUITE.iterdir()):
            data = path.read_bytes()
            try:
                theirs = ("ok", json.loads(data.decode("utf-8"), parse_constant=refuse))
            except (ValueError, RecursionError):
                theirs = ("error", None)
            try:
                ours = ("ok", loads(data))
            except JSONError:
                ours = ("error", None)
            # Python keeps half a surrogate pair and refuses a byte order mark. RFC 8259 leaves both open.
            if path.name.startswith("i_") and ours != theirs:
                self.assertTrue(b"\\u" in data or data.startswith(b"\xef\xbb\xbf"), path.name)
                continue
            self.assertEqual(ours, theirs, path.name)
            checked += 1
        self.assertGreater(checked, 290)


class Dumps(unittest.TestCase):
    def test_values(self):
        value = {"a": [1, 2.5, None, True, "é\n\"\\"], "b": (), "c": {"d": Decimal("1.10")}, "big": 10**30}
        self.assertEqual(
            dumps(value),
            '{"a":[1,2.5,null,true,"é\\n\\"\\\\"],"b":[],"c":{"d":1.10},"big":1000000000000000000000000000000}',
        )
        self.assertEqual(dumps({"b": 1, "a": "é"}, sort_keys=True, ascii=True), '{"a":"\\u00e9","b":1}')
        self.assertEqual(dumps([1], pretty=True), "[\n  1\n]")

    def test_what_json_cannot_hold(self):
        for bad in (math.nan, math.inf, Decimal("NaN")):
            with self.assertRaises(ValueError):
                dumps([bad])
        for bad in (object(), {1: 2}, {1, 2}, b"x"):
            with self.assertRaises(TypeError):
                dumps(bad)
        loop = []
        loop.append(loop)
        with self.assertRaises(ValueError):
            dumps(loop)
        shared = [1]
        self.assertEqual(dumps([shared, shared]), "[[1],[1]]")

    def test_round_trips_and_agrees_with_the_standard_library(self):
        rng = random.Random(8259)

        def value(depth):
            kind = rng.randrange(6 if depth else 4)
            if kind == 0:
                return rng.choice([None, True, False])
            if kind == 1:
                return rng.choice([rng.randrange(-(10**25), 10**25), rng.uniform(-1e9, 1e9), rng.random() * 1e-9])
            if kind < 4:
                return "".join(rng.choice('ab"\\/\n\t\x01é😀\u2028') for _ in range(rng.randrange(8)))
            if kind == 4:
                return [value(depth - 1) for _ in range(rng.randrange(5))]
            return {f"k{rng.randrange(99)}é": value(depth - 1) for _ in range(rng.randrange(5))}

        for _ in range(1500):
            v = value(4)
            text = dumps(v)
            self.assertEqual(loads(text), v)
            self.assertEqual(json.loads(text), v)
            self.assertEqual(loads(json.dumps(v)), v)


class Texts(unittest.TestCase):
    def test_format(self):
        self.assertEqual(format('{"b":1.50,"a":[]}', sort_keys=True), '{\n  "a": [],\n  "b": 1.50\n}')
        self.assertEqual(format("[ 1.50 ]", pretty=False), "[1.50]")

    def test_canonicalize(self):
        self.assertEqual(canonicalize('{"b": 1.50, "a": 1e2}'), '{"a":100,"b":1.5}')

    def test_repair(self):
        repaired = repair("{name: 'Ada', on: True,}")
        self.assertEqual(json.loads(repaired.text), {"name": "Ada", "on": True})
        self.assertGreater(len(repaired.fixes), 3)
        self.assertEqual(repaired.fixes[0].line, 1)
        self.assertEqual(repair("[1]"), rattlejson.Repaired("[1]", []))

    def test_patch_and_diff(self):
        before, after = '{"a": 1, "b": [1]}', '{"a": 2, "b": [1, 2]}'
        changes = diff(before, after)
        self.assertEqual(loads(patch(before, changes)), loads(after))
        with self.assertRaises(JSONError) as caught:
            patch(before, '[{"op": "remove", "path": "/x"}]')
        self.assertIsNone(caught.exception.line)

    def test_version(self):
        self.assertRegex(rattlejson.version(), r"^\d+\.\d+\.\d+")


if __name__ == "__main__":
    unittest.main()
