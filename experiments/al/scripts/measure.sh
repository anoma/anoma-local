#!/usr/bin/env bash
# Gates and proving time of one circuit, as crates/prover proves a leaf: the key of the step target, a proof of the leaf
# target (noir-recursive, with zero knowledge). Prints the gates, then the median and the range of the proving times.
#   measure.sh <program dir> <package> <Prover.toml without .toml> <work dir> [runs]
set -euo pipefail
program=$(cd "$1" && pwd)
package=$2
inputs=$3
work=$4
runs=${5:-7}
mkdir -p "$work/$package"
work=$(cd "$work/$package" && pwd)

nargo compile --program-dir "$program" --package "$package" --silence-warnings >/dev/null
nargo execute --program-dir "$program" --package "$package" --silence-warnings --prover-name "$inputs" "$package-witness" >/dev/null
artifact="$program/target/$package.json"
witness="$program/target/$package-witness.gz"
gates=$(bb gates -b "$artifact" -t noir-recursive 2>/dev/null | tr -d ' \n' | sed -E 's/.*"circuit_size":([0-9]+).*/\1/')
bb write_vk -b "$artifact" -o "$work" -t noir-recursive-no-zk >/dev/null 2>&1

times=()
for run in $(seq "$runs"); do
    start=$(perl -MTime::HiRes=time -e 'printf "%.6f", time')
    bb prove -t noir-recursive -b "$artifact" -w "$witness" -k "$work/vk" -o "$work" >/dev/null 2>&1
    end=$(perl -MTime::HiRes=time -e 'printf "%.6f", time')
    times+=("$(echo "$end - $start" | bc)")
done
bb verify -t noir-recursive -k "$work/vk" -p "$work/proof" -i "$work/public_inputs" >/dev/null 2>&1
sorted=$(printf '%s\n' "${times[@]}" | sort -n)
median=$(echo "$sorted" | sed -n "$(((runs + 1) / 2))p")
echo "$package gates=$gates prove_median_s=$median min_s=$(echo "$sorted" | head -1) max_s=$(echo "$sorted" | tail -1) runs=$runs verified=yes"
