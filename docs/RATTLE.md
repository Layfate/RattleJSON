# Building with the Rattle toolchain

CI checks the crate with stock Rust on every push, because a GitHub-hosted
runner can't bootstrap Rattle (it takes hours on 12+ cores and 16–32 GB of
memory). The real build, and its proof, need a machine with the toolchain.

## On your machine

Rattle runs on x86-64 Linux only. On Windows, use WSL 2:

```powershell
# In an administrator PowerShell, then reboot:
wsl --install -d Ubuntu
```

Then, in Linux:

```sh
sudo apt install build-essential git
# Bazelisk picks the Bazel version from .bazelversion.
mkdir -p ~/bin
curl -Lo ~/bin/bazel https://github.com/bazelbuild/bazelisk/releases/latest/download/bazelisk-linux-amd64
chmod +x ~/bin/bazel

git clone https://github.com/anthropics/rattle
git clone https://github.com/Layfate/RattleJSON
# MODULE.bazel expects Rattle at ../rattle/rattle; change local_path_override
# there if yours is elsewhere.

cd RattleJSON
bazel build //:rattlejson //cli:rattlejson   # compiles and proves freedom from UB
bazel test //:rattlejson_test                # every #[test] in src/
bazel-bin/cli/rattlejson --version
```

The first build bootstraps Rattle, which takes a few hours. Later builds are
incremental.

The suites in `tests/` (conformance and properties) read files through
Cargo's `CARGO_MANIFEST_DIR`, so they run under `cargo test` only.
`.github/workflows/rattle.yml` makes up for part of that by running the
Rattle-built CLI over every JSONTestSuite file.

If something doesn't compile, it's most likely one of the dialect
differences listed in [CONTRIBUTING.md](../CONTRIBUTING.md#writing-code-that-rattle-accepts).
Please open an issue with the error, using the "Rattle build problem"
template.

## Using RattleJSON from another Rattle project

Rattle has no registry, so add RattleJSON as a Bazel module next to your own:

```python
# MODULE.bazel
bazel_dep(name = "rattlejson")
local_path_override(module_name = "rattlejson", path = "../RattleJSON")
```

```python
# BUILD.bazel
rattle_library(
    name = "yours",
    deps = ["@rattlejson//:rattlejson", "@rattle//library/std"],
)
```

## As a CI runner

`.github/workflows/rattle.yml` runs the build on a self-hosted runner:

1. On the Linux machine above, add a runner to the repository
   (Settings → Actions → Runners → New self-hosted runner) and give it the
   label `rattle`.
2. Keep the built Rattle checkout at `../rattle` relative to the runner's
   work folder, so Bazel's cache survives between runs.
3. Set the repository variable `RATTLE_RUNNER` to `true`. From then on every
   push to `main` builds with Rattle; before that, the workflow only runs
   when started by hand, so pushes don't wait for a runner that isn't there.
