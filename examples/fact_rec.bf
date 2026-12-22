V32: n = 0
V32: r = 1
F: fact
  si n > 1
    n -> pile
    n - 1 -> n
    fact
    pile -> n
    r * n -> r
  fin
:F
5 -> n 1 -> r fact #r. "\n".
10 -> n 1 -> r  fact  #r. "\n".
12 -> n 1 -> r  fact  #r. "\n".
