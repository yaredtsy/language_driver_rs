#!/usr/bin/env bash
# Same checks as CI.
#   scripts/check-all.sh --static     the cheap repo checks (seconds)
#   scripts/check-all.sh              static checks, core, and every language (slow)
#   scripts/check-all.sh <lang>       static checks, core, and one language
set -euo pipefail
root="$(cd "$(dirname "$0")/.." && pwd)"
cd "$root"

fail=0
bad() { echo "check-all: $*" >&2; fail=1; }
# print the matches and fail if there are any (the matches are the explanation)
none() { # none <what is wrong> <grep output>
  [ -z "$2" ] || { bad "$1"; echo "$2" >&2; }
}

# Code we own. Never target/ or a vendored engine.
rs() { grep -rn --include='*.rs' --exclude-dir=target --exclude-dir=vendor "$@" 2>/dev/null || true; }
rs_files() { grep -rl --include='*.rs' --exclude-dir=target --exclude-dir=vendor "$@" 2>/dev/null || true; }
crates=(languages/*/crates)

# rule 4: only the sem module (sem.rs, or the files of a sem/ folder) names an engine (Python's interp/ may name types sem re-exports); core names none.
# Bend's engine is our own crate, bend-parser (BD-D1): `bend_parser` is an engine name everywhere but in that crate itself.
engine='(^|[^A-Za-z0-9_])(tsrs_|ruff_|ty_|ra_ap_|bend_parser)[a-z:]'
none "an engine is named outside the sem module (rule 4)" \
  "$(rs_files -E "$engine" "${crates[@]}" | grep -vE '/src/sem(\.rs|/.+\.rs)$' | grep -v '^languages/python/crates/python-analysis/src/interp/' | grep -v '^languages/bend/crates/bend-parser/' || true)"
none "core names an engine (rule 5)" "$(rs -E "$engine" core)"

# rule 1: no product words in code. `FileID` is the product's spelling and is matched as written (D47): the engines' own `FileId`, `EditionedFileId` and
# `HirFileId` are not it. `v-noc` and `Schema/` ignore case.
none "a product word in code (rule 1)" \
  "$(rs -iE 'v-?noc|Schema/' core "${crates[@]}"; rs -E 'FileID' core "${crates[@]}")"

# rule 6: no personal paths. The pattern is written in two pieces so this file does not match itself.
none "a personal path (rule 6)" \
  "$(grep -rnE --exclude-dir=target --exclude-dir=vendor "/Us""ers/|/ho""me/" core "${crates[@]}" scripts 2>/dev/null || true)"

# rule 2: a library never writes a file and never invents an ID: the check reads library code, the src folders, and looks for every way
# to write (fs::write, File::create, OpenOptions) and for uuid. Allowed: *-cli (they are the program); tests, which write their own scratch
# folders (in a crate's src, only its test-only scratch.rs, the one file its unit tests write through); and analyzer-testkit, a dev-dependency
# whose ANALYZER_BLESS switch writes expected files for a person to review.
# The scratch.rs exemption holds only for a crate whose lib.rs has `#[cfg(test)]` on the line directly above `mod scratch;`.
lib_src=(core/analyzer-core/src languages/*/crates/*/src)
exempt=$(mktemp)
for scratch in core/analyzer-core/src/scratch.rs languages/*/crates/*/src/scratch.rs; do
  [ -e "$scratch" ] || continue
  if awk 'prev == "#[cfg(test)]" && $0 == "mod scratch;" { found = 1 } { prev = $0 } END { exit !found }' "$(dirname "$scratch")/lib.rs"; then
    echo "$scratch:" >> "$exempt"
  else
    bad "$scratch is not gated: its lib.rs needs #[cfg(test)] on the line directly above \`mod scratch;\` (rule 2)"
  fi
done
none "a way to write a file, or uuid, in a library (rule 2)" \
  "$(rs -E 'fs::write|File::create|OpenOptions|uuid' "${lib_src[@]}" | grep -v -- '-cli/' | grep -vF -f "$exempt" || true)"
rm -f "$exempt"

# one lint style: every language's [workspace.lints] block equals the template's, except the value of unsafe_code and comments
lints() { awk '/^\[workspace\.lints/{p=1} /^\[profile/{p=0} p' "$1" | grep -v -e '^#' -e '^unsafe_code'; }
for f in languages/*/Cargo.toml; do
  [ "$f" = languages/_template/Cargo.toml ] && continue
  [ "$(lints "$f")" = "$(lints languages/_template/Cargo.toml)" ] || bad "$f: [workspace.lints] differs from the template's"
  # `deny` (not `forbid`) is the one allowed difference: it lets the sem module, and only it, say #[allow(unsafe_code)]
  grep -qE '^unsafe_code = "(forbid|deny)"' "$f" || bad "$f: unsafe_code must be \"forbid\" or \"deny\""
done
none "unsafe_code is allowed outside the sem module (rule 4)" \
  "$(rs_files -E 'allow\(unsafe_code\)' core "${crates[@]}" | grep -vE '/src/sem(\.rs|/.+\.rs)$' || true)"

# there is no Cargo.toml at the root, on purpose
[ ! -e Cargo.toml ] || bad "a Cargo.toml at the repo root (ruff and rust-analyzer pin different salsa)"

# core stays engine-free
core_tree=$(cd core && cargo tree --locked 2>&1) || bad "cargo tree in core failed: $core_tree"
if grep -E 'salsa|ruff_|tsrs_|ra_ap_' <<<"$core_tree"; then bad "core depends on an engine"; fi

# the fast crate stays fast: rust-syntax has no salsa, no ra_ap_hir, no ra_ap_ide in its tree (RS1 §7), and does have the parser
if [ -d languages/rust ]; then
  tree=$(cd languages/rust && cargo tree --locked -p rust-syntax 2>&1) || bad "cargo tree -p rust-syntax failed: $tree"
  if grep -E 'salsa|ra_ap_hir|ra_ap_ide' <<<"$tree"; then bad "rust-syntax depends on a slow engine crate"; fi
  grep -q 'ra_ap_syntax' <<<"$tree" || bad "rust-syntax does not depend on ra_ap_syntax (is the tree check reading the right crate?)"
  # the oracle's engine crate is a dev-dependency (RS4 §8): the normal tree of what ships has `ra_ap_ide_db`, which it needs, and no `ra_ap_ide`
  for crate in rust-analysis rust-cli; do
    tree=$(cd languages/rust && cargo tree --locked --color never -p "$crate" -e normal 2>&1) || bad "cargo tree -p $crate failed: $tree"
    if grep -E 'ra_ap_ide v' <<<"$tree"; then bad "$crate depends on ra_ap_ide outside its dev-dependencies"; fi
    grep -q 'ra_ap_ide_db' <<<"$tree" || bad "$crate does not depend on ra_ap_ide_db (is the tree check reading the right crate?)"
  done
fi

# bend-parser is the engine Bend has no other source for (BD-D1): it depends on analyzer-core and on nothing else, dev-dependencies included
if [ -d languages/bend/crates/bend-parser ]; then
  parser_deps=$(cd languages/bend && cargo tree --locked --color never -p bend-parser --depth 1 2>&1) || bad "cargo tree -p bend-parser failed: $parser_deps"
  # only the lines of the tree are counted: on a machine that has not fetched the crates yet, cargo's own progress lines ("Updating crates.io index",
  # "Downloaded ..") arrive on the same stream, and counting them made this check fail in CI the day the Bend workspace gained a crate.
  # --color never: CI sets CARGO_TERM_COLOR=always, which wraps the branch characters in escape codes, so no line starts with `└──`
  direct=$(grep -cE '^[├└]── ' <<<"$parser_deps" || true)
  if [ "$direct" != 1 ] || ! grep -q 'analyzer-core' <<<"$parser_deps"; then bad "bend-parser depends on something besides analyzer-core: $parser_deps"; fi
fi

# relative links in docs and the top-level markdown files resolve (anchors are not checked)
while IFS= read -r md; do
  dir=$(dirname "$md")
  while IFS= read -r link; do
    target=${link%%#*}
    [ -z "$target" ] && continue
    case "$target" in http*|mailto:*) continue ;; esac
    [ -e "$dir/$target" ] || bad "$md: broken link ($link)"
  done < <(grep -oE '\]\([^)]+\)' "$md" | sed -E 's/^\]\(//; s/\)$//; s/ .*//')
done < <(find docs languages scenarios -name '*.md' -not -path '*/target/*' -not -path '*/vendor/*'; ls ./*.md)

if [ "$fail" != 0 ]; then echo "check-all: static checks FAILED" >&2; exit 1; fi
[ "${1:-}" = "--static" ] && { echo "static checks passed"; exit 0; }

(cd core && cargo fmt --check && cargo clippy --locked --all-targets -- -D warnings && cargo test --locked &&
  RUSTDOCFLAGS="-D warnings" cargo doc --locked --no-deps)

langs=${1:-$(scripts/list-languages.sh)}
for l in $langs; do
  pkgs=(-p "$l-syntax" -p "$l-analysis" -p "$l-cli")
  # a language that writes its own parser (Bend, BD-D1) has a fourth crate; the others have none
  if [ -d "languages/$l/crates/$l-parser" ]; then pkgs+=(-p "$l-parser"); fi
  (cd "languages/$l" && cargo fmt --check &&
    cargo clippy --locked "${pkgs[@]}" --all-targets -- -D warnings &&
    cargo test --locked) && scripts/check-proofs.sh "$l"
done
