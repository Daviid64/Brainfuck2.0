C: chien = caniche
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
"Mon chien est un ". $chien. "\n".
