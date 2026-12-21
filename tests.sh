#!/bin/bash
# Compare le compilateur actuel (./bfc) avec la référence (./bfc_avant)
for f in examples/*.bf; do
  ./bfc_avant "$f" --emit-rs > /dev/null 2>&1 && mv "${f%.bf}.rs" /tmp/avant.rs
  ./bfc "$f" --emit-rs > /dev/null 2>&1 && mv "${f%.bf}.rs" /tmp/apres.rs
  diff -q /tmp/avant.rs /tmp/apres.rs > /dev/null && echo "OK    $f" || echo "DIFF  $f"
done
