#!/usr/bin/env bash
# Sends al/matching.al and one choose query to the MCP server of a running AL 0.8.0 node, as a solver would.
# AL 0.8.0 takes all clauses of a method under one header, so this script merges repeated headers first.
set -euo pipefail
dir=$(cd "$(dirname "$0")/.." && pwd)
url=${AL_MCP_URL:-http://127.0.0.1:3031/mcp}

call() {
  jq -n --arg source "$1" '{jsonrpc: "2.0", id: 1, method: "tools/call", params: {name: "queryAL", arguments: {source: $source}}}' |
    curl -s -X POST "$url" -H 'content-type: application/json' -H 'accept: application/json' -d @-
}

source=$(awk '/^[a-z_]+ >> [a-z_]+$/ { if ($0 == last) { blank = 0; next } last = $0 }
  { if (blank) { print ""; blank = 0 } if ($0 == "") { blank = 1; next } print }' "$dir/al/matching.al")

call "$source" | jq -c '.result.structuredContent.status // .result // .error'
start=$(date +%s%N)
call "choose [[[1, 10, 2, 5]], [[2, 6, 1, 10]], [[2, 5, 1, 20]]] Best." | jq -c '.result.structuredContent // .result // .error'
echo "query: $((($(date +%s%N) - start) / 1000000)) ms"
