V:age=25
V:copie=0
age -> copie
#age. " ". #copie. "\n".       // 25 25
P -> age 5+                    // age = 30
#age. " ". #copie. "\n".       // 30 25 (copie n'a pas changé)
age -> copie
#copie. "\n".                  // 30
