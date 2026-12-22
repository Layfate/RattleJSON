"""Puts the C library into the package.

By default this builds it with cargo. Set RATTLEJSON_LIBRARY to the path of a
built one to use that instead.
"""

import os
import shutil
import subprocess
import sys
from pathlib import Path

from setuptools import setup
from setuptools.command.bdist_wheel import bdist_wheel
from setuptools.command.build_py import build_py

HERE = Path(__file__).resolve().parent
NAME = {"win32": "rattlejson_c.dll", "darwin": "librattlejson_c.dylib"}.get(sys.platform, "librattlejson_c.so")


def library() -> Path:
    given = os.environ.get("RATTLEJSON_LIBRARY")
    if given:
        return Path(given)
    root = HERE.parent.parent
    if not (root / "capi" / "Cargo.toml").exists():
        raise SystemExit("build from a checkout of RattleJSON, or set RATTLEJSON_LIBRARY")
    subprocess.run(["cargo", "build", "--release", "-p", "rattlejson-c"], cwd=root, check=True)
    return root / "target" / "release" / NAME


class BuildWithLibrary(build_py):
    def run(self):
        super().run()
        shutil.copyfile(library(), Path(self.build_lib) / "rattlejson" / NAME)


class PlatformWheel(bdist_wheel):
    """One wheel for each platform, for every Python: the library doesn't use Python's C API."""

    def finalize_options(self):
        super().finalize_options()
        self.root_is_pure = False

    def get_tag(self):
        return "py3", "none", super().get_tag()[2]


setup(cmdclass={"build_py": BuildWithLibrary, "bdist_wheel": PlatformWheel})
