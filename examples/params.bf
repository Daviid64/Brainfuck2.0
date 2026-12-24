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
