#!/bin/bash
# Budowanie programu WEDMPCB.
#   ./buduj.sh          -> testy + wersja release: target/release/wedmpcb
#   ./buduj.sh szybko   -> tylko budowanie, bez testów
set -e
# Rust z systemu (rustup) albo - na komputerze, na ktorym program powstal - z dysku WEDM, bez sieci
if [ -d "$HOME/WEDM/APLIKACJE/rust/cargo" ]; then
  export RUSTUP_HOME=$HOME/WEDM/APLIKACJE/rust/rustup CARGO_HOME=$HOME/WEDM/APLIKACJE/rust/cargo
  export PATH=$CARGO_HOME/bin:$PATH CARGO_NET_OFFLINE=true
fi
cd "$(dirname "$0")"
if [ "$1" != szybko ]; then
  cargo test --quiet --workspace
fi
cargo build --release -p wedmpcb
echo "Gotowe: $(pwd)/target/release/wedmpcb"
