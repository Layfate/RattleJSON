"""Finds the C library and declares its functions, as capi/include/rattlejson.h does."""

import ctypes
import os
import sys
from ctypes import POINTER, c_bool, c_char_p, c_size_t, c_uint32, c_void_p
from pathlib import Path

NAME = {"win32": "rattlejson_c.dll", "darwin": "librattlejson_c.dylib"}.get(sys.platform, "librattlejson_c.so")


def _path() -> Path:
    given = os.environ.get("RATTLEJSON_LIBRARY")
    if given:
        return Path(given).resolve()
    here = Path(__file__).resolve().parent
    # Beside this file once installed, and in cargo's folder in a checkout.
    for path in (here / NAME, here.parents[2] / "target" / "release" / NAME):
        if path.exists():
            return path
    raise ImportError(f"{NAME} is missing: install the package with pip, or set RATTLEJSON_LIBRARY to its path")


def load() -> ctypes.CDLL:
    lib = ctypes.CDLL(str(_path()))
    length = POINTER(c_size_t)
    signatures = {
        "version": (c_void_p, [length]),
        "free": (None, [c_void_p]),
        "ok": (c_bool, [c_void_p]),
        "output": (c_void_p, [c_void_p, length]),
        "fixes": (c_void_p, [c_void_p, length]),
        "error_code": (c_void_p, [c_void_p, length]),
        "error_message": (c_void_p, [c_void_p, length]),
        "error_hint": (c_void_p, [c_void_p, length]),
        "error_offset": (c_size_t, [c_void_p]),
        "error_line": (c_size_t, [c_void_p]),
        "error_column": (c_size_t, [c_void_p]),
        "to_events": (c_void_p, [c_char_p, c_size_t, c_uint32]),
        "from_events": (c_void_p, [c_char_p, c_size_t, c_uint32]),
        "format": (c_void_p, [c_char_p, c_size_t, c_uint32]),
        "canonicalize": (c_void_p, [c_char_p, c_size_t]),
        "repair": (c_void_p, [c_char_p, c_size_t, c_uint32]),
        "patch": (c_void_p, [c_char_p, c_size_t, c_char_p, c_size_t, c_uint32]),
        "diff": (c_void_p, [c_char_p, c_size_t, c_char_p, c_size_t, c_uint32]),
    }
    for name, (result, arguments) in signatures.items():
        function = getattr(lib, f"rattlejson_{name}")
        function.restype = result
        function.argtypes = arguments
    return lib
