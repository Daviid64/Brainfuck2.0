V:age=25
V:note=12
#age. "\n".            // 25
#note. "\n".           // 12
P -> age 30=
#age. "\n".            // 30
P -> age 5+
#age. "\n".            // 35
P -> note
#. "\n".               // 12 (case courante)
