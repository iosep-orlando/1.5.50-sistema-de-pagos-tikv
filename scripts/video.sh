#!/usr/bin/env bash
# Demo de la API para el video: cada paso espera un Enter, así no hay que copiar comandos.
#   bash scripts/video.sh                     # contra la EC2
#   bash scripts/video.sh http://localhost    # contra el docker compose local
set -uo pipefail

BASE="${1:-http://35.170.201.31}"
RPC="$BASE/rpc"
CUENTA0=0xf39Fd6e51aad88F6F4ce6aB8827279cffFb92266

# Una transacción real firmada por otra cuenta (el vector fijo de los tests de Rust y TS):
# 250 unidades a 0x0909…09. La segunda es la misma con un solo byte cambiado: 250 → 255.
RAW_OK=0xf8de820539941a642f0e3c3af545e7acbd38b07251b3990914f194090909090909090909090909090909090909090981faa00000000000000000000000000000000000000000000000000000000000000000f842a00101010101010101010101010101010101010101010101010101010101010101a0020202020202020202020202020202020202020202020202020202020202020286018bcfe568001ca0fcaea36e014e497b7a6ac7971474b1bb064ecf20b87b5a5218f6faff2c11ee0aa0738efc7c484ca6de5f250e62c285f7dbdb68a7679043233f103ae59a69b256d7
RAW_TRUCHA=${RAW_OK/81fa/81ff}

paso() {
  echo
  printf '\033[1;34m▶ %s\033[0m\n' "$1"
  read -r -p "  (Enter para ejecutar) " _
}

rpc() {
  local shown="$2"
  [ ${#shown} -gt 90 ] && shown="${shown:0:60}…${shown: -20}"
  printf '\033[2m  %s %s\033[0m\n' "$1" "$shown"
  curl -s "$RPC" -H 'content-type: application/json' \
    -d "{\"jsonrpc\":\"2.0\",\"id\":1,\"method\":\"$1\",\"params\":$2}" |
    python3 -c 'import json,sys; print(json.dumps(json.load(sys.stdin), indent=2, ensure_ascii=False))'
}

echo "Trama · API JSON-RPC en $RPC"

paso "1. Estadísticas del TANGLE (todo sale de TiKV)"
rpc payment_getTangleStats '[]'

paso "2. La cuenta 0: saldo y nonce (el nonce es el hash de su última transacción confirmada)"
rpc payment_getAccount "[\"$CUENTA0\"]"

paso "3. Los tips del TANGLE y los dos padres que la API sugiere para la próxima transacción"
rpc payment_getTips '[{"limit":4}]'

paso "4. Una transacción bien firmada: la firma pasa (y la rechaza por otra razón: esa cuenta no tiene saldo)"
rpc eth_sendRawTransaction "[\"$RAW_OK\"]"

paso "5. La MISMA transacción con un byte cambiado (250 → 255): la firma ya no es de quien dice ser"
rpc eth_sendRawTransaction "[\"$RAW_TRUCHA\"]"

echo
echo "Fin de la demo."
