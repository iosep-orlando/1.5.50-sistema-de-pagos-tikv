# Lo que ve el público: el servidor de mensajes (comm) sirviendo la web (Next.js export)
# en / y la app móvil (Flutter web) en /mobile/, más el proxy /rpc hacia la API.

# --- App móvil: Flutter web ---
# La imagen de Rust ya trae curl, git, xz y unzip (lo que pide Flutter) y se reusa con la API.
FROM rust:1.97-bookworm AS mobile
ARG FLUTTER_VERSION=3.50.3
RUN curl -fsSL "https://storage.googleapis.com/flutter_infra_release/releases/stable/linux/flutter_linux_${FLUTTER_VERSION}-stable.tar.xz" \
    | tar -xJ -C /opt && git config --global --add safe.directory /opt/flutter
ENV PATH=/opt/flutter/bin:$PATH
RUN flutter config --no-analytics && flutter precache --web
WORKDIR /src
COPY mobile/pubspec.yaml mobile/pubspec.lock ./
RUN flutter pub get
COPY mobile/ ./
RUN flutter build web --release --base-href /mobile/ --no-web-resources-cdn --no-wasm-dry-run

# --- Web: Next.js exportado a HTML estático ---
FROM node:22-bookworm-slim AS web
WORKDIR /src
COPY web/package.json web/package-lock.json ./
RUN npm ci
COPY web/ ./
ENV NEXT_TELEMETRY_DISABLED=1
RUN npm run build

# --- Seed: carga las 10 cuentas y ~100 movimientos (se corre aparte, una vez) ---
FROM node:22-bookworm-slim AS seed
WORKDIR /seed
COPY seed/package.json seed/package-lock.json ./
RUN npm ci
COPY seed/ ./
USER node
CMD ["npm", "start"]

# --- Imagen final ---
FROM node:22-bookworm-slim
WORKDIR /app
COPY comm/package.json comm/package-lock.json ./
RUN npm ci --omit=dev
COPY comm/src ./src
COPY --from=web /src/out ./public/web
COPY --from=mobile /src/build/web ./public/mobile
ENV PORT=4000 WEB_DIR=/app/public/web MOBILE_DIR=/app/public/mobile API_URL=http://pd:8545
USER node
EXPOSE 4000
HEALTHCHECK --interval=10s --timeout=3s CMD node -e "fetch('http://127.0.0.1:4000/health').then(r=>process.exit(r.ok?0:1),()=>process.exit(1))"
CMD ["node", "src/server.js"]
