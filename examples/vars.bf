C:base=65
V:a=72
V:b=105
V:c=10          // retour à la ligne, juste après "Hi"
V:zero=0         // zéro : marque la fin de la chaîne pour $
V:d=(base+1)    // une variable peut utiliser une constante

P -> a $        // affiche : Hi + retour à la ligne

P -> b 33=      // modifie la variable b
P -> a $        // affiche : H! + retour à la ligne

P -> d .  10=.  // affiche : B
