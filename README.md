# bfc-rs : Brainfuck 2.0

`bfc-rs` est un compilateur pour un **Brainfuck étendu**, écrit en Rust. Il lit un programme `.bf`, le traduit en code Rust optimisé, puis appelle `rustc` pour produire un exécutable natif.

Le langage garde le modèle du Brainfuck (une bande mémoire, un pointeur, des boucles) et y ajoute des raccourcis pour écrire plus vite : répétitions, valeurs, calculs, textes, constantes, variables.

```
programme.bf  →  lexeur  →  IR optimisé  →  code Rust  →  rustc  →  exécutable
```

---

## Utilisation

### Prérequis

[Rust](https://rustup.rs) (le compilateur appelle `rustc`).

### Construire le compilateur

```bash
cargo build --release
cp target/release/bfc .
```

### Compiler et lancer un programme

```bash
./bfc examples/bonjour.bf -o bonjour
./bonjour
```

### Options

| Option | Effet |
|---|---|
| `-o <nom>` | nom de l'exécutable (par défaut `a.out`) |
| `--stats` | affiche les instructions brutes, les instructions après optimisation et le taux de réduction |
| `--emit-rs` | génère seulement le code Rust (`programme.rs`), sans compiler |
| `--keep-rs` | conserve le fichier `.rs` intermédiaire |
| `--help` | affiche l'aide |

---

## Le modèle mémoire

- Une **bande** de **30 000 cases**, toutes à 0 au départ.
- Chaque case est un octet : une valeur de **0 à 255**. Elle repasse à 0 après 255 (et à 255 après 0).
- Un **pointeur** indique la case courante. La bande est **circulaire** : après la dernière case, on revient à la première.

```
cases :   [ 5 ] [ 0 ] [ 7 ] [ 0 ] ...
            0     1     2     3
                        ↑
                     pointeur
```

---

## Les 8 instructions du Brainfuck standard

| Symbole | Effet |
|---|---|
| `+` | ajoute 1 à la case courante |
| `-` | retire 1 à la case courante |
| `>` | déplace le pointeur d'une case vers la droite |
| `<` | déplace le pointeur d'une case vers la gauche |
| `.` | affiche la case courante (comme un caractère) |
| `,` | lit un caractère au clavier et le met dans la case courante (0 en fin d'entrée) |
| `[` | si la case vaut 0, saute après le `]` correspondant |
| `]` | si la case n'est pas 0, revient après le `[` correspondant |

Exemple : afficher `A` (8 × 8 + 1 = 65).

```
++++++++[>++++++++<-]>+.
```

---

## Les extensions

### Commentaires : `//`

Tout ce qui suit `//` jusqu'à la fin de la ligne est ignoré.

```
72=.        // affiche H
```

> Les caractères `"`, `'`, `(`, `#`, `=`, les chiffres et les mots ont un sens dans le code. **Écrivez vos remarques dans des `//`**, pas entre les instructions.

### Répétition : `n` devant une instruction

Un nombre collé devant une instruction la répète. Instructions répétables : `+ - < > . , $ @`.

| Écriture | Équivaut à |
|---|---|
| `12+` | `++++++++++++` |
| `5>` | `>>>>>` |
| `3.` | `...` |

```
65=3.       // affiche AAA
```

### Affecter une valeur : `n=`

`n=` met la case courante à la valeur `n`, quelle que soit sa valeur précédente. `=` tout seul met la case à 0.

```
72=.        // affiche H
=           // case remise à 0
(0-1)=      // case à 255 (le résultat est ramené entre 0 et 255)
```

### Caractères : `'A'`

Entre apostrophes, un caractère ASCII devient son code. On peut l'utiliser partout où un nombre est attendu.

| Écriture | Valeur |
|---|---|
| `'A'` | 65 |
| `'\n'` | 10 |
| `'\''` | 39 |

```
'A'=.       // affiche A
```

### Calculs à la compilation

Les calculs sont effectués par le compilateur. Le programme généré ne contient que le résultat.

| Opérateur | Sens | Où l'écrire |
|---|---|---|
| `*` `/` `%` | multiplication, division entière, reste | collés aux nombres : `7*10` |
| `+` `-` | addition, soustraction | **uniquement entre parenthèses** : `(7+3)` |
| `( )` | regroupement | les espaces sont autorisés dedans |

```
7*10=.              // 70 est la lettre F
('A'+1)=.           // B
(2*3)+              // répète le + six fois
```

Pourquoi des parenthèses pour `+` et `-` ? Parce que `7+` veut déjà dire « répéter le `+` sept fois ».

Notes :
- `//` n'est jamais une division : c'est un commentaire. Écrivez `10/2`.
- Il n'y a pas de moins unaire : pour un nombre négatif, écrivez `(0-5)`.
- Les calculs utilisent des entiers de 64 bits signés. La division par zéro et les dépassements donnent une erreur.

### Afficher un nombre : `#`

`#nombre.` écrit le nombre **en chiffres** (c'est le `.` qui déclenche l'affichage). Cela fonctionne aussi avec un calcul ou une constante.

```
#50.                // affiche 50
#7*10.              // affiche 70
#(2+3)*4.           // affiche 20
#(0-5).             // affiche -5
#123456789012345678901234567890.   // taille illimitée pour un nombre écrit tel quel
```

Sans le `.` final, rien n'est affiché.

### Afficher un texte : `"..."`

`"texte".` écrit le texte (le `.` final est obligatoire). Les accents fonctionnent.

```
"Bonjour le monde !\n".
```

| Séquence | Caractère |
|---|---|
| `\n` | retour à la ligne |
| `\t` | tabulation |
| `\r` | retour chariot |
| `\0` | octet nul |
| `\"` | guillemet |
| `\'` | apostrophe |
| `\\` | antislash |

Un `//` dans un texte n'est pas un commentaire.

### Chaînes en mémoire : `$` et `@`

| Instruction | Effet |
|---|---|
| `$` | affiche les cases à partir de la case courante, jusqu'à la première case à 0 |
| `@` | lit une ligne au clavier et la range à partir de la case courante, suivie d'un 0 (le pointeur ne bouge pas) |

```
@$              // lit une ligne, puis la réaffiche
```

### Aller directement à une case : `P -> case`

`P -> 17` place le pointeur sur la case 17, sans compter les `>` ni les `<`. On peut aussi écrire un calcul, une constante ou une variable.

```
P -> 2 72=
P -> 3 105=
P -> 2 $            // affiche : Hi
```

Les espaces autour de `->` sont facultatifs. Un numéro supérieur à 29 999 fait le tour de la bande.

### Constantes : `C:nom=valeur`

Une constante donne un **nom à une valeur connue à la compilation**. Elle ne peut pas être redéfinie.

```
C:taille=10*4
C:lettre='A'
C:double=taille*2        // une constante peut utiliser les précédentes

#taille. 10=.            // affiche 40
(lettre+2)=. 10=.        // affiche C
```

On utilise le nom partout où un nombre est attendu : `nom=`, `nom+`, `#nom.`, `P -> nom`, dans un calcul `(nom+1)`.

La valeur peut être un nombre, un caractère `'A'` ou un calcul. Un mot qui n'est pas défini est un simple commentaire.

### Variables : `V:nom=valeur`

Une variable donne un **nom à une case mémoire**. Le compilateur choisit la case : la première variable prend la case 0, la suivante la case 1, et ainsi de suite.

```
V:a=72              // case 0
V:b=105             // case 1
V:c=10              // case 2
V:fin=0             // case 3 : le zéro qui termine la chaîne

P -> a $            // affiche : Hi + retour à la ligne
P -> b 33=          // modifie la variable b
P -> a $            // affiche : H! + retour à la ligne
```

- Une déclaration place le pointeur **sur la variable** qu'elle vient de créer.
- Pour se placer sur une variable : `P -> nom`.
- Une variable s'initialise toujours (`=valeur` est obligatoire).
- On ne peut pas utiliser le nom d'une variable comme un nombre (`(a+1)` donne une erreur) : une variable est une case qui change pendant l'exécution.
- Les variables occupent les cases 0, 1, 2… Si vous utilisez aussi des cases de travail avec `>` et `<`, prenez-les **après** la dernière variable (par exemple `P -> 100`).

Les noms de constantes et de variables sont uniques. `C`, `P` et `V` sont réservés.

---

## Exemples complets

### Texte et nombres

```
"Résultat : ".#7*6.  10=.      // Résultat : 42
```

### Boucle de multiplication

```
+++++++++[->+++++++<]>++.      // 9 × 7 + 2 = 65 : affiche A
```

### Deux lettres avec `P ->`

```
P -> 2 72=
P -> 3 105=
P -> 2 $                       // Hi
```

### Écho d'une ligne

```
@$
```

### Variables en chaîne

```
C:base=65
V:a=72
V:b=105
V:c=10
V:fin=0
V:d=(base+1)

P -> a $                       // Hi
P -> d .  10=.                 // B
```

---

## Optimisations automatiques

Le compilateur applique ces optimisations sans changer le comportement du programme :

| Optimisation | Exemple |
|---|---|
| fusion des `+`/`-` et des `<`/`>` | `+++--` devient « ajouter 1 » |
| remise à zéro | `[-]` et `[+]` deviennent « case = 0 » |
| recherche d'une case nulle | `[>]` et `[<]` |
| boucles de multiplication et de copie | `[->+<]` ou `[->++<]` deviennent une seule opération |

Utilisez `--stats` pour voir le gain :

```bash
./bfc programme.bf --stats --emit-rs
```

---

## Messages d'erreur

Les erreurs indiquent le numéro de ligne.

| Message | Cause |
|---|---|
| `']' sans '['` / `'[' non fermé(s)` | crochets mal appariés |
| `chaîne non fermée` | guillemet final manquant |
| `caractère non fermé` / `caractère vide ''` | apostrophe mal fermée |
| `séquence d'échappement inconnue` | un `\x` non géré dans un texte |
| `division par zéro` / `modulo par zéro` | calcul invalide |
| `parenthèse fermante ')' manquante` | parenthèse oubliée |
| `répétition trop grande` | plus de 1 000 000 de répétitions |
| `'x' est déjà défini (ligne N)` | nom de constante ou de variable réutilisé |
| `constante inconnue : 'x'` | nom utilisé sans définition |
| `'x' est une variable : utilisez 'P -> x'` | variable utilisée comme un nombre |
| `'C' est un nom réservé` | nom interdit |

---

## Points d'attention

- **Les commentaires** : tout ce qui est écrit entre les instructions est interprété (chiffres, `"`, `'`, `(`, `=`, `#`, mots définis). Mettez vos remarques après `//`.
- **Les espaces** : `7*10` ne doit pas contenir d'espaces hors parenthèses. Pour une répétition ou une affectation, le nombre doit être collé à l'instruction (`3.` et non `3 .`).
- **Un texte ou un nombre sans `.`** derrière n'affiche rien.
- **`$` s'arrête au premier 0** : placez un 0 après la dernière lettre (par exemple `V:fin=0`).
- **Les valeurs** des cases restent entre 0 et 255, quel que soit le calcul.
- **Compatibilité avec le Brainfuck standard** : un programme qui ne contient que les 8 instructions fonctionne. Mais les anciens commentaires écrits au milieu du code peuvent changer de sens avec les extensions ci-dessus.
- Maximum : 1 024 boucles imbriquées.

---

## Organisation du projet

| Chemin | Contenu |
|---|---|
| `src/main.rs` | le compilateur |
| `examples/` | programmes d'exemple et cas d'erreur |
| `build.sh` | compile, copie le compilateur et lance les tests |
| `tests.sh` | compare le code généré par le compilateur actuel (`./bfc`) avec une version de référence (`./bfc_avant`) |

Le compilateur suit ces étapes dans `src/main.rs` :

1. `lex` : découpe le programme en éléments (avec numéros de ligne), gère commentaires, nombres, calculs, textes, constantes, variables.
2. `check_brackets` : vérifie les crochets.
3. `lower` puis `compile_to_ir` : produit l'IR (une liste d'instructions simples).
4. `optimize_loops` : transforme les boucles de multiplication.
5. `gen_rust` : écrit le code Rust.
6. `rustc` : produit l'exécutable.
