#!/usr/bin/env bash
# Installa Riscontro per Linux (GTK4) per l'utente corrente, senza sudo:
# programma in ~/.local/bin, lanciatore e icona in ~/.local/share.
set -euo pipefail
cd "$(dirname "$0")"

ID=io.github.andreae75.Riscontro
DATI="${XDG_DATA_HOME:-$HOME/.local/share}"

# Con cargo install resta scritta la versione, che la Plancia mostra.
cargo install --force --path gtk --root "$HOME/.local"
install -Dm644 "data/$ID.desktop" "$DATI/applications/$ID.desktop"
install -Dm644 data/riscontro.svg "$DATI/icons/hicolor/scalable/apps/$ID.svg"
update-desktop-database "$DATI/applications" 2>/dev/null || true
gtk-update-icon-cache -f -t "$DATI/icons/hicolor" 2>/dev/null || true
echo "Riscontro installato in $HOME/.local/bin/riscontro"
