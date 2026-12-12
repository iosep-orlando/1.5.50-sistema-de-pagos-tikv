#!/usr/bin/env bash
# Instala y levanta Trama en una EC2 nueva (Ubuntu 24.04, 4 GB de RAM).
# Se corre UNA vez, dentro de la EC2:
#
#   curl -fsSL https://raw.githubusercontent.com/iosep-orlando/1.5.50-sistema-de-pagos-tikv/main/deploy/ec2-setup.sh | bash
#
# Tarda ~15 min la primera vez (compila Rust, Next.js y Flutter). No pide ni guarda claves.
set -euo pipefail

REPO="${REPO:-https://github.com/iosep-orlando/1.5.50-sistema-de-pagos-tikv.git}"
DIR="$HOME/trama"

echo "==> 1/5 Docker"
if ! command -v docker >/dev/null; then
  sudo apt-get update -qq
  sudo apt-get install -y -qq docker.io docker-compose-v2 git
  sudo usermod -aG docker "$USER"
fi

echo "==> 2/5 Swap de 2 GB (compilar Rust con TiKV en 4 GB necesita aire)"
if ! swapon --show | grep -q /swapfile; then
  sudo fallocate -l 2G /swapfile && sudo chmod 600 /swapfile
  sudo mkswap /swapfile >/dev/null && sudo swapon /swapfile
  echo '/swapfile none swap sw 0 0' | sudo tee -a /etc/fstab >/dev/null
fi

echo "==> 3/5 Código"
if [ -d "$DIR/.git" ]; then git -C "$DIR" pull --ff-only; else git clone -q "$REPO" "$DIR"; fi
cd "$DIR"

echo "==> 4/5 Compilar y levantar (pd, tikv, api, app)"
sudo docker compose -f docker-compose.prod.yml up -d --build --wait

echo "==> 5/5 Seed (10 cuentas, ~100 movimientos)"
sudo docker compose -f docker-compose.prod.yml --profile seed run --rm seed | tail -3

TOKEN=$(curl -s -X PUT http://169.254.169.254/latest/api/token -H "X-aws-ec2-metadata-token-ttl-seconds: 60")
IP=$(curl -s -H "X-aws-ec2-metadata-token: $TOKEN" http://169.254.169.254/latest/meta-data/public-ipv4)
echo
echo "Listo:  web     http://$IP/"
echo "        celular http://$IP/mobile/   (o escaneá el QR de la web)"
