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
F: ecrit(ligne, colonne, couleur, T60: texte)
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
ecrit(9, 20, normal, "Je peux interagir avec la VM")
ecrit(13, 20, alerte, " Ce Langage fonctionne sans Linux !! ")
ecrit(18, 35, 0x05, "David")
