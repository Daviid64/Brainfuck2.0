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
  sinon
    si cmd == "nom"
      "Votre nom ? ".
      @nom
      "Bonjour ". $nom. " !\n".
    sinon
      si cmd == "compter"
        1 -> n
        tantque n <= 10
          #n. " ".
          n + 1 -> n
        fin
        "\n".
      sinon
        si cmd == "stop"
          1 -> fini
        sinon
          "Commande inconnue : ". $cmd. "\n".
        fin
      fin
    fin
  fin
fin
"Au revoir !\n".
