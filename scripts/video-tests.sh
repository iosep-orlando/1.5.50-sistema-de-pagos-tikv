#!/usr/bin/env bash
# Tests para mostrar en el video, de a un Enter. Correlo una vez ANTES de grabar:
# la primera compilación de Rust tarda varios minutos y después queda en caché.
set -uo pipefail
cd "$(dirname "$0")/.."

paso() {
  echo
  printf '\033[1;34m▶ %s\033[0m\n' "$1"
  read -r -p "  (Enter para ejecutar) " _
}

# Muestra solo las líneas que importan; si no aparece ninguna (un error, otra versión
# de Node que escribe distinto), muestra el final completo para ver qué pasó.
resumen() {
  local salida
  salida=$(cat)
  if grep -qE "$1" <<<"$salida"; then
    grep -E "$1" <<<"$salida" | head -"$2"
  else
    tail -20 <<<"$salida"
  fi
}

paso "1. API en Rust: 36 tests (criptografía, ledger, TANGLE, reintentos, HTTP)"
(cd api && cargo test -q 2>&1 | resumen "test result|FAILED|panicked|error" 1)

paso "2. Servidor de mensajes: 9 tests con cobertura"
(cd comm && npm test 2>&1 | resumen "(tests|pass|fail) +[0-9]|all files" 4)

paso "3. SDK del seed: el mismo vector cruzado que Rust (viem firma igual byte por byte)"
(cd seed && npm test 2>&1 | resumen "^(ok|not ok) |^ *[✔✖] |(pass|fail) +[0-9]" 8)

echo
echo "El resto (TiKV real, Flutter, APK y la prueba de punta a punta) corre en el CI de GitHub."
