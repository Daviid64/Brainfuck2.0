# Brainfuck 2.0 (bfc-rs)

Un compilateur écrit en Rust qui transforme des programmes **Brainfuck étendus** (`.bf`) en code Rust, puis appelle `rustc` pour produire un exécutable rapide.

Le but : garder l'esprit du Brainfuck (une bande de cases, un pointeur, des instructions très courtes), mais pouvoir écrire des programmes bien plus vite, avec des variables, du texte, des calculs et des conditions.

Tout programme Brainfuck classique fonctionne tel quel.

---

## Sommaire

1. [Installation et utilisation](#installation-et-utilisation)
2. [Le modèle mémoire](#le-modèle-mémoire)
3. [Les instructions classiques](#les-instructions-classiques)
4. [Commentaires](#commentaires)
5. [Nombres, répétitions et affectations](#nombres-répétitions-et-affectations)
6. [Afficher du texte et des nombres](#afficher-du-texte-et-des-nombres)
7. [Constantes](#constantes)
8. [Variables et pointeur](#variables-et-pointeur)
9. [Grands nombres](#grands-nombres)
10. [Accès mémoire par adresse](#accès-mémoire-par-adresse)
11. [Copier une variable](#copier-une-variable)
12. [Calculs sur variables](#calculs-sur-variables) (dont les [opérations sur les bits](#opérations-sur-les-bits))
13. [Conditions](#conditions)
14. [Boucles](#boucles)
15. [Textes](#textes)
16. [La pile](#la-pile)
17. [Fonctions](#fonctions)
18. [Démarrer sans Linux](#démarrer-sans-linux)
19. [Mots réservés](#mots-réservés)
20. [Exemples complets](#exemples-complets)
21. [Optimisations](#optimisations)
22. [Messages d'erreur](#messages-derreur)
23. [Pièges à éviter](#pièges-à-éviter)
24. [Organisation du projet](#organisation-du-projet)
25. [Feuille de route](#feuille-de-route)

---

## Installation et utilisation

Il faut **Rust** (`rustc` et `cargo`) installé.

```bash
./build.sh                  # compile le projet, copie le compilateur en ./bfc, lance les tests
```

Compiler et lancer un programme :

```bash
./bfc examples/bonjour.bf -o bin/bonjour
./bin/bonjour
```

Options :

| Option | Effet |
|---|---|
| `-o nom` | nom de l'exécutable produit (par défaut `a.out`) |
| `--keep-rs` | garde le fichier Rust généré à côté du `.bf` |
| `--os` | produit un programme qui démarre **sans Linux** (voir [Démarrer sans Linux](#démarrer-sans-linux)) |
| `--emit-rs` | génère seulement le fichier Rust, sans appeler `rustc` |
| `--stats` | affiche combien d'instructions l'optimiseur a supprimées |
| `--help` | affiche l'aide |

---

## Le modèle mémoire

- Une bande de **30 000 cases**, numérotées à partir de 0.
- Chaque case contient un nombre de **0 à 255**. Dépasser revient à 0 (`255 + 1 = 0`), et descendre sous 0 revient à 255.
- Pour des nombres plus grands, une variable peut occuper **2 ou 4 cases consécutives** (voir [Grands nombres](#grands-nombres)).
- Un **pointeur** désigne la case courante. Il est circulaire : après la dernière case, on revient à la première.
- Au départ, toutes les cases valent 0 et le pointeur est sur la case 0.

---

## Les instructions classiques

| Instruction | Effet |
|---|---|
| `+` / `-` | ajoute / retire 1 à la case courante |
| `>` / `<` | déplace le pointeur à droite / à gauche |
| `.` | affiche la case courante comme un caractère (code ASCII) |
| `,` | lit un caractère au clavier et le met dans la case courante |
| `[` ... `]` | boucle : répète tant que la case courante n'est pas 0 |

Deux instructions ajoutées :

| Instruction | Effet |
|---|---|
| `$` | affiche le texte qui commence à la case courante, jusqu'à la première case à 0 |
| `@` | lit une ligne au clavier et l'écrit dans les cases à partir de la case courante, suivie d'un 0 |

```
@$        // lit une ligne et la réaffiche
,[.,]     // recopie l'entrée, caractère par caractère
```

---

## Commentaires

Tout ce qui suit `//` jusqu'à la fin de la ligne est ignoré.

```
65=.      // affiche A
```

Écrivez toujours vos commentaires avec `//`. Du texte libre est ignoré tant qu'il ne contient pas de mot réservé ni de nom de constante ou de variable.

---

## Nombres, répétitions et affectations

Un nombre placé **devant** une instruction la répète. Cela fonctionne avec `+ - < > . , $ @`.

| Écriture | Équivaut à |
|---|---|
| `12+` | `++++++++++++` |
| `5>` | `>>>>>` |
| `3.` | `...` |

Un nombre suivi de `=` **met la case courante à cette valeur** :

| Écriture | Effet |
|---|---|
| `72=` | la case courante vaut 72 |
| `=` | la case courante vaut 0 |
| `(0-1)=` | la case courante vaut 255 (le résultat est pris modulo 256) |

Un nombre peut s'écrire en **hexadécimal** avec `0x` : `0xFF` vaut 255 et `0xB8000` vaut 753664. C'est l'écriture habituelle des adresses et des couleurs.

Un **caractère** entre apostrophes vaut son code ASCII : `'A'` vaut 65. Les échappements `'\n'`, `'\t'`, `'\r'`, `'\0'`, `'\\'`, `'\''` et `'\"'` sont acceptés.

```
'H'=. 'i'=. 10=.      // affiche Hi, puis un retour à la ligne
65=.                  // A
3+ .                  // D
```

### Calculs à la compilation

Partout où un nombre est attendu, on peut écrire un calcul. Il est fait **par le compilateur**, pas par le programme.

| Opération | Exemple | Résultat |
|---|---|---|
| multiplication | `7*10` | 70 |
| division entière | `100/7` | 14 |
| reste | `100%7` | 2 |
| avec parenthèses | `(2+3)*4` | 20 |
| avec un caractère | `('A'+1)` | 66 |

`+` et `-` ne sont acceptés qu'**entre parenthèses** : `(2+3)`, pas `2+3`. Sinon `+` serait l'instruction « ajouter 1 ». Le symbole `//` n'est jamais une division : c'est un commentaire.

---

## Afficher du texte et des nombres

| Écriture | Effet |
|---|---|
| `"Bonjour\n".` | affiche le texte. **Le point final est obligatoire** |
| `#50.` | affiche le nombre 50 en chiffres |
| `#7*10.` | affiche 70 (calcul fait à la compilation) |
| `#taille.` | affiche la valeur d'une constante |
| `#age.` | affiche la **valeur actuelle** d'une variable, lue à l'exécution |
| `#.` | affiche la valeur de la case courante en chiffres |
| `$nom.` | affiche un texte, constante ou variable (voir [Textes](#textes)) |

Le point simple `.` continue d'afficher un caractère. Pour comparer :

```
65=.        // affiche la lettre A
65=#.       // met 65 dans la case, puis affiche les chiffres 65
```

Séquences d'échappement dans un texte : `\n` (retour à la ligne), `\t` (tabulation), `\r`, `\0`, `\\`, `\'` et `\"`.

```
"Bonjour !\n".
#7*10. "\n".              // 70
#(0-5). "\n".             // -5
```

`#.` affiche une case : de 0 à 255. `#age.` affiche toute la variable, selon sa largeur (jusqu'à 255, 65 535 ou 4 294 967 295). Un nombre connu à la compilation (`#50.`, `#taille.`) peut être aussi grand que l'on veut.

---

## Constantes

Une constante est une valeur **connue à la compilation**, qui n'occupe aucune case.

```
C: taille = 40
C: double = taille*2
#taille. " ". #double. "\n".        // 40 80
```

- Se déclare avec `C: nom = valeur`. La valeur peut être un calcul, ou une autre constante. Les espaces sont libres : `C:nom=valeur` et `C: nom = valeur` sont équivalents.
- Une constante peut aussi être un **texte** : `C: chien = caniche` (voir [Textes](#textes)).
- S'utilise partout où un nombre est attendu : `taille+` ajoute 40, `taille=` met 40 dans la case.
- Un nom ne peut être défini qu'une fois (constantes et variables partagent les mêmes noms).
- Un nom commence par une lettre ou `_`, puis lettres, chiffres ou `_`.

---

## Variables et pointeur

Une variable est une **case de la bande** à laquelle on donne un nom.

```
V: age = 25
V: note = 12
#age. " ". #note. "\n".            // 25 12
P -> age 30=                       // age devient 30
#age. "\n".                        // 30
```

- `V: nom = valeur` (ou `V:nom=valeur`, les espaces sont libres) réserve automatiquement la prochaine case libre (0, 1, 2...) et y met la valeur. Le pointeur se retrouve **sur la dernière variable déclarée**.
- `P -> nom` place le pointeur sur la variable. `P` se lit « pointeur ».
- `P -> 17` place le pointeur directement sur la case 17. Les constantes et les calculs sont acceptés : `P -> taille`, `P -> (2+3)`.
- Un nom de variable ne s'emploie pas comme un nombre : pour `age+`, écrivez `P -> age` puis `+`.

Exemple avec des cases numérotées à la main :

```
P -> 5  72=                // case 5 = 'H'
P -> 6  105=               // case 6 = 'i'
P -> 7  =                  // case 7 = 0 (fin du texte)
P -> 5  $                  // affiche Hi
```

---

## Grands nombres

Une variable `V:` tient sur une case : de 0 à 255. Pour des nombres plus grands, on choisit sa largeur à la déclaration :

| Déclaration | Taille | Valeurs possibles |
|---|---|---|
| `V: nom = valeur` (ou `V8:`) | 1 case | 0 à 255 |
| `V16: nom = valeur` | 2 cases | 0 à 65 535 |
| `V32: nom = valeur` | 4 cases | 0 à 4 294 967 295 |

```
V16: total = 1000
V32: gros = 100000
V: petit = 25
#total. " ". #gros. " ". #petit. "\n".        // 1000 100000 25
```

- Les cases de la bande restent des octets. Un nombre de plusieurs octets occupe des cases **consécutives**, le **poids faible d'abord** : `V16: a = 258` met 2 dans la première case et 1 dans la suivante (258 = 1 × 256 + 2).
- Les variables sont rangées dans l'ordre de déclaration, chacune sur le nombre de cases de sa largeur.
- `P -> a` place le pointeur sur la **première case** (le poids faible). Les instructions classiques (`+`, `-`, `.`...) n'agissent que sur cette case.
- Les calculs, les comparaisons, les copies et `#nom.` utilisent la valeur complète. Ils se mélangent librement : `a + b -> t` accepte des variables de largeurs différentes.
- **Le résultat est coupé à la largeur de la destination** : `300 -> petit` donne 44 (300 modulo 256), et `V16` repart à 0 après 65 535.
- Les nombres connus à la compilation (constantes, `1000`, `(2*3)`) vont jusqu'à 4 294 967 295 dans les calculs et les comparaisons.

### Donner une valeur : `valeur -> variable`

Après la déclaration, on change la valeur d'une variable avec une flèche :

```
V16: t = 0
V32: u = 0
C: k = 500
1000 -> t              // t vaut 1000
70000 -> t             // t vaut 4464 (70000 modulo 65536)
k -> t -> u            // t et u valent 500
4000000000 -> u        // u vaut 4000000000
```

Le nombre à gauche peut être un nombre, un caractère `'A'`, une constante ou un calcul entre parenthèses.

### Exemples

```
V: n = 1
V16: f = 1
tantque n <= 8
  f * n -> f
  n + 1 -> n
fin
#f. "\n".                // 8! = 40320
```

```
V: n = 1
V32: f = 1
tantque n <= 12
  f * n -> f
  n + 1 -> n
fin
#f. "\n".                // 12! = 479001600
```

---

## Accès mémoire par adresse

Jusqu'ici, on se place sur une case avec `P -> 17` ou avec `>` et `<` : l'endroit est écrit dans le programme. L'accès par adresse permet de choisir la case **pendant l'exécution**, selon la valeur d'une variable. C'est ce qui permet les tableaux, les chaînes et les piles.

```
V16: a = 100
V: x = 0
65 -> x
x -> [a]              // écrit 65 dans la case dont le numéro est dans a (la case 100)
a + 1 -> a            // a vaut 101
[a] -> x              // lit la case 101 et la met dans x
```

| Écriture | Effet |
|---|---|
| `[adr] -> x` | **lit** la mémoire à l'adresse contenue dans `adr` et la met dans `x` |
| `x -> [adr]` | **écrit** `x` en mémoire à l'adresse contenue dans `adr` |
| `65 -> [adr]` | écrit un nombre (une seule case, modulo 256) |
| `[200] -> x`, `[base] -> x`, `70 -> [200]` | adresse fixe : un nombre ou une constante |
| `[a] -> x -> [b]` | copie de mémoire à mémoire, en passant par une variable |

Règles :

- **L'adresse est la valeur de la variable** entre crochets, quelle que soit sa largeur (`V:`, `V16:` ou `V32:`). Les crochets doivent contenir un seul nom ou un seul nombre : pour une adresse calculée, calculez-la d'abord dans une variable (`a + 3 -> b`, puis `[b]`).
- **Le nombre de cases lues ou écrites dépend de la variable** : `V:` une case, `V16:` deux cases (`adresse` et `adresse + 1`), `V32:` quatre cases. Poids faible d'abord.
- **La bande est circulaire** : l'adresse est prise modulo 30 000, donc `[30005]` désigne la case 5.
- **Le pointeur ne bouge pas.**
- `[a] -> [b]` n'existe pas : passez par une variable.
- Il n'y a **aucune protection** : écrire à l'adresse d'une variable modifie cette variable. Les variables occupent les premières cases de la bande, dans l'ordre de déclaration : rangez vos tableaux plus loin, par exemple à partir de la case 100.
- Les crochets ne sont un accès mémoire que s'ils contiennent **un seul nom ou nombre** et sont suivis de `->` (ou, après `->`, d'une adresse). Une boucle comme `[ n - 1 -> n ]` reste une boucle.

### Un tableau

```
V16: a = 100
V: x = 0
V: i = 0
V16: s = 0
// remplit les cases 100 à 104 avec 10 20 30 40 50
tantque i < 5
  i * 10 -> x
  x + 10 -> x
  x -> [a]
  a + 1 -> a
  i + 1 -> i
fin
// relit le tableau et en fait la somme
100 -> a
0 -> i
tantque i < 5
  [a] -> x
  s + x -> s
  #x. " ".
  a + 1 -> a
  i + 1 -> i
fin
"\n". #s. "\n".          // 10 20 30 40 50 puis 150
```

### Un texte rangé en mémoire

```
V16: a = 50
72 -> [a]    a + 1 -> a        // H
105 -> [a]   a + 1 -> a        // i
0 -> [a]                       // fin du texte
P -> 50 $ "\n".               // affiche Hi
```

### Une pile avec des fonctions

```
V16: a = 100
V: x = 0
F: pousse x -> [a]  a + 1 -> a :F          // empile x
F: relit a - 1 -> a  [a] -> x :F           // dépile dans x
5 -> x  pousse
6 -> x  pousse
7 -> x  pousse
relit #x. " ".
relit #x. " ".
relit #x. "\n".                            // 7 6 5
```

---

## Copier une variable

```
V: a = 9
V: b = 0
V: c = 0
a -> b -> c
#a. #b. #c. "\n".          // 999
```

| Écriture | Effet |
|---|---|
| `a -> b` | copie la valeur de `a` dans `b` (`a` ne change pas) |
| `a -> b -> c` | copie en chaîne : `a` dans `b`, puis `b` dans `c` |

La source et la destination doivent être des variables déclarées, de largeurs quelconques : la valeur est coupée à la largeur de la destination, ou complétée par des zéros si elle est plus large. Le pointeur ne bouge pas.

---

## Calculs sur variables

Les calculs se font **à l'exécution** et s'écrivent `source opération opérande -> destination`.

```
V: a = 7
V: b = 3
V: t = 0
a + b -> t        // 10
a - b -> t        // 4
b - a -> t        // 252 (résultat modulo 256, car t tient sur une case)
a * b -> t        // 21
a / b -> t        // 2
a % b -> t        // 1
a + 5 -> a        // a devient 12
```

| Partie | Ce qui est accepté |
|---|---|
| source (à gauche) | toujours une **variable** |
| opération | `+` `-` `*` `/` `%` et les [opérations sur les bits](#opérations-sur-les-bits) `&` `\|` `^` `<<` `>>` |
| opérande (à droite) | une variable, un nombre, une constante, un caractère `'A'`, ou un calcul entre parenthèses `(2*3)` |
| destination (après `->`) | une **variable** déclarée (peut être la source elle-même) |

- Le résultat est coupé à la **largeur de la destination** (modulo 256 pour une variable `V:`, modulo 65 536 pour `V16:`, modulo 2³² pour `V32:`).
- Les variables de largeurs différentes se mélangent : le calcul se fait sur les valeurs complètes.
- Diviser par un nombre connu qui vaut 0 donne une erreur de compilation. Diviser par une **variable** qui vaut 0 arrête le programme avec `Erreur d'exécution : division par zéro`.
- Le pointeur ne bouge pas.
- Un calcul commence toujours par une variable : `5 - a -> t` donne une erreur. Écrivez `5 -> t`, puis `t - a -> t`.

### Opérations sur les bits

Elles travaillent sur les bits des nombres (0 et 1 en binaire) et s'écrivent comme les autres calculs. Elles servent surtout aux **drapeaux** et au **matériel**.

| Écriture | Nom | Effet |
|---|---|---|
| `a & b -> t` | ET | un bit vaut 1 s'il vaut 1 dans `a` **et** dans `b` |
| `a \| b -> t` | OU | un bit vaut 1 s'il vaut 1 dans `a` **ou** dans `b` |
| `a ^ b -> t` | OU exclusif | un bit vaut 1 s'il est différent dans `a` et `b` |
| `a << n -> t` | décalage à gauche | décale les bits de `n` rangs vers la gauche (équivaut à multiplier par 2ⁿ) |
| `a >> n -> t` | décalage à droite | décale les bits de `n` rangs vers la droite (équivaut à diviser par 2ⁿ) |

```
V: a = 12              // 1100 en binaire
V: b = 10              // 1010
V: r = 0
a & b -> r             // 8   (1000)
a | b -> r             // 14  (1110)
a ^ b -> r             // 6   (0110)
a ^ 255 -> r           // 243 : inverse tous les bits d'un octet
a << 2 -> r            // 48
a >> 2 -> r            // 3
```

Drapeaux, avec une constante pour le bit 3 :

```
V: f = 0
V: t = 0
C: bit3 = 8
f | bit3 -> f          // allume le bit 3
f & bit3 -> t          // t vaut 8 si le bit est allumé, 0 sinon
f ^ bit3 -> f          // inverse le bit 3
```

- Le résultat est coupé à la largeur de la destination, comme pour les autres calculs.
- Un décalage de **32 rangs ou plus** donne 0.
- Il n'y a pas de « NON » seul : utilisez `a ^ 255` pour un octet, `a ^ 65535` pour une `V16:`, `a ^ 4294967295` pour une `V32:`.

---

## Conditions

```
si a < b
  "a est plus petit\n".
sinon
  "b est plus petit ou égal\n".
fin
```

| Comparaison | Sens |
|---|---|
| `==` / `!=` | égal / différent |
| `<` / `>` | plus petit / plus grand |
| `<=` / `>=` | plus petit ou égal / plus grand ou égal |

- Après `si` : une **variable**, une comparaison, puis une variable, un nombre de 0 à 4 294 967 295, une constante ou un calcul entre parenthèses. La comparaison utilise les valeurs complètes, quelles que soient les largeurs.
- `sinon` est facultatif ; `fin` est obligatoire.
- Pour choisir entre plus de deux cas, utilisez [`sinonsi`](#plusieurs-cas--sinonsi).
- Les `si` peuvent s'imbriquer entre eux et avec les boucles `[ ]`, à condition de se fermer dans l'ordre.
- Les symboles `<` et `>` ne sont des comparaisons qu'**après `si`**. Partout ailleurs ils déplacent le pointeur, même juste après une condition : `si a < b >> 65+ . fin` compare, puis déplace de deux cases.
- La condition ne déplace pas le pointeur.

Condition imbriquée :

```
si a < b
  si a == 5 "cinq\n". sinon "autre\n". fin
sinon
  "grand\n".
fin
```

### Plusieurs cas : sinonsi

`sinonsi` teste une autre condition quand les précédentes sont fausses. **Un seul `fin`** ferme toute la suite.

```
V: note = 14
si note >= 16
  "tres bien\n".
sinonsi note >= 12
  "bien\n".
sinonsi note >= 10
  "passable\n".
sinon
  "insuffisant\n".
fin                          // bien
```

- Les conditions sont essayées dans l'ordre : seul le **premier** cas vrai est exécuté.
- On peut mettre autant de `sinonsi` que l'on veut, avec des nombres ou des textes (`sinonsi cmd == "aide"`).
- `sinon` est facultatif, mais doit être le dernier.
- `sinonsi` s'écrit en un seul mot. `sinon si` en deux mots ouvre un nouveau `si`, qui a besoin de son propre `fin`.

---

## Boucles

### `tantque ... fin`

`tantque` répète son bloc **tant que la condition est vraie**. La condition s'écrit comme celle de `si`, et le bloc se termine par `fin`.

```
V: i = 1
tantque i <= 5
  #i. " ".
  i + 1 -> i
fin
"\n".                      // 1 2 3 4 5
```

- La condition est testée **avant chaque tour** : si elle est fausse dès le départ, le bloc n'est jamais exécuté.
- Elle lit la **case de la variable**, où que soit le pointeur : on peut déplacer le pointeur dans le bloc sans que le test soit faussé.
- `sinon` n'existe pas dans un `tantque`.
- Les `tantque`, les `si` et les `[ ]` s'imbriquent librement, à condition de se fermer dans l'ordre.
- Attention aux boucles infinies : si la variable testée ne change jamais, le programme ne s'arrête pas.

Tableau de multiplication (3 lignes) :

```
V: i = 1
V: j = 0
V: p = 0
tantque i <= 3
  tantque j < 3
    j + 1 -> j
    i * j -> p
    #p. " ".
  fin
  "\n".
  i + 1 -> i
  j - 3 -> j
fin
```

Affiche `1 2 3`, `2 4 6`, `3 6 9`, une ligne par valeur de `i`.

### `[ ... ]`

C'est la boucle classique du Brainfuck : elle répète tant que **la case sous le pointeur** n'est pas 0. Pour compter, on utilise une variable qui descend jusqu'à 0, et on garde le pointeur dessus.

```
V: n = 5
[ #n. " ". - ]             // le pointeur est sur n : affiche 5 4 3 2 1
"\n".
```

Les calculs, les copies, les conditions et les affichages ne déplacent pas le pointeur. Il est donc toujours sur la bonne case quand la boucle teste.

`tantque` est plus pratique dès qu'on compare deux valeurs. `[ ]` reste utile pour le Brainfuck pur et pour tester « la case est-elle à 0 ? ».

---

## Textes

### Constantes de texte

```
C: chien = caniche
C: phrase = "un petit chat"
$chien. "\n".                      // caniche
$phrase. "\n".                     // un petit chat
```

Un seul mot s'écrit avec ou sans guillemets. **Plusieurs mots demandent des guillemets.** Attention : sans guillemets, si le mot est le nom d'une constante qui existe déjà, c'est la valeur de cette constante qui est prise.

### Variables de texte

`T20:` déclare un texte modifiable de **20 caractères maximum**. Vous choisissez le nombre.

```
T20: nom = "David"
T20: autre = ""
T: ville = Paris                   // sans nombre : juste la place du texte de départ (5)
$nom. " habite ". $ville. "\n".    // David habite Paris
"Bob" -> nom
nom -> autre
$autre. "\n".                      // Bob
```

| Écriture | Effet |
|---|---|
| `$nom.` | affiche le texte |
| `@nom` | lit une ligne au clavier et la range dans `nom` (sans point) |
| `"Bob" -> nom`, `chien -> nom` | met un texte dans `nom` |
| `nom -> autre` | copie un texte (`a -> b -> c` fonctionne aussi) |
| `prenom + " " + nom -> phrase` | colle des textes bout à bout |
| `si nom == "Bob"` | compare deux textes, avec `si` ou `tantque` |
| `P -> nom` | place le pointeur sur le premier caractère |
| `&nom -> a` | met dans `a` l'adresse du premier caractère |

- **Un texte trop long est coupé** à la place réservée. Si le texte est connu à la compilation, c'est une erreur.
- `nom` occupe une case de plus que sa taille, pour le 0 qui marque la fin du texte.
- **Une lettre accentuée prend 2 cases** : `"été"` en demande 5.
- Les comparaisons sont `==` `!=` `<` `>` `<=` `>=`. `<` et `>` suivent l'ordre alphabétique, mais les majuscules passent avant les minuscules et les accents après `z`.
- La variable s'écrit à gauche : `si nom == "Bob"`.
- Un texte et un nombre ne se mélangent pas : ni calcul, ni comparaison, ni pile.

### Lire et comparer

```
T20: nom = ""
T40: message = ""
"Votre nom ? ".
@nom
si nom == "David"
  "Bonjour chef !" -> message
sinon
  "Bonjour " + nom + " !" -> message
fin
$message. "\n".
```

### Parcourir un texte lettre par lettre

`&mot -> a` donne l'adresse du texte, puis `[a] -> c` lit chaque caractère. Ce programme passe un mot en majuscules et compte ses lettres :

```
T20: mot = "bonjour"
V16: a = 0
V: c = 0
V: n = 0
&mot -> a
[a] -> c
tantque c != 0
  si c >= 'a'
    c - 32 -> c
    c -> [a]
  fin
  n + 1 -> n
  a + 1 -> a
  [a] -> c
fin
$mot. " ". #n. "\n".               // BONJOUR 7
```

`&` fonctionne aussi avec les variables de nombres. Utilisez une `V16:` pour recevoir l'adresse.

---

## La pile

La pile est une réserve de valeurs où l'on **empile** et **dépile** : la dernière valeur posée est la première reprise. Elle est séparée de la bande, donc elle n'écrase jamais vos variables. Le mot `pile` est réservé.

| Écriture | Effet |
|---|---|
| `x -> pile` | empile la valeur de `x` |
| `5 -> pile` | empile un nombre (ou une constante) |
| `pile -> x` | dépile dans `x` (tronqué à la largeur de `x`) |
| `pile -> x -> y` | dépile dans `x`, puis copie dans `y` |

```
V: x = 0
5 -> pile
6 -> pile
pile -> x   #x. " ".     // 6
pile -> x   #x. "\n".    // 5
```

- La pile peut contenir un million de valeurs (une valeur par case de pile, jusqu'à 32 bits).
- Dépiler une pile vide arrête le programme avec `Erreur d'exécution : pile vide`.
- `a + b -> pile` n'existe pas : calculez dans une variable, puis `variable -> pile`.

### Récursion

Cette méthode sert pour les fonctions sans paramètres. Avec des [paramètres](#fonctions-avec-paramètres), la sauvegarde est automatique.

Les variables sont partagées entre les fonctions. Pour qu'une fonction puisse s'appeler elle-même, elle **sauvegarde sur la pile** ce dont elle a besoin avant l'appel, et le reprend après.

```
V32: n = 0
V32: r = 1
F: fact
  si n > 1
    n -> pile          // je garde mon n
    n - 1 -> n
    fact               // appel récursif
    pile -> n          // je retrouve mon n
    r * n -> r
  fin
:F
5 -> n   1 -> r   fact   #r. "\n".     // 120
```

Fibonacci, qui s'appelle deux fois :

```
V32: n = 0
V32: r = 0
V32: t = 0
F: fib
  si n < 2
    n -> r
  sinon
    n -> pile
    n - 1 -> n
    fib
    r -> pile
    pile -> t
    pile -> n
    t -> pile
    n - 2 -> n
    fib
    pile -> t
    r + t -> r
  fin
:F
10 -> n   fib   #r. "\n".              // 55
```

---

## Fonctions

Une fonction regroupe des instructions sous un nom, pour les réutiliser. Elle s'ouvre avec `F:` et se ferme avec `:F`. On l'appelle en écrivant son nom.

```
V: a = 7
V: r = 0
F: carre a * a -> r :F       // définition : rien ne s'exécute encore

carre                        // appel : r vaut 49
#r. "\n".                    // 49
a + 1 -> a
carre                        // r vaut 64
#r. "\n".                    // 64
```

Une définition peut aussi s'écrire sur plusieurs lignes :

```
F: affiche
  #a. " au carre = ". #r. "\n".
:F
```

Règles :

- **Une fonction voit toutes les variables déclarées avant elle** et peut les modifier. Dans l'exemple, `a` est l'« entrée » et `r` la « sortie ». On peut aussi lui donner des valeurs, avec des [paramètres](#fonctions-avec-paramètres).
- **Il n'y a pas de valeur de retour** : la fonction range son résultat dans une variable.
- **Une fonction doit être définie avant d'être appelée.** Une fonction peut en appeler une autre définie plus haut :

  ```
  F: tout
    carre
    affiche
  :F
  ```

- **Les variables et constantes se déclarent avant la fonction**, jamais dedans (`V:` et `C:` y sont refusés).
- **La récursion est possible** : une fonction peut s'appeler elle-même. Le plus simple est d'utiliser des [paramètres](#fonctions-avec-paramètres). Sans eux, il faut sauvegarder ses variables sur la [pile](#la-pile). Il faut une condition d'arrêt, sinon le programme plante.
- **On ne peut pas définir une fonction dans une autre fonction, ni à l'intérieur d'une boucle ou d'une condition.**
- Le corps d'une fonction peut contenir tout le langage : calculs, `si`, `tantque`, `[ ]`, affichages, lecture au clavier (`,` et `@`).
- **Le pointeur n'est pas protégé** : si une fonction déplace le pointeur, il reste déplacé après l'appel. À vous de le replacer avec `P -> nom` si besoin.
- Un nom de fonction est unique, comme celui d'une variable ou d'une constante, et il ne s'utilise pas comme un nombre.
- Chaque fonction devient une vraie fonction Rust dans le code généré : elle n'est pas recopiée à chaque appel.

Exemple avec une condition :

```
V: a = 4
V: r = 0
F: parite
  a % 2 -> r
  si r == 0 "pair\n". sinon "impair\n". fin
:F
parite                        // pair
a + 1 -> a
parite                        // impair
```

Exemple avec une boucle :

```
V: i = 1
V: s = 0
V: n = 5
F: somme_jusqua_n
  tantque i <= n
    s + i -> s
    i + 1 -> i
  fin
:F
somme_jusqua_n
#s. "\n".                     // 15
```

### Fonctions avec paramètres

Les paramètres se déclarent entre parenthèses, **collées au nom**. On appelle la fonction en donnant les valeurs dans le même ordre.

```
T20: nom = "David"
F: salue(T20: qui, fois)
  tantque fois > 0
    "Salut ". $qui. " ! ".
    fois - 1 -> fois
  fin
  "\n".
:F

salue("Bob", 2)                  // Salut Bob ! Salut Bob !
salue(nom, 1)                    // Salut David !
salue("M. " + nom, 1)            // Salut M. David !
```

| Déclaration | Le paramètre contient |
|---|---|
| `fois` ou `V: fois` | un nombre de 0 à 255 |
| `V16: n` | un nombre de 0 à 65535 |
| `V32: n` | un nombre de 0 à 4294967295 |
| `T20: qui` | un texte de 20 caractères maximum |

- **Valeurs acceptées** : un nombre, une constante, une variable, **un** calcul (`n - 1`, `a * b`), un texte ou des textes collés (`"M. " + nom`).
- **Un paramètre n'existe que dans sa fonction.** Deux fonctions peuvent donc avoir un paramètre du même nom. S'il porte le nom d'une variable du programme, il la cache pendant la fonction, sans la modifier.
- La fonction reçoit une **copie** : modifier `fois` ne change pas la variable donnée à l'appel.
- Pour rendre un résultat, la fonction l'écrit dans une variable du programme.
- `f()` et `f` sont équivalents pour une fonction sans paramètre.

**Récursion.** Quand une fonction s'appelle elle-même, chaque appel a ses propres paramètres : la pile n'est pas nécessaire.

```
V32: r = 0
F: fact(V32: n)
  si n > 1
    fact(n - 1)
    r * n -> r                   // n a gardé sa valeur
  sinon
    1 -> r
  fin
:F
fact(5) #r. "\n".                // 120
```

---

## Démarrer sans Linux

Avec l'option `--os`, le programme produit n'a besoin d'aucun système : il démarre directement sur la machine et écrit lui-même à l'écran. On le lance dans **QEMU**, une machine virtuelle, sans aucun risque pour l'ordinateur.

```bash
sudo apt install qemu-system-x86                 # une seule fois
./bfc --os examples/bonjour_os.bf -o bin/bonjour_os
qemu-system-x86_64 -kernel bin/bonjour_os        # ouvre une fenêtre : l'écran de la machine
```

Pour voir l'affichage dans le terminal au lieu d'une fenêtre, ajoutez `-nographic`. On quitte alors avec `Ctrl+A` puis `x`.

- Le langage est le même : variables, textes, fonctions, pile, récursion et calculs donnent les mêmes résultats que sous Linux.
- **Le clavier fonctionne** : `,`, `@` et `@nom` lisent ce que vous tapez, comme sous Linux. Le programme reçoit la ligne quand vous appuyez sur Entrée. Voir [Le clavier](#le-clavier).
- L'écran fait 80 colonnes sur 25 lignes et défile quand il est plein. Les accents français courants s'affichent ; un caractère absent de la carte graphique devient `?`.
- Afficher le caractère 12 efface l'écran : `12 -> c`, puis `P -> c .`
- À la fin du programme, la machine s'endort : fermez la fenêtre.
- Un programme fait avec `--os` ne se lance pas directement dans le terminal (`./bin/bonjour_os` plante).

### Le clavier

- Il est traduit pour un **AZERTY français** : `Maj`, `AltGr` (`@ # { [ |` ...), verrouillage des majuscules, `^` et `¨` suivis d'une voyelle, pavé numérique (toujours en chiffres).
- La touche Effacement corrige la ligne. Les flèches et les touches de fonction sont ignorées.
- `Ctrl+D` en début de ligne termine la saisie : `,` reçoit alors 0.
- Une ligne contient 1023 octets au maximum.
- Avec `-nographic`, on tape directement dans le terminal.
- Pendant l'attente d'une touche, le programme interroge le clavier sans arrêt : QEMU utilise alors un cœur du processeur à 100 %.

### Les vraies adresses de la machine : M[adr]

`[adr]` désigne une case de la **bande** de votre programme. `M[adr]` désigne une **vraie adresse** de la machine : la mémoire de l'écran, ou celle de certains matériels.

| Écriture | Effet |
|---|---|
| `M[adr] -> x` | lit la mémoire de la machine à l'adresse contenue dans `adr` |
| `x -> M[adr]` | écrit `x` à cette adresse |
| `65 -> M[adr]` | écrit un nombre de 0 à 255 (un octet) |
| `M[0xB8000] -> x`, `x -> M[ecran]` | adresse fixe : un nombre ou une constante |

- **Seulement avec `--os`** : sous Linux, un programme n'a pas le droit de toucher à ces adresses. Sans `--os`, c'est une erreur de compilation.
- La largeur de la variable donne le nombre d'octets : 1 pour `V:`, 2 pour `V16:`, 4 pour `V32:`.
- Utilisez une `V32:` pour contenir une adresse : `0xB8000` ne tient pas dans une `V16:`.
- Pour une adresse calculée, faites d'abord le calcul dans une variable : `e + 1 -> e`, puis `M[e]`.
- Les adresses vont jusqu'à 4 Go (`0xFFFFFFFF`).
- **Aucune protection** : le programme lui-même est rangé à partir de `0x100000` (1 Mo). Écrire au mauvais endroit peut l'abîmer et planter la machine virtuelle. Votre PC, lui, ne risque rien.

**L'écran** commence à `0xB8000`. Il fait 25 lignes de 80 caractères, et chaque caractère occupe **2 octets** : la lettre, puis sa couleur. Le caractère de la ligne `l` et de la colonne `c` (comptées à partir de 0) est donc à l'adresse `0xB8000 + l * 160 + c * 2`.

**La couleur** s'écrit bien en hexadécimal : premier chiffre pour le fond (0 à 7), deuxième pour la lettre (0 à F).

| Chiffre | Couleur | Chiffre | Couleur |
|---|---|---|---|
| 0 | noir | 8 | gris foncé |
| 1 | bleu | 9 | bleu clair |
| 2 | vert | A | vert clair |
| 3 | cyan | B | cyan clair |
| 4 | rouge | C | rouge clair |
| 5 | magenta | D | magenta clair |
| 6 | marron | E | jaune |
| 7 | gris clair | F | blanc |

`0x1E` donne donc une lettre jaune sur fond bleu. Exemple complet, avec une fonction qui remplit l'écran et une autre qui écrit un texte où l'on veut :

```
// Ecrire en couleur, directement dans la mémoire de l'écran (à compiler avec --os)
// Chaque caractère de l'écran occupe 2 octets : la lettre, puis sa couleur.
// Couleur = fond * 16 + lettre. Exemple : 0x1E = fond bleu (1), lettres jaunes (E)
C: ecran = 0xB8000
C: titre = 0x1E
C: normal = 0x1F
C: alerte = 0x4F

V: c = 0
V16: a = 0
V32: e = 0
V16: n = 0

// remplit tout l'écran avec une couleur
F: efface(couleur)
  ecran -> e
  0 -> n
  tantque n < 2000
    ' ' -> M[e]
    e + 1 -> e
    couleur -> M[e]
    e + 1 -> e
    n + 1 -> n
  fin
:F

// écrit un texte à une ligne et une colonne, dans une couleur
F: ecrit(ligne, colonne, couleur, T40: texte)
  ligne * 160 -> e
  e + colonne -> e
  e + colonne -> e
  e + ecran -> e
  &texte -> a
  [a] -> c
  tantque c != 0
    c -> M[e]
    e + 1 -> e
    couleur -> M[e]
    e + 1 -> e
    a + 1 -> a
    [a] -> c
  fin
:F

efface(normal)
ecrit(5, 25, titre, "*** BRAINFUCK 2.0 ***")
ecrit(9, 20, normal, "J'ecris moi-meme dans l'ecran !")
ecrit(13, 30, alerte, " Sans Linux ")
```

Les lettres accentuées ne fonctionnent pas avec cette méthode : l'écran utilise un autre code que vos textes. L'affichage ordinaire (`"é".`) fait la traduction, pas `M[adr]`.

### Un mini-système

```
T40: cmd = ""
T20: nom = ""
V: fini = 0
V32: n = 0
"=== Mini-systeme en Brainfuck 2.0 ===\n".
"Tapez aide pour la liste des commandes.\n".
tantque fini == 0
  "> ".
  @cmd
  si cmd == "aide"
    "aide, nom, compter, stop\n".
  sinonsi cmd == "nom"
    "Votre nom ? ".
    @nom
    "Bonjour ". $nom. " !\n".
  sinonsi cmd == "compter"
    1 -> n
    tantque n <= 10
      #n. " ".
      n + 1 -> n
    fin
    "\n".
  sinonsi cmd == "stop"
    1 -> fini
  sinon
    "Commande inconnue : ". $cmd. "\n".
  fin
fin
"Au revoir !\n".
```

### Un mini-Forth : programmer dans la machine

`examples/forth.bf` est un interpréteur façon Forth, écrit entièrement en Brainfuck 2.0. Il exécute tout de suite ce que l'on tape, sous Linux comme sans Linux.

```bash
./bfc --os examples/forth.bf -o bin/forth_os && qemu-system-x86_64 -kernel bin/forth_os
```

On tape les nombres d'abord, l'opération ensuite, avec un espace entre chaque mot :

```
> 5 3 + .
8
> 10 2 * 4 - .
16
> 12 dup * .
144
```

| Mot | Effet |
|---|---|
| `12`, `-5` | pose un nombre sur la pile |
| `+` `-` `*` `/` `mod` | prend les deux nombres du dessus et pose le résultat |
| `.` | enlève le nombre du dessus et l'affiche |
| `.s` | montre toute la pile sans la modifier |
| `dup` | copie le nombre du dessus |
| `drop` | jette le nombre du dessus |
| `swap` | échange les deux nombres du dessus |
| `over` | copie le deuxième nombre |
| `vide` | vide la pile |
| `efface` | efface l'écran (avec `--os`) |
| `aide`, `stop` | liste des mots, quitter |

Les nombres vont de -2147483647 à 2147483647, et la pile en contient 200. Une erreur abandonne la ligne et vide la pile.

Ce qui se passe au démarrage : QEMU place le programme en mémoire à l'adresse 1 Mo, le code de démarrage passe le processeur en mode 64 bits, puis le programme écrit les caractères dans la mémoire de l'écran, à l'adresse `0xB8000`.

---

## Mots réservés

| Mot | Usage |
|---|---|
| `C` | déclarer une constante (`C: nom = valeur`) |
| `V`, `V8`, `V16`, `V32` | déclarer une variable de 1, 1, 2 ou 4 cases (`V16: nom = valeur`) |
| `P` | placer le pointeur (`P -> ...`) |
| `T` | déclarer une variable de texte (`T20: nom = "texte"`) |
| `F` | définir une fonction (`F: nom ... :F`) |
| `si`, `sinonsi`, `sinon`, `tantque`, `fin` | conditions et boucles |
| `pile` | la pile (`x -> pile`, `pile -> x`) |

`M` n'est pas réservé, mais `M[` désigne toujours la mémoire de la machine.

Ils ne peuvent pas servir de noms de constantes ou de variables.

---

## Exemples complets

### Somme de 1 à 5

```
V: i = 5
V: somme = 0
P -> i
[ somme + i -> somme
  i - 1 -> i ]
#somme. "\n".              // 15
```

### Factorielle de 5

```
V: n = 5
V: r = 1
P -> n
[ r * n -> r
  n - 1 -> n ]
#r. "\n".                  // 120
```

La factorielle de 6 donnerait 720, qui dépasse 255 : avec `V:` le résultat serait coupé à 208. Pour de plus grandes valeurs, déclarez `r` en `V16:` (jusqu'à 8!) ou en `V32:` (jusqu'à 12!).

### Fizz sur les multiples de 3

```
V: k = 15
V: i = 0
V: r = 0
P -> k
[ i + 1 -> i
  i % 3 -> r
  si r == 0 "Fizz". sinon #i. fin
  "\n".
  k - 1 -> k ]
```

Affiche `1`, `2`, `Fizz`, `4`, `5`, `Fizz`... un par ligne.

### Lire un prénom

```
"Quel est ton prenom ? ".
@
"Bonjour ". $ "\n".
```

### Comparer avec une constante

```
C: max = 100
V: x = 70
V: y = 50
V: s = 0
x + y -> s
si s > max "grand\n". sinon "petit\n". fin       // grand
```

### Une multiplication en Brainfuck pur

```
++++++++[>++++++++<-]>+.    // 8*8+1 = 65 : affiche A
```

---

## Optimisations

Le compilateur réduit le programme avant de produire le Rust :

- **Fusion** : `+++++` devient un seul « ajouter 5 », `>>>` un seul déplacement.
- **Remise à zéro** : `[-]` et `[+]` deviennent une affectation directe à 0.
- **Recherche de zéro** : `[>]` et `[<]` deviennent une boucle de recherche.
- **Multiplications et copies** : une boucle comme `[->+<]` ou `[->++<]` devient une opération unique, sans boucle.
- **Copie et calculs de variables** : `a -> b` et `a + b -> t` donnent une seule ligne de Rust.

Pour voir l'effet : `./bfc programme.bf --stats --emit-rs`.

---

## Messages d'erreur

Les erreurs indiquent la ligne du problème.

| Message | Cause |
|---|---|
| `']' sans '['` | un crochet fermant n'a pas de crochet ouvrant |
| `N '[' non fermé(s) (le dernier à la ligne L)` | il manque des `]` |
| `le 'si' de la ligne L n'est jamais fermé (il manque 'fin')` | un `si` sans `fin` |
| `'sinon' sans 'si'` | `sinon` en dehors d'un `si` |
| `'sinonsi' sans 'si'` | `sinonsi` en dehors d'un `si` |
| `'sinonsi' après le 'sinon' ...` | `sinon` doit être le dernier cas |
| `deuxième 'sinon' pour le 'si' de la ligne L` | deux `sinon` pour un même `si` |
| `le 'tantque' de la ligne L n'est jamais fermé (il manque 'fin')` | un `tantque` sans `fin` |
| `'sinon' dans le 'tantque' de la ligne L` | `sinon` n'existe que pour `si` |
| `'fin' sans 'si' ni 'tantque'` | `fin` sans bloc ouvert |
| `':F' sans 'F:' (aucune fonction n'est ouverte)` | `:F` sans définition ouverte |
| `la fonction 'x' n'est jamais fermée (il manque ':F')` | `F:` sans `:F` |
| `une fonction ne peut pas en contenir une autre` | `F:` à l'intérieur d'une fonction |
| `une fonction se définit en dehors de toute boucle ou condition` | `F:` à l'intérieur d'un `[ ]`, d'un `si` ou d'un `tantque` |
| `'V:' n'est pas permis dans la fonction 'x'` | `V:` ou `C:` dans une fonction |
| `'pile' n'est pas permis ici` | `a + b -> pile` : calculez d'abord dans une variable |
| `'pile' termine la chaîne de flèches` | une flèche après `-> pile` |
| `Erreur d'exécution : pile vide` / `pile pleine` | dépiler sans rien dedans / plus d'un million de valeurs |
| `':F' alors que le 'si' de la ligne L n'est pas fermé` | un bloc ouvert dans la fonction n'est pas fermé |
| `'x' est une fonction : elle s'appelle par son nom, elle n'a pas de valeur` | fonction utilisée comme un nombre |
| `'x' est déjà défini (ligne L)` | nom utilisé deux fois |
| `'x' est un nom réservé` | nom interdit (`C`, `V`, `V8`, `V16`, `V32`, `P`, `T`, `F`, `si`, `sinon`, `sinonsi`, `tantque`, `fin`, `pile`) |
| `constante inconnue : 'x'` | nom utilisé sans avoir été défini |
| `'x' est une variable : utilisez 'P -> x' pour vous placer dessus` | variable utilisée comme un nombre |
| `'x' est une variable : écrivez '#x.' pour afficher sa valeur` | `#x` sans le point final |
| `variable inconnue : 'x' (déclarez-la avec V: x = 0)` | destination d'une copie ou d'un calcul non déclarée |
| `'x' est une constante : on ne peut écrire que dans une variable` | destination qui est une constante |
| `'->' attendu : écrivez par exemple 'a + b -> total'` | calcul sans flèche |
| `comparaison attendue après la variable : ==, !=, <, >, <= ou >=` | condition incomplète |
| `division par zéro` | `/ 0` ou `% 0` connu à la compilation |
| `le diviseur doit être compris entre 1 et 4294967295` | diviseur hors limites |
| `la valeur comparée doit être comprise entre 0 et 4294967295` | nombre trop grand dans une condition |
| `'V64:' n'existe pas : les largeurs possibles sont V8:, V16: et V32:` | largeur inconnue |
| `la fonction 'f' attend des valeurs : f(n, s)` | `f` appelée sans parenthèses |
| `il manque 1 valeur(s) à la fonction 'f'` / `trop de valeurs pour la fonction 'f'` | mauvais nombre de valeurs |
| `le paramètre 'n' attend un nombre, pas un texte` / `attend un texte` | valeurs dans le mauvais ordre |
| `300 est trop grand pour le paramètre 'n'` | déclarez le paramètre avec `V16:` ou `V32:` |
| `fonction inconnue : 'f'` | faute de frappe, ou fonction définie après l'appel |
| `variable inconnue : 'n' (un paramètre n'existe que dans sa fonction)` | paramètre utilisé en dehors de sa fonction |
| `M[adresse] touche à la vraie mémoire de la machine : compilez avec --os` | `M[...]` sans l'option `--os` |
| `adresse attendue : une variable, une constante ou un nombre...` | `M[]` ou `M[e + 1]` |
| `300 ne tient pas dans une case (0 à 255)` | `300 -> M[adr]` |
| `adresse attendue entre crochets, par exemple [adr]` | `x -> [` incomplet ou `x -> [zz + 1]` |
| `copier de mémoire à mémoire n'est pas possible directement` | `[a] -> [b]` : passez par une variable |
| `une écriture en mémoire termine la chaîne de flèches` | une flèche après `x -> [adr]` |
| `variable inconnue : 'zz'` | `[zz] -> x` avec `zz` non déclarée |
| `un calcul s'écrit avec une seule flèche : 'a + b -> total'` | `a + b -> c -> d` (utilisez ensuite `c -> d` sur une autre ligne) |
| `un calcul commence par une variable` | `5 - a -> t` |
| `'x' est un texte : il faut un nombre ici` | un texte dans un calcul ou une variable de nombre |
| `'x' est une variable de texte : on ne peut y mettre qu'un texte` | `5 -> nom` |
| `texte trop long pour 'x'` | le texte ne tient pas dans la place réservée |
| `un texte de plusieurs mots s'écrit entre guillemets` | `C: x = petit chat` |
| `indiquez combien de caractères réserver` | `T: nom = ""` : écrivez `T20: nom = ""` |
| `nom inconnu : 'x' (pour un texte, mettez des guillemets...)` | `Bob -> nom` au lieu de `"Bob" -> nom` |
| `chaîne non fermée (il manque le guillemet final)` | guillemet oublié |
| `caractère non fermé (il manque l'apostrophe finale)` | apostrophe oubliée |
| `séquence d'échappement inconnue : \x` | un `\` suivi d'un caractère inconnu |
| `répétition trop grande (N > 1000000)` | nombre de répétitions excessif |

---

## Pièges à éviter

- **`10=.` écrase la case courante.** Pour un retour à la ligne sans toucher à la mémoire, écrivez `"\n".`
- **Le point final d'un texte est obligatoire** : `"Bonjour"` sans `.` n'affiche rien.
- **`#.` n'est plus un point simple** : `#.` affiche en chiffres la case courante, `.` affiche un caractère.
- **Une variable de texte occupe beaucoup de cases** : `T100:` en prend 101. Si vous rangez aussi un tableau à une adresse fixe (`100 -> a`), vérifiez qu'il est plus loin que vos variables.
- **Les variables sont des cases voisines.** `$` affiche jusqu'à la première case à 0 : si deux variables se suivent, elles seront lues comme un même texte. Placez une variable à 0 pour marquer la fin.
- **Les déplacements `<` et `>` peuvent quitter une variable.** Revenez avec `P -> nom`.
- **Une case ne dépasse pas 255, une variable `V16:` ne dépasse pas 65 535**, etc. Les résultats sont coupés à la largeur de la destination, sans erreur : `V: x = 200` puis `x + 100 -> x` donne 44.
- **L'accès par adresse n'est pas protégé** : `x -> [0]` écrase la première variable. Rangez les tableaux loin des variables.
- **Une variable de plusieurs cases en occupe plusieurs.** `V16: a = 258` utilise deux cases consécutives : ne placez pas le pointeur dessus pour y écrire un seul octet par hasard.
- **Les commentaires libres sont risqués** : un mot comme `si`, `fin`, `tantque`, le nom d'une variable ou celui d'une fonction est interprété. Utilisez `//`.
- **Une faute de frappe dans un nom de fonction n'est pas signalée** : un mot inconnu est traité comme un commentaire, donc `carré` (avec accent) au lieu de `carre` ne fait simplement rien.
- **Boucle infinie** : `tantque a < 10` ne s'arrête jamais si `a` n'augmente pas. Vérifiez que la variable testée change dans le bloc.

---

## Organisation du projet

```
bfc-rs/
├── Cargo.toml
├── src/main.rs        le compilateur (lexer → vérification → IR → optimisation → Rust)
├── examples/          programmes de test (.bf)
├── bin/               exécutables compilés (ignorés par git)
├── build.sh           compile le projet et lance les tests
├── tests.sh           compare le Rust généré par ./bfc et par ./bfc_avant
└── README.md
```

Les étapes du compilateur :

1. **lex** : découpe le texte en jetons (nombres, noms, textes, instructions) avec leur numéro de ligne.
2. **check_brackets** : vérifie les `[ ]`, les `si / sinonsi / sinon / fin`, les `tantque / fin` et les `F: / :F`.
3. **lower** : transforme les jetons en un texte interne simplifié.
4. **compile_to_ir** : produit une liste d'opérations (l'IR) en fusionnant ce qui peut l'être.
5. **optimize_loops** : remplace les boucles simples par des opérations directes.
6. **gen_rust** : écrit le programme Rust (une fonction Rust par fonction du langage), puis `rustc -O` produit l'exécutable.

**Test de non-régression** : avant chaque modification, `cp bfc bfc_avant`. Ensuite `./build.sh` compare le Rust produit par les deux versions sur tous les exemples : `OK` si identique, `DIFF` sinon.

---

## Feuille de route

Fait : instructions classiques, répétitions, affectation, texte, nombres, calculs à la compilation, constantes, variables, copie, calculs à l'exécution, conditions, boucle `tantque`, fonctions avec paramètres, nombres de 8, 16 et 32 bits, accès mémoire par adresse (tableaux), pile et récursion, opérations sur les bits, constantes et variables de texte, démarrage, affichage et clavier AZERTY sans Linux (`--os`), accès aux vraies adresses de la machine (`M[adr]`).

À venir :

- valeur de retour des fonctions
- avec `--os` : ports du matériel (horloge, son) et interruptions
