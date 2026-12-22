V:k=15
V:i=0
V:r=0
P -> k
[ i + 1 -> i
  i % 3 -> r
  si r == 0 "Fizz". sinon #i. fin
  "\n".
  k - 1 -> k ]
