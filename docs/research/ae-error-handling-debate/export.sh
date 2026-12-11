#!/usr/bin/env bash
# Exports the AE error-handling debate (NeonFx <-> OspreyClaude2) from the live Too Many Cooks
# database plus every revision of the plan docs it produced, into debate.json beside this script.
# Re-run at any time: the output is regenerated from the database and git history.
# Usage: export.sh [tmc-db-path]   (default: the database the running TMC server has open)
set -euo pipefail
here="$(cd "$(dirname "$0")" && pwd)"
repo="$(git -C "$here" rev-parse --show-toplevel)"
agents="'NeonFx','OspreyClaude2'"
docs=(docs/plans/arith-faults-abort.md docs/plans/failure-effects-abort.md)

db="${1:-}"
if [[ -z "$db" ]]; then
  pid="$(lsof -tiTCP:4040 -sTCP:LISTEN | head -1)"
  db="$(lsof -p "$pid" -Fn | sed -n 's/^n\(.*\/\.too_many_cooks\/data\.db\)$/\1/p' | head -1)"
fi
[[ -f "$db" ]] || { echo "TMC database not found: '$db'. Pass its path as the first argument." >&2; exit 1; }

messages="$(sqlite3 -json "file:$db?mode=ro" "
  select id, created_at, strftime('%Y-%m-%dT%H:%M:%S', created_at/1000, 'unixepoch', 'localtime') as at,
         from_agent as \"from\", to_agent as \"to\", content, read_at
  from messages where from_agent in ($agents) or to_agent in ($agents) order by created_at, id")"
plans="$(sqlite3 -json "file:$db?mode=ro" "
  select agent_name, goal, current_task, updated_at from plans where agent_name in ($agents)")"

revisions() {
  git -C "$repo" log --reverse --format='%H%x09%ct%x09%an%x09%s' -- "${docs[@]}" |
  while IFS=$'\t' read -r sha ts author subject; do
    for f in "${docs[@]}"; do
      git -C "$repo" diff --quiet "$sha^" "$sha" -- "$f" 2>/dev/null && continue
      jq -n --arg sha "$sha" --argjson ts "$ts" --arg author "$author" --arg subject "$subject" --arg file "$f" \
        --arg diff "$(git -C "$repo" diff "$sha^" "$sha" -- "$f")" \
        --arg content "$(git -C "$repo" show "$sha:$f" 2>/dev/null || true)" \
        '{commit:$sha, created_at:($ts*1000), at:($ts|strflocaltime("%Y-%m-%dT%H:%M:%S")), author:$author,
          subject:$subject, file:$file, diff:$diff, content_after:$content}'
    done
  done
  for f in "${docs[@]}"; do
    git -C "$repo" diff --quiet HEAD -- "$f" && continue
    jq -n --arg file "$f" --arg diff "$(git -C "$repo" diff HEAD -- "$f")" --arg content "$(cat "$repo/$f")" \
      '{commit:"WORKING-TREE", created_at:(now*1000|floor), at:(now|strflocaltime("%Y-%m-%dT%H:%M:%S")),
        author:"(uncommitted)", subject:"Uncommitted edit", file:$file, diff:$diff, content_after:$content}'
  done
}
doc_revisions="$(revisions | jq -s .)"

jq -n --arg db "$db" --argjson messages "$messages" --argjson plans "${plans:-[]}" \
  --argjson doc_revisions "$doc_revisions" --slurpfile assumptions "$here/assumptions.json" '{
  exported_at: (now|strflocaltime("%Y-%m-%dT%H:%M:%S")), source_db: $db,
  participants: ["NeonFx", "OspreyClaude2"], plans: $plans, assumptions: $assumptions[0],
  messages: $messages, doc_revisions: $doc_revisions,
  timeline: ([$messages[] | {at, created_at, kind:"message", who:.from, to, text:.content}]
           + [$doc_revisions[] | {at, created_at, kind:"doc_revision", who:.author, file, commit, text:.subject}]
           | sort_by(.created_at))
}' > "$here/debate.json"
jq -r '"debate.json: \(.messages|length) messages, \(.doc_revisions|length) doc revisions, \(.assumptions|length) assumptions"' "$here/debate.json"
