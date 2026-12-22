# Building with the Rattle toolchain

Rattle runs on x86-64 Linux only. CI builds and proves RattleJSON with it on every push ([below](#in-ci)), and you can do the same on your machine.

## On your machine

On Windows, use WSL 2:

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
bazel build //kernel:rattlejson_kernel //:rattlejson //cli:rattlejson_cli  # compiles and proves
bazel test //:rattlejson_test                 # every #[test] in src/
bash cli/tests/exercise.sh bazel-bin/cli/rattlejson_cli
```

The first build bootstraps Rattle, which takes a few hours on 12 or more cores with 16–32 GB of memory. Later builds are incremental. To skip the bootstrap, use the prebuilt compiler that CI does, and pass `--override_module=rattle=PATH` with its folder of sources; [setup-rattle](https://github.com/CS21B043/setup-rattle) says how.

To build without proofs, add `--output_groups=code`. Rattle makes no promises about what that gives.

The suites in `tests/` (conformance and properties) read files through
Cargo's `CARGO_MANIFEST_DIR`, so they run under `cargo test` only.
`cli/tests/exercise.sh` makes up for part of that: it runs every command of
the Rattle-built CLI, and checks it on every JSONTestSuite file.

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

## Changing a kernel

The functions with contracts are in [`kernel/src/lib.rt`](../kernel/src/lib.rt), in plain Rattle rather than the Rust dialect, which has no contracts. The definitions that the contracts name are in `kernel/specs/`, and the proofs in `kernel/proofs/`.

```sh
bazel run //kernel:rattlejson_kernel.dev   # prints each goal that is still open, in about a minute
cargo run -p kernel-twin                   # rewrites src/kernel.rs, which stock Rust compiles
```

`src/kernel.rs` is the same code with the contracts taken out. A test in `kernel/twin` fails if the two differ. Only `bazel build` gives a verdict: the trial checks less.

## In CI

[`.github/workflows/rattle.yml`](../.github/workflows/rattle.yml) runs on every push to `main` and every pull request, on GitHub's hosted runners. It fails if any proof does. Its `rattle-proof` artifact has the proved command, the contracts and proofs, the build's log, and a manifest with the hashes of the command and the compiler. On `main`, GitHub also signs where the command came from, which you can check with

```sh
gh attestation verify rattlejson --repo Layfate/RattleJSON
```

A hosted runner is too small to bootstrap Rattle, so the workflow downloads a compiler that others built, with [setup-rattle](https://github.com/CS21B043/setup-rattle), which isn't Anthropic's. The action is pinned by its commit, and checks that the compiler's SHA-256 is `f33002fb…5747e0`. At least eight people who each bootstrapped Rattle at `3237c149` reported that hash, several of them in [anthropics/rattle#13](https://github.com/anthropics/rattle/issues/13). So you trust those reports, or bootstrap Rattle yourself and compare.
