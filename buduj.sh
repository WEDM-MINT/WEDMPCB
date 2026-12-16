#!/bin/bash
# Budowanie programu WEDMPCB.
#   ./buduj.sh          -> testy + wersja release: target/release/wedmpcb
#   ./buduj.sh szybko   -> tylko budowanie, bez testów
#   ./buduj.sh windows  -> wersja dla Windowsa: target/x86_64-pc-windows-gnu/release/wedmpcb.exe (potrzebny mingw-w64)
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
if [ "$1" = windows ]; then
  cargo build --release -p wedmpcb --target x86_64-pc-windows-gnu
  echo "Gotowe: $(pwd)/target/x86_64-pc-windows-gnu/release/wedmpcb.exe"
  exit
fi
cargo build --release -p wedmpcb
echo "Gotowe: $(pwd)/target/release/wedmpcb"
