// ─────────────────────────────────────────────────────────────
//  Mini-interpréteur façon Forth, écrit en Brainfuck 2.0
//  On tape les nombres d'abord, l'opération ensuite :  5 3 + .
//  Fonctionne sous Linux, et sans Linux avec --os
// ─────────────────────────────────────────────────────────────

// La pile de l'interpréteur : un tableau de nombres de 4 cases chacun
C: pile_debut = 2000
C: pile_max = 200
V16: hauteur = 0          // combien de nombres sont sur la pile
V16: s = 0                // adresse calculée dans la pile

T200: ligne = ""          // ce que l'utilisateur a tapé
T20: mot = ""             // le mot en cours
V16: lu = 0               // adresse du prochain caractère à lire dans ligne
V16: m = 0                // adresse d'un caractère dans mot
V: taille = 0             // nombre de lettres du mot
V: c = 0                  // un caractère

V32: n = 0                // le nombre lu dans le mot
V32: a = 0                // les deux opérandes d'un calcul
V32: b = 0
V: est_nombre = 0
V: negatif = 0
V: erreur = 0             // 1 : on abandonne le reste de la ligne
V: affiche = 0            // 1 : la ligne a affiché quelque chose
V: continuer = 1
V16: i = 0

// signale une erreur (en passant à la ligne si besoin)
F: souci
  si affiche == 1  "\n". fin
  1 -> erreur
:F

// ── La pile ──

F: empile(V32: valeur)
  si hauteur >= pile_max
    souci
    "Pile pleine\n".
  sinon
    hauteur * 4 -> s
    s + pile_debut -> s
    valeur -> [s]
    hauteur + 1 -> hauteur
  fin
:F

// enlève le dessus de la pile et le met dans b
F: depile
  hauteur - 1 -> hauteur
  hauteur * 4 -> s
  s + pile_debut -> s
  [s] -> b
:F

// vérifie qu'il y a assez de nombres sur la pile
F: besoin(V: combien)
  si hauteur < combien
    souci
    "Pas assez de nombres sur la pile pour ". $mot. "\n".
  fin
:F

// prend les deux nombres du dessus : a puis b
F: deux_nombres
  besoin(2)
  si erreur == 0
    depile  b -> n
    depile  b -> a
    n -> b
  fin
:F

// ── Les nombres ──

// Au-delà de 2147483647, un nombre représente un négatif
F: ecrit_nombre(V32: valeur)
  si valeur > 2147483647
    "-".
    0 -> n
    n - valeur -> valeur
  fin
  #valeur. " ".
  1 -> affiche
:F

// a / b -> a et reste -> n, en respectant les signes
F: divise
  0 -> negatif
  0 -> n
  si a > 2147483647
    n - a -> a
    1 -> negatif
  fin
  si b > 2147483647
    n - b -> b
    negatif ^ 2 -> negatif
  fin
  a % b -> n
  a / b -> a
  0 -> b
  si negatif == 1  b - a -> a  b - n -> n fin       // seul a est négatif
  si negatif == 2  b - a -> a fin                    // seul b est négatif
  si negatif == 3  b - n -> n fin                    // les deux
:F

// mot est-il un nombre ? si oui, sa valeur va dans n
F: lit_nombre
  0 -> n
  0 -> negatif
  1 -> est_nombre
  &mot -> m
  [m] -> c
  si c == '-'
    1 -> negatif
    m + 1 -> m
    [m] -> c
  fin
  si c == 0  0 -> est_nombre fin                     // un '-' tout seul est une soustraction
  tantque c != 0
    si c < '0'
      0 -> est_nombre
    sinonsi c > '9'
      0 -> est_nombre
    fin
    si est_nombre == 1
      si n > 214748364
        souci
        "Nombre trop grand : ". $mot. "\n".
        0 -> n
      fin
      n * 10 -> n
      c - '0' -> c
      n + c -> n
      si n > 2147483647
        souci
        "Nombre trop grand : ". $mot. "\n".
        0 -> n
      fin
    fin
    m + 1 -> m
    [m] -> c
    si est_nombre == 0  0 -> c fin
    si erreur == 1  0 -> c fin
  fin
  si negatif == 1
    0 -> a
    a - n -> n
  fin
:F

// ── Découpage de la ligne ──

// met le mot suivant dans mot (en minuscules) ; taille = 0 s'il n'y en a plus
F: mot_suivant
  0 -> taille
  &mot -> m
  [lu] -> c
  tantque c == ' '
    lu + 1 -> lu
    [lu] -> c
  fin
  tantque c != 0
    si c == ' '
      0 -> c
    sinon
      si c >= 'A'
        si c <= 'Z'  c + 32 -> c fin
      fin
      si taille < 20
        c -> [m]
        m + 1 -> m
        taille + 1 -> taille
      fin
      lu + 1 -> lu
      [lu] -> c
    fin
  fin
  0 -> [m]
:F

// ── Les commandes ──

F: aide
  "Calculs   : + - * / mod          exemple : 5 3 + .\n".
  "Affichage : .  (enleve et affiche)   .s  (montre toute la pile)\n".
  "Pile      : dup (copie)  drop (jette)  swap (echange)  over (copie le 2e)\n".
  "Autres    : vide (vide la pile)  efface (ecran)  aide  stop\n".
  2 -> affiche
:F

F: montre_pile
  "<". #hauteur. "> ".
  0 -> i
  pile_debut -> s
  tantque i < hauteur
    [s] -> b
    ecrit_nombre(b)
    s + 4 -> s
    i + 1 -> i
  fin
  1 -> affiche
:F

F: execute
  si mot == "+"
    deux_nombres
    si erreur == 0  a + b -> a  empile(a) fin
  sinonsi mot == "-"
    deux_nombres
    si erreur == 0  a - b -> a  empile(a) fin
  sinonsi mot == "*"
    deux_nombres
    si erreur == 0  a * b -> a  empile(a) fin
  sinonsi mot == "/"
    deux_nombres
    si erreur == 0
      si b == 0
        souci
        "Division par zero\n".
      sinon
        divise  empile(a)
      fin
    fin
  sinonsi mot == "mod"
    deux_nombres
    si erreur == 0
      si b == 0
        souci
        "Division par zero\n".
      sinon
        divise  empile(n)
      fin
    fin
  sinonsi mot == "."
    besoin(1)
    si erreur == 0  depile  ecrit_nombre(b) fin
  sinonsi mot == ".s"
    montre_pile
  sinonsi mot == "dup"
    besoin(1)
    si erreur == 0  depile  empile(b)  empile(b) fin
  sinonsi mot == "drop"
    besoin(1)
    si erreur == 0  depile fin
  sinonsi mot == "swap"
    deux_nombres
    si erreur == 0  empile(b)  empile(a) fin
  sinonsi mot == "over"
    deux_nombres
    si erreur == 0  empile(a)  empile(b)  empile(a) fin
  sinonsi mot == "vide"
    0 -> hauteur
  sinonsi mot == "aide"
    aide
  sinonsi mot == "efface"
    12 -> c
    P -> c .                    // le caractère 12 efface l'écran
    2 -> affiche
  sinonsi mot == "stop"
    0 -> continuer
  sinon
    lit_nombre
    si est_nombre == 0
      souci
      "Mot inconnu : ". $mot. "   (tapez aide)\n".
    sinonsi erreur == 0
      empile(n)
    fin
  fin
:F

F: interprete
  &ligne -> lu
  0 -> erreur
  0 -> affiche
  mot_suivant
  tantque taille > 0
    execute
    si erreur == 1
      0 -> hauteur              // comme en Forth : une erreur vide la pile
      0 -> taille
    sinonsi continuer == 0
      0 -> taille
    sinon
      mot_suivant
    fin
  fin
  // 0 : rien d'affiché   1 : il faut passer à la ligne   2 : la ligne est déjà finie
  si erreur == 0
    si affiche == 0
      si continuer == 1 "ok\n". fin
    sinonsi affiche == 1
      "\n".
    fin
  fin
:F

// ── Programme principal ──

"=== Mini-Forth en Brainfuck 2.0 ===\n".
"Tapez aide pour la liste des mots, stop pour quitter.\n".
tantque continuer == 1
  "> ".
  @ligne
  interprete
fin
"Au revoir !\n".
