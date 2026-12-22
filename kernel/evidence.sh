#!/usr/bin/env bash
# Collects what a proved build leaves, for .github/workflows/rattle.yml:
# the command that was proved, and what a reader needs to judge the claim.
#
#     bash kernel/evidence.sh FOLDER RATTLE RATTLE_COMMIT
#
# It runs after `bazel build`, which fails if any proof does.
set -euo pipefail
cd "$(dirname "$0")/.."
folder=$1 rattle=$2 rattle_commit=$3

install -m 755 bazel-bin/cli/rattlejson_cli "$folder/rattlejson"

# The contracts, the definitions that they name, and their proofs.
mkdir -p "$folder/kernel"
cp -r kernel/src kernel/specs kernel/proofs "$folder/kernel/"

commit=$(git rev-parse HEAD)
compiler=$(sha256sum "$rattle" | cut -d' ' -f1)
binary=$(sha256sum "$folder/rattlejson" | cut -d' ' -f1)
cat > "$folder/manifest.json" <<JSON
{
  "source": "https://github.com/Layfate/RattleJSON",
  "commit": "$commit",
  "binary_sha256": "$binary",
  "rattle_commit": "$rattle_commit",
  "rattle_compiler_sha256": "$compiler",
  "targets": ["//kernel:rattlejson_kernel", "//:rattlejson", "//cli:rattlejson_cli"]
}
JSON
"$folder/rattlejson" check "$folder/manifest.json"

(cd "$folder" && find . -type f ! -name SHA256SUMS -print0 | sort -z | xargs -0 sha256sum > SHA256SUMS)

if [ -n "${GITHUB_STEP_SUMMARY:-}" ]; then
  {
    echo "## Proved by Rattle"
    echo
    echo "Every proof of the kernels, the library and the command was accepted."
    echo "[VERIFICATION.md](https://github.com/Layfate/RattleJSON/blob/$commit/VERIFICATION.md) says what that covers."
    echo
    echo "| | |"
    echo "|---|---|"
    echo "| Commit | \`$commit\` |"
    echo "| The command's SHA-256 | \`$binary\` |"
    echo "| Rattle commit | \`$rattle_commit\` |"
    echo "| Compiler's SHA-256 | \`$compiler\` |"
  } >> "$GITHUB_STEP_SUMMARY"
fi
