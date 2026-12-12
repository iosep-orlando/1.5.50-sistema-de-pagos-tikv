# API JSON-RPC en Rust. Compila en una imagen grande y corre en una chica.
FROM rust:1.97-bookworm AS build
WORKDIR /src
COPY Cargo.toml Cargo.lock ./
# Truco de caché: primero solo las dependencias (lo lento), después el código.
RUN mkdir src && echo 'fn main() {}' > src/main.rs && touch src/lib.rs \
    && cargo build --release --locked && rm -rf src
COPY genesis.json ./
COPY src ./src
RUN touch src/main.rs src/lib.rs && cargo build --release --locked

FROM debian:bookworm-slim
COPY --from=build /src/target/release/payment-api /usr/local/bin/payment-api
USER nobody
ENV RPC_ADDR=0.0.0.0:8545 PD_ENDPOINTS=127.0.0.1:2379 RUST_LOG=info
EXPOSE 8545
# Sin curl en la imagen: alcanza con que el puerto acepte conexiones.
HEALTHCHECK --interval=10s --timeout=3s --start-period=150s CMD ["bash", "-c", "exec 3<>/dev/tcp/127.0.0.1/8545"]
CMD ["payment-api"]
