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

paso "1. API en Rust: 36 tests (criptografía, ledger, TANGLE, reintentos, HTTP)"
(cd api && cargo test -q 2>&1 | grep -E "test result|FAILED|panicked" | head -1)

paso "2. Servidor de mensajes: 9 tests con cobertura"
(cd comm && npm test 2>&1 | grep -E "^# (tests|pass|fail)|all files")

paso "3. SDK del seed: el mismo vector cruzado que Rust (viem firma igual byte por byte)"
(cd seed && npm test 2>&1 | grep -E "^(ok|not ok)|^# (pass|fail)")

echo
echo "El resto (TiKV real, Flutter, APK y la prueba de punta a punta) corre en el CI de GitHub."
