# rispriveros — provenance

Copia de trabajo de Risp (gestor ISP) dentro del repo RiverOs, para portarlo
al kernel RiverOS / RB750Gr3 (mipsel, 16 MB flash NOR, 256 MB RAM).

- origen: https://github.com/avisonofgod/risp (rama `main`, **no se toca**)
- commit origen: `a1b64b067b3b22dad141661b532d42c67b62d5d9` (2026-12-15)
- copia inicial: 2026-12-26, arbol completo sin `.git` (rsync -a --exclude=.git)
- estado: copia literal; a partir de aqui los cambios de port van SOLO en esta carpeta

## Reglas del port

1. `avisonofgod/risp` es solo lectura: nunca commit ni push alli.
2. Todo ajuste (rutas, binarios del sistema, features, cross-compile) se hace aqui.
3. El binario objetivo corre en RiverOS (musl, mipsel 24kc, kernel 6.12.94).
