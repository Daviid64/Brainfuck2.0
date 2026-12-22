#!/bin/bash
# Compare le Rust généré par ./bfc_avant (référence) et par ./bfc (nouveau),
# en ignorant l'en-tête du fichier (commentaire, #![allow], use).
F='^// Fichier|^#!\[allow|^use std::io'
for f in examples/*.bf; do
  n="${f%.bf}"
  rm -f "$n.rs"; ./bfc_avant "$f" --emit-rs > /tmp/a.txt 2>&1; grep -vE "$F" "$n.rs" >> /tmp/a.txt 2>/dev/null
  rm -f "$n.rs"; ./bfc "$f" --emit-rs > /tmp/b.txt 2>&1; grep -vE "$F" "$n.rs" >> /tmp/b.txt 2>/dev/null
  if cmp -s /tmp/a.txt /tmp/b.txt; then echo "OK    $f"; else echo "DIFF  $f"; fi
done
rm -f examples/*.rs
