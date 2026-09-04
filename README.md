# 💳 Sistema de Pagos TiKV — Rust + TANGLE + Aprobación Móvil

## 🎯 Objetivo del proyecto

Construir un **sistema de pagos distribuido** con cuentas y transacciones al estilo Ethereum: API JSON-RPC en Rust sobre **TiKV**, ordenación de transacciones con un **DAG tipo TANGLE** (como IOTA), web de pruebas en Next.js y **aprobación de transacciones desde el móvil** (Flutter) en tiempo real.

Con este proyecto el alumno aprende:

- **Criptografía de blockchain**: secp256k1, keccak256, direcciones Ethereum, firmas ECDSA y derivación BIP39.
- **TiKV**, un almacén clave-valor distribuido y transaccional.
- El modelo **TANGLE/DAG**: cada transacción referencia dos anteriores en vez de formar bloques.
- Arquitectura **multi-componente**: 5 aplicaciones en 4 lenguajes comunicándose entre sí.

## 🏗️ Arquitectura

```
┌─────────────┐    JSON-RPC 2.0     ┌──────────────────┐
│  Next.js    │ ◄─────────────────► │   Rust API       │
│  Web App    │                     │   (:8545)        │
│  (:3000)    │                     └────────┬─────────┘
└──────┬──────┘                              │ TiKV client
       │ WebSocket                    ┌──────▼──────────┐
       ▼                              │  TiKV Cluster   │
┌─────────────┐                       │ (docker-compose)│
│  Express    │                       └─────────────────┘
│  Comm Server│
│  (:4000)    │
└──────┬──────┘
       │ WebSocket
       ▼
┌─────────────┐
│  Flutter    │  ← el usuario aprueba/rechaza en el móvil
│  Mobile App │
└─────────────┘
```

| Componente | Tecnología | Función |
|---|---|---|
| `api/` | Rust (17 ficheros, ~1.450 líneas) | Servidor JSON-RPC 2.0 sobre TiKV |
| `db/` | TiKV vía Docker Compose | Almacén transaccional distribuido |
| `web/` | Next.js + TypeScript | Web de pruebas (transferencias) |
| `comm/` | Express + WebSocket | Relay entre web y móvil |
| `mobile/` | Flutter (Dart) | Aprobación de transacciones |
| `seed/` | TypeScript | 100 movimientos con cuentas BIP39 |

### Criptografía

- **Curva** secp256k1 y **hash** keccak256 (idéntico a Ethereum).
- **Direcciones**: últimos 20 bytes del keccak256 de la clave pública, con prefijo `0x`.
- **Firmas** ECDSA verificadas al ingestar cada transacción.
- **Nonce** = hash de la última transacción confirmada del emisor (en vez de un contador).
- **Seed** con la mnemonic estándar de pruebas (`test test ... junk`) y derivación `m/44'/60'/0'/0/`.

## ⚙️ Funcionalidades

- **12 métodos JSON-RPC**: compatibles con el estilo Ethereum (`eth_getBalance`, `eth_sendRawTransaction`, `eth_getTransactionByHash`...) más métodos propios (`payment_getAccount`, `payment_getTangleStats`, `payment_getTips`, `payment_confirmTransaction`, `payment_cancelTransaction`...).
- **TANGLE**: cada transacción nueva valida y referencia dos "tips" anteriores del DAG.
- **Flujo de aprobación en dos pasos**: la web envía la transacción (queda *pending*) → el comm server avisa al móvil por WebSocket → el usuario aprueba o rechaza en Flutter → la web confirma (`payment_confirmTransaction`) o cancela.
- **Seed** de 10 cuentas y ~100 movimientos para arrancar con datos.

## 💡 Solución

1. **TiKV como única fuente de verdad**: cuentas, transacciones y el grafo TANGLE se guardan con esquemas de clave prefijados; las operaciones de saldo usan transacciones de TiKV para mantener consistencia.
2. **El nonce-como-hash encadena las transacciones de cada cuenta**: para enviar la transacción N necesitas el hash de la N-1 confirmada, lo que impide reordenar o duplicar pagos de un mismo emisor.
3. **La firma se verifica en el servidor**: la web firma localmente con la clave derivada (BIP39) y el API Rust recupera la dirección del firmante de la firma ECDSA — si no coincide con el `from`, se rechaza.
4. **Human-in-the-loop con WebSockets**: el dinero no se mueve hasta que el móvil aprueba. El comm server es un relay sin estado que enruta mensajes web ↔ móvil.

## 🚀 Cómo ejecutar

```bash
# 1. Base de datos
docker-compose up -d            # TiKV + PD

# 2. API Rust
cd api && cargo run             # JSON-RPC en :8545

# 3. Seed de datos
cd seed && npm install && npm start

# 4. Comm server
cd comm && npm install && npm start   # WebSocket en :4000

# 5. Web de pruebas
cd web && npm install && npm run dev  # :3000

# 6. App móvil
cd mobile && flutter run
```

Prueba: haz una transferencia en la web → aparece la petición en el móvil → apruébala → la transacción pasa a confirmada en el TANGLE.

<!-- BEGIN cc:que-se-valora -->
¡Hola! Me alegro de que estés trabajando en tu proyecto "Sistema De Pagos Tikv". Sé que te estás esforzando y quiero que tengas claro qué es lo que voy a mirar con lupa cuando lo revise. Así podrás enfocar tu energía donde más cuenta.

## 📋 Qué se valora

Cuando revise tu proyecto, lo que más pesa es que **tu sistema funcione tal y como se pide en el enunciado**, que haga exactamente lo que se espera de él. También es un peso importante que **tu código esté bien escrito y organizado**, que se vea limpio y que la estructura general del proyecto tenga sentido. El vídeo demo también tiene un peso importante, ya que me permitirá **ver tu sistema en acción y entender cómo funciona** de una manera muy directa. Finalmente, aunque con un peso menor, me fijaré en **cómo has documentado tus decisiones y el propio código**, para entender tu proceso y por qué hiciste las cosas de una determinada manera.

Recuerda que el enunciado del proyecto es la guía principal, y la evaluación no penalizará por cosas que no se hayan pedido explícitamente en él.
<!-- END cc:que-se-valora -->
