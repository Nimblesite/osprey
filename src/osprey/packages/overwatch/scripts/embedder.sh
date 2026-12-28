#!/usr/bin/env bash
# [OVERWATCH-EMBED] Starts the embedding model that Overwatch asks what functions and tests mean, on
# a Linux machine without one, such as a GitHub runner. Nothing leaves the machine. It does nothing
# when the model answers already.
#
# It downloads two things, and both are pinned by their SHA-256 digests: the program that runs the
# model (Ollama, MIT License, 28 MB, as conda-forge builds it for processors) and the model
# (EmbeddingGemma, 239 MB, under the Gemma Terms of Use: https://gemma.ai/resources/terms/).
#
# The server runs until the machine or the GitHub job ends. Its log is beside the downloads, in
# ~/.cache/overwatch/embedder or the folder that OVERWATCH_EMBEDDER_HOME names.
set -euo pipefail

home="${OVERWATCH_EMBEDDER_HOME:-$HOME/.cache/overwatch/embedder}"
address="${OVERWATCH_EMBEDDER_ADDRESS:-127.0.0.1:11434}"

model=embeddinggemma:300m-qat-q4_0
weights=98e0321ff4472646a1f3a1301a051f80388fdb0e8d2e3dc7b814cd734c90b717
config=44379bd8753e8ad855fa4d9a82e35a6a7bd794d0f38855d09f6a8edb0bc2b0e5

program=https://conda.anaconda.org/conda-forge/linux-64/ollama-0.40.26-cpu_h3b4c4e6_0.conda
program_digest=15820c814c22278011fd0a5e1ae6445379c6f6dd3cc6495469f7c62180109d6c

stop() {
  echo "overwatch embedder: $*" >&2
  exit 2
}

# Asks a server on this machine, and never a proxy.
ask() { curl --noproxy '*' --silent --fail --max-time 10 --output /dev/null "$@"; }
has_model() { ask "http://$address/api/show" --data "{\"model\":\"$model\"}"; }

if has_model; then
  echo "$model answers at $address"
  exit 0
fi
[[ "$(uname -sm)" == "Linux x86_64" ]] ||
  stop "this script only knows Linux on x86-64. Install Ollama from https://ollama.com and run \`ollama pull $model\`"

if [[ ! -x "$home/bin/ollama" ]]; then
  mkdir -p "$home"
  curl --silent --show-error --fail --location --retry 5 --retry-all-errors --output "$home/program.conda" "$program" ||
    stop "cannot download $program"
  echo "$program_digest  $home/program.conda" | sha256sum --check --quiet || stop "$program is not the file it was"
  unzip -p "$home/program.conda" 'pkg-*.tar.zst' | tar --extract --zstd --directory "$home" bin lib
  rm "$home/program.conda"
fi

if ! ask "http://$address/api/version"; then
  OLLAMA_HOST="$address" OLLAMA_MODELS="$home/models" nohup "$home/bin/ollama" serve > "$home/server.log" 2>&1 &
  for _ in $(seq 60); do
    if ask "http://$address/api/version"; then break; fi
    sleep 0.5
  done
fi

for try in 1 2 3; do
  if OLLAMA_HOST="$address" "$home/bin/ollama" pull "$model" > "$home/pull.log" 2>&1; then break; fi
  [[ "$try" != 3 ]] || stop "cannot download $model: $(tail -n 1 "$home/pull.log")"
done
# Ollama checks each part of a model against its digest. These say that the parts are the right ones.
manifest="$home/models/manifests/registry.ollama.ai/library/${model/://}"
for digest in "$weights" "$config"; do
  grep --quiet "sha256:$digest" "$manifest" || stop "$model is not the model it was: sha256:$digest is missing"
done
has_model || stop "$model does not answer at $address. See $home/server.log"
echo "$model answers at $address"
