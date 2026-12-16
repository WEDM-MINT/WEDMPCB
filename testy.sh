#!/bin/bash
# Wszystkie testy WEDMPCB (pierwsze uruchomienie buduje biblioteki i trwa kilka minut).
set -e
cd "$(dirname "$0")"
cargo test --quiet --workspace
