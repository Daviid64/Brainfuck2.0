// Ecrire en couleur, directement dans la mémoire de l'écran (à compiler avec --os)
// Chaque caractère de l'écran occupe 2 octets : la lettre, puis sa couleur.
// Couleur = fond * 16 + lettre. Exemple : 0x1E = fond bleu (1), lettres jaunes (E)
C: ecran = 0xB8000
C: titre = 0x1E
C: normal = 0x2F
C: alerte = 0x4F

T40: texte = ""
V: ligne = 0
V: colonne = 0
V: couleur = 0
V: c = 0
V16: a = 0
V32: e = 0
V16: n = 0

// remplit tout l'écran avec la couleur choisie
F: efface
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

// écrit texte à la ligne et à la colonne choisies
F: ecrit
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

normal -> couleur  efface
titre -> couleur   5 -> ligne   25 -> colonne
"*** BRAINFUCK 2.0 ***" -> texte  ecrit
normal -> couleur  9 -> ligne   20 -> colonne
"J'ecris moi-meme dans l'ecran !" -> texte  ecrit
alerte -> couleur  13 -> ligne  30 -> colonne
" Sans Linux " -> texte  ecrit
