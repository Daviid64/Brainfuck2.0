# bfc-rs — Compilateur Brainfuck → Rust → binaire

`bfc-rs` compile du code Brainfuck (`.bf`) vers un binaire natif, en passant
par une étape intermédiaire de génération de code **Rust** compilé ensuite
par `rustc`.

```
fichier.bf → vérification syntaxe → IR optimisé → code Rust généré → rustc -O → binaire natif
```

C'est l'équivalent, en Rust, d'un compilateur BF → C classique : au lieu
d'interpréter chaque caractère du source un par un, le programme :

1. fusionne les répétitions (`+++++`, `>>>`, ...) en une seule opération,
2. reconnaît des motifs Brainfuck classiques (`[-]`, `[>]`, `[<]`) et les
   remplace par des opérations directes,
3. traduit le tout en code Rust lisible,
4. délègue l'optimisation finale et la génération de binaire à `rustc -O`.

## Installation / prérequis

- `rustc` et `cargo` installés (`rustc --version` doit fonctionner).
- Aucune dépendance externe : le projet n'utilise que la bibliothèque
  standard.

```bash
cd bfc-rs
cargo build --release
# le binaire est dans target/release/bfc
```

## Utilisation

```bash
bfc <source.bf> [-o output] [--keep-rs] [--stats] [--emit-rs]
```

| Option         | Effet                                                        |
|----------------|---------------------------------------------------------------|
| `-o <nom>`     | Nom du binaire de sortie (défaut : `a.out`)                   |
| `--keep-rs`    | Conserve le fichier `.rs` intermédiaire à côté du source       |
| `--stats`      | Affiche les statistiques d'optimisation (instructions brutes vs IR) |
| `--emit-rs`    | Génère uniquement le code Rust, sans appeler `rustc`           |
| `--help`       | Affiche l'aide                                                 |

### Exemples

```bash
# Compiler et exécuter Hello World
bfc examples/hello.bf -o hello
./hello

# Voir les optimisations appliquées
bfc examples/mult.bf -o mult --stats

# Inspecter le code Rust généré sans compiler
bfc examples/cat.bf --emit-rs
cat examples/cat.rs
```

## Comment fonctionne le compilateur

### 1. Lecture et vérification (`read_file`, `check_brackets`)

Le fichier source est chargé en mémoire, puis un premier passage vérifie
que les crochets `[` et `]` sont bien équilibrés (profondeur qui ne descend
jamais sous zéro, et qui revient à zéro à la fin). En cas d'erreur, le
programme s'arrête immédiatement avec un message explicite.

### 2. Représentation intermédiaire (IR)

Le cœur du compilateur repose sur l'enum `OpKind`, qui représente les
instructions Brainfuck sous une forme plus riche que le texte brut :

| `OpKind`  | Signification                                              |
|-----------|--------------------------------------------------------------|
| `Add`     | incrémente/décrémente la cellule courante (fusion de `+`/`-`) |
| `Move`    | déplace le pointeur (fusion de `>`/`<`)                       |
| `Out`     | `.` — écrit la cellule courante sur la sortie standard         |
| `In`      | `,` — lit un octet depuis l'entrée standard                    |
| `Jz`      | `[` — début de boucle (saute si la cellule vaut 0)              |
| `Jnz`     | `]` — fin de boucle (reboucle si la cellule est non nulle)      |
| `Clear`   | motif `[-]` optimisé : met la cellule à 0 directement           |
| `ScanR`   | motif `[>]` optimisé : avance jusqu'à une cellule nulle          |
| `ScanL`   | motif `[<]` optimisé : recule jusqu'à une cellule nulle          |

### 3. Compilation vers IR (`compile_to_ir`)

Le parsing effectue plusieurs optimisations directement à la volée :

- **Fusion d'instructions répétées** : `+++++` devient un seul `Add(5)` au
  lieu de cinq opérations séparées. Idem pour `>>>` → `Move(3)`.
- **Reconnaissance de motifs** : `[-]`, `[>]` et `[<]` sont remplacés par
  des opérations directes (`Clear`, `ScanR`, `ScanL`) au lieu d'être
  compilés comme des boucles génériques.
- **Gestion des boucles** : une pile (`loop_stack`) associe à chaque `[`
  un identifiant unique, réutilisé par le `]` correspondant. Comme les
  boucles Brainfuck sont toujours parfaitement imbriquées, ces
  identifiants ne sont en réalité même pas nécessaires pour la génération
  Rust (contrairement à la version C historique qui utilisait des `goto`
  avec labels) : chaque `Jz`/`Jnz` se traduit directement par un bloc
  `while { ... }` imbriqué.

### 4. Génération de code Rust (`gen_rust`)

Chaque instruction IR est traduite en Rust idiomatique :

- `Add` / `Move` → arithmétique **wrapping** (`wrapping_add`,
  `wrapping_sub`) pour reproduire le comportement modulo-256 d'un
  `unsigned char` en C, et un pointeur qui boucle sur le ruban (`% TAPE_SIZE`).
- `Out` → `out.write_all(&[tape[ptr]])` via un `BufWriter` pour l'efficacité.
- `In` → lecture d'un octet ; en cas d'EOF, la cellule est mise à **0**
  (convention standard qui permet aux boucles du type `,[.,]` de se
  terminer proprement).
- `Jz` / `Jnz` → `while tape[ptr] != 0 { ... }` (pas de `goto` nécessaire :
  Rust n'en a pas, et les `while` imbriqués suffisent puisque les boucles
  BF sont toujours bien parenthésées).
- `Clear` → `tape[ptr] = 0;`
- `ScanR` / `ScanL` → boucle `while tape[ptr] != 0 { ptr = ... }`.

Le générateur évite aussi les avertissements `rustc` inutiles : `use ...
Read` et `let mut stdin_lock` ne sont émis que si le programme utilise
réellement `,` (entrée), et `ptr` n'est déclaré `mut` que si le programme
déplace effectivement le pointeur.

### 5. Compilation finale (`main`)

Sans `--emit-rs`, le fichier Rust généré est écrit dans
`/tmp/bfc_<pid>.rs`, compilé avec `rustc -O -o <sortie> <fichier.rs>`, puis
supprimé (sauf si `--keep-rs`, auquel cas il est renommé et conservé à
côté du fichier source).

## Différences avec une version C (gcc)

| Aspect                  | Backend C (gcc)                          | Backend Rust (rustc) — ce projet         |
|--------------------------|-------------------------------------------|--------------------------------------------|
| Boucles `Jz`/`Jnz`        | `goto` + labels                            | `while` imbriqués (pas de `goto` en Rust)   |
| Arithmétique des cellules | `unsigned char` (wrap natif)               | `wrapping_add`/`wrapping_sub` explicites    |
| Accès au ruban            | pas de vérification de bornes              | bornes vérifiées à chaque accès (sûr, léger coût) |
| Backend de compilation    | `gcc -O2`                                  | `rustc -O`                                  |

## Exemples fournis (`examples/`)

- **`hello.bf`** — le classique "Hello World!" en Brainfuck. Démontre
  la fusion des `+`/`-`/`>`/`<` et les boucles imbriquées.
- **`mult.bf`** — calcule `8 × 9` et affiche le résultat comme un octet
  brut (72). Démontre les boucles imbriquées avec cellule de sauvegarde
  et le motif `[-]` (optimisé en `Clear`).
- **`cat.bf`** — programme `cat` minimal (`,[.,]`) qui recopie l'entrée
  standard sur la sortie standard jusqu'à EOF. Démontre `,` et `.` ainsi
  que la gestion de fin d'entrée.

> ⚠️ **Piège classique des commentaires en Brainfuck** : Brainfuck n'a
> aucune syntaxe de commentaire dédiée — tout caractère qui n'est pas l'un
> des huit symboles (`+ - < > [ ] . ,`) est simplement ignoré. Cela veut
> dire qu'un commentaire en prose contenant un point (`.`) ou une virgule
> (`,`) sera interprété comme une vraie instruction (`Out`/`In`) ! Pour
> cette raison, les fichiers `.bf` de ce projet ne contiennent **que** du
> code, sans aucune prose explicative mêlée au source.

## Tester rapidement

```bash
cargo build --release
./target/release/bfc examples/hello.bf -o /tmp/hello && /tmp/hello
./target/release/bfc examples/mult.bf -o /tmp/mult && ./tmp/mult | od -An -tu1
./target/release/bfc examples/cat.bf -o /tmp/cat && echo -n "salut" | /tmp/cat
bfc examples/cat.bf -o cat
```
