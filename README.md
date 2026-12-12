# Trama · sistema de pagos sobre TiKV

[![CI](https://github.com/iosep-orlando/1.5.50-sistema-de-pagos-tikv/actions/workflows/ci.yml/badge.svg)](https://github.com/iosep-orlando/1.5.50-sistema-de-pagos-tikv/actions/workflows/ci.yml)

Pagos con cuentas y firmas al estilo Ethereum, guardados en **TiKV**, ordenados en un **TANGLE** (cada transacción aprueba a dos anteriores) y con **aprobación desde el celular** antes de mover un peso.

> Sitio de práctica: "Trama" es un nombre inventado, las cuentas son las de prueba de la mnemonic `test test … junk` y el dinero no es real.

| Web (Next.js) | Celular (Flutter) |
|---|---|
| ![Web de Trama](docs/web.png) | ![App móvil: espera, pedido, aprobada](docs/movil.png) |

El enunciado original está en [README-enunciado.md](README-enunciado.md).

## Arquitectura

![Arquitectura](docs/arquitectura.png)

| Pieza | Carpeta | Tecnología | Puerto |
|---|---|---|---|
| Base de datos | `db/`, `docker-compose.yml` | TiKV v8.5.1 + PD | 2379 / 20160 |
| API JSON-RPC | `api/` | Rust, axum 0.8, tikv-client 0.3, k256, sha3, rlp | 8545 |
| Servidor de mensajes | `comm/` | Node 22, Express 5, ws | 4000 |
| Web de pruebas | `web/` | Next.js 16, React 19, viem | 3000 |
| App de aprobación | `mobile/` | Flutter 3.50 (web y Android) | `/mobile/` |
| Datos iniciales | `seed/` | TypeScript, viem | — |

### Una transferencia, paso a paso

1. **La web firma.** Deriva las 10 cuentas de la mnemonic en el navegador, pide a la API el nonce y dos tips sugeridos, arma la transacción y la firma con secp256k1. Manda el `raw` con `eth_sendRawTransaction`: queda **pendiente** y el saldo todavía no se mueve.
2. **La web pide aprobación.** Por WebSocket manda `approval_request` a su sala (el código de 6 caracteres del QR).
3. **El celular decide.** La app Flutter muestra monto, origen, destino y hash; **Aprobar** o **Rechazar** viaja de vuelta como `approval_response`.
4. **La web cierra.** Firma `confirm <hash>` o `cancel <hash>` (EIP-191) con la clave del emisor y llama a `payment_confirmTransaction` o `payment_cancelTransaction`. Al confirmar, la API mueve los saldos y engancha la transacción al TANGLE, todo en **una** transacción de TiKV.

## Cómo ejecutar

### Todo junto, con Docker (como en el servidor)

```bash
docker compose -f docker-compose.prod.yml up -d --build --wait
docker compose -f docker-compose.prod.yml --profile seed run --rm seed
```

Abre http://localhost/ (o define `APP_PORT=8080`). La app móvil queda en `/mobile/`: escaneá el QR de la web con el celular (en la misma red, usando la IP de la máquina).

### En desarrollo, pieza por pieza

```bash
docker compose up -d                          # 1. TiKV + PD
cd api && cargo run                           # 2. API en :8545
cd seed && npm ci && npm start                # 3. 10 cuentas + ~100 movimientos
cd mobile && flutter build web --base-href /mobile/ --no-web-resources-cdn   # 4a. app móvil
cd comm && npm ci && npm start                # 4b. WebSocket en :4000 (sirve /mobile/)
cd web && npm ci && npm run dev               # 5. web en :3000
```

También se puede correr la app móvil nativa con `cd mobile && flutter run --dart-define=COMM_URL=ws://<ip-de-tu-pc>:4000/ws`.

Prueba: elegí una cuenta en la web, transferí, aprobá en el celular y mirá cómo el nodo nuevo entra al TANGLE.

## La API: 12 métodos JSON-RPC

`POST /` o `POST /rpc`, JSON-RPC 2.0, con lotes de hasta 100. `GET /` lista los métodos y `GET /health` responde `ok`.

| Método | Parámetros | Devuelve |
|---|---|---|
| `eth_chainId` | — | `0x539` (1337) |
| `eth_blockNumber` | — | cantidad de transacciones confirmadas |
| `eth_getBalance` | `[address]` | saldo en hex |
| `eth_getTransactionCount` | `[address]` | transacciones enviadas por la cuenta |
| `eth_sendRawTransaction` | `[raw]` | hash; la transacción queda pendiente |
| `eth_getTransactionByHash` | `[hash]` | transacción o `null` |
| `payment_getAccount` | `[address]` | saldo, nonce, pendiente, enviadas y recibidas |
| `payment_getTransactions` | `[{address?, limit}]` | las más nuevas primero |
| `payment_getTangleStats` | — | confirmadas, pendientes, canceladas, tips, volumen |
| `payment_getTips` | `[{limit}]` | tips y dos padres sugeridos |
| `payment_confirmTransaction` | `[{hash, signature}]` | transacción confirmada |
| `payment_cancelTransaction` | `[{hash, signature}]` | transacción cancelada |

Errores propios: `-32001` firma inválida, `-32002` nonce incorrecto, `-32003` saldo insuficiente, `-32004` ya hay una pendiente, `-32005` padre inválido, `-32006` no existe, `-32007` no está pendiente, `-32008` no autorizado, `-32009` rechazada. Los estándar (`-32700`, `-32600`, `-32601`, `-32602`, `-32603`) como en JSON-RPC.

### Formato de la transacción

```
datos firmados = RLP([chainId, from, to, value, nonce, [padre1, padre2], timestamp])
hash a firmar  = keccak256(datos firmados)
raw            = RLP([chainId, from, to, value, nonce, [padre1, padre2], timestamp, v, r, s])
hash de la tx  = keccak256(raw)
```

La API recupera la dirección de la firma y rechaza si no es `from`. Un vector fijo (`vector_cruzado_con_viem` en Rust y en `seed/src/sdk.test.ts`) asegura que TypeScript y Rust codifican byte por byte lo mismo.

## Qué queda guardado

Todo vive en TiKV; la API no guarda nada en memoria entre pedidos y el servidor de mensajes no guarda nada en ningún lado.

| Clave | Valor | Para qué |
|---|---|---|
| `acct/<address>` | saldo, nonce, pendiente, enviadas, recibidas | saldo y "hash de la última confirmada" |
| `tx/<hash>` | la transacción con su firma, estado y aprobaciones | consultar y reconstruir el DAG |
| `tip/<hash>` | vacío | los tips actuales del TANGLE |
| `hist/<address>/<tiempo invertido>/<hash>` | hash | movimientos de una cuenta, más nuevos primero |
| `feed/<orden>` | hash | todas las transacciones, más nuevas primero |
| `meta/stats` | contadores y volumen | estadísticas sin recorrer todo |
| `meta/genesis` | marca | el génesis se crea una sola vez |

En el navegador solo quedan dos preferencias en `localStorage` (cuenta elegida y código de sala); si el navegador no deja guardar, la página funciona igual. Las claves privadas se derivan cada vez y nunca se guardan ni se envían.

Si se borran los volúmenes de Docker (`docker compose down -v`) se pierde todo y la API vuelve a crear el génesis: 10 cuentas con 10.000 cada una.

## Tests y cobertura

| Parte | Tests | Qué cubren |
|---|---|---|
| API (Rust) | 36 (85,8 % de líneas) | criptografía, formato y vector cruzado, reglas del ledger, TANGLE, reintentos ante conflictos y locks, HTTP, y un flujo completo contra **TiKV real** |
| Seed / SDK | 6 + 2 E2E | vector cruzado, BIP39 = `genesis.json`, EIP-191; E2E aprobar y rechazar a través de API + comm |
| comm | 9 (89 % de líneas) | protocolo, salas, roles, presencia, límites, proxy caído |
| Web | 6 | flujo de estados, formato, endpoints, layout del TANGLE |
| Móvil (Flutter) | 16 (≈ 95 % de líneas) | protocolo, sesión con reconexión, pantallas de código, pedido, aprobar, rechazar |

```bash
cd api && cargo test                                    # TIKV_TEST_PD=127.0.0.1:2379 suma el test contra TiKV real
cd seed && npm test
cd comm && npm test                                     # imprime la cobertura
cd web && npm test
cd mobile && flutter test --coverage
E2E_RPC=http://localhost/rpc E2E_WS=ws://localhost/ws npm --prefix seed run test:e2e
```

El CI ([.github/workflows/ci.yml](.github/workflows/ci.yml)) corre todo eso, con cobertura de Rust (`cargo llvm-cov`: 85,8 % de líneas y 79 % de funciones; falla si baja del 80 %), construye la APK de Android como artefacto y hace la prueba de punta a punta levantando el `docker-compose.prod.yml`. El [.gitlab-ci.yml](.gitlab-ci.yml) repite los chequeos para GitLab (la instancia no tiene runners).

## Decisiones (ADR)

### ADR 1 · TiKV comparte la red de PD

- **Contexto.** PD le dice al cliente en qué dirección está cada TiKV. Con contenedores en red bridge, esa dirección (`tikv:20160`) no existe para la API que corre en la máquina, y si se anuncia `localhost`, no existe para los contenedores.
- **Decisión.** TiKV (y en producción también la API) usan `network_mode: service:pd` y todo se anuncia como `127.0.0.1`. En desarrollo PD publica 2379 y 20160.
- **Consecuencias.** La misma dirección sirve desde la máquina y desde los contenedores, sin tocar `/etc/hosts`. A cambio es un solo nodo: no hay réplicas, como corresponde a una práctica.

### ADR 2 · Despliegue en una EC2 de 4 GB y no en un plan gratis

- **Contexto.** Medí cuánta memoria pide TiKV v8.5.1 en reposo: **≈ 2 GB** de RSS en desarrollo y **1,72 GiB** en el compose de producción (`docker stats`, con PD 54 MiB, app 62 MiB y API 3,5 MiB). Con límite de 350 MB, 700 MB y 1 GB el kernel lo mata (OOM); la v6.5.12 también muere con 450 MB. Bajar `block-cache` a 128 MB y desactivar `log-backup` no alcanzó.
- **Decisión.** Una EC2 de 4 GB (`c7i-flex.large`) con todo en `docker-compose.prod.yml`, 2 GB de swap para compilar, y solo el puerto 80 abierto.
- **Consecuencias.** Funciona como en local, pero cuesta dinero por hora: se borra después de la corrección (ver [Despliegue](#despliegue)).

### ADR 3 · Nonce = hash de la última transacción confirmada

- **Contexto.** El enunciado pide reemplazar el contador de Ethereum por un hash.
- **Decisión.** El nonce de cada cuenta arranca en `0x00…00` y pasa a ser el hash de la transacción al confirmarse. `eth_sendRawTransaction` rechaza (`-32002`) cualquier nonce distinto del actual, y hay **una sola pendiente por emisor** (`-32004`); una pendiente vieja vence a los 10 minutos si el emisor envía otra.
- **Consecuencias.** Las transacciones de cada cuenta forman una cadena: no se puede reordenar ni repetir un pago firmado. El costo: no se pueden encolar varios pagos de la misma cuenta, algo aceptable cuando cada uno pasa por una aprobación humana.

### ADR 4 · La aprobación también se firma, no alcanza con el WebSocket

- **Contexto.** El servidor de mensajes es un relay sin autenticación: cualquiera que adivine una sala podría mandar "aprobado".
- **Decisión.** El "sí" del celular solo dispara a la web, que firma `confirm <hash>` o `cancel <hash>` con EIP-191 usando la clave del emisor. La API recupera la firma y confirma solo si coincide con `from`.
- **Consecuencias.** El dinero solo se mueve con una firma del dueño, y el relay puede ser tonto y sin estado. La web tiene que estar abierta para cerrar el paso; si se cerró, **Retomar esa transferencia** recupera la pendiente y la vuelve a pedir al celular.

### ADR 5 · Transacciones optimistas con reintento, también en las lecturas

- **Contexto.** Todas las transferencias actualizan `meta/stats` y los tips, así que dos en paralelo chocan. Al pasar el seed a rondas de envíos simultáneos, **100 movimientos tardaban 1 min 52 s** y varios fallaban con `Failed to resolve lock`.
- **Decisión.** Un macro `retry!` reintenta hasta 6 veces con espera exponencial (10 ms … 320 ms) cuando hay conflicto, tanto en el `commit` como en una lectura trabada por un lock; un `commit` fallido hace `rollback` en el acto, y las consultas usan `read!` con la misma lógica.
- **Consecuencias.** **60 movimientos concurrentes en 4,5 s sin fallos.** El orden entre pagos simultáneos lo decide TiKV, que es lo que queremos de "única fuente de verdad".

### ADR 6 · Padres sugeridos con azar y seed concurrente

- **Contexto.** Si cada pago aprueba los dos tips más nuevos y los pagos van de a uno, el TANGLE degenera en una cadena con **1 tip**.
- **Decisión.** La API sugiere un tip al azar más otro tip (o, si hay uno solo, una confirmada reciente al azar), como la caminata aleatoria de IOTA. El seed manda en rondas de 1 a 4 cuentas a la vez, como varios usuarios.
- **Consecuencias.** El grafo se abre en ramas (en la carga del seed quedan 2–3 tips y nodos con varias aprobaciones), que es lo que muestra la web. Los padres los propone la API pero los firma el cliente: la API solo exige que sean dos, distintos y confirmados.

### ADR 7 · Un solo origen en producción

- **Contexto.** Web, WebSocket, API y app móvil en puertos distintos obligan a abrir puertos y configurar CORS y URLs en cada cliente.
- **Decisión.** En producción el servidor de mensajes sirve la web exportada en `/`, la app Flutter en `/mobile/`, el WebSocket en `/ws` y hace de proxy a la API en `/rpc`. La web y la app deducen todo de `location`.
- **Consecuencias.** Un solo puerto abierto (80) y el QR funciona tal cual en el celular. La API no queda expuesta directamente.

### ADR 8 · Flutter web por QR y APK desde CI

- **Contexto.** Instalar una APK para probar es un paso más, y no hay iPhone para firmar una app de iOS.
- **Decisión.** La app se publica como Flutter web en `/mobile/?room=CÓDIGO`, que es lo que abre el QR. El CI construye además la APK (`--dart-define=COMM_URL=…`) y la deja como artefacto.
- **Consecuencias.** Cualquier celular con cámara la prueba en segundos. Se compila con `--no-web-resources-cdn` para no depender de CDNs externos.

## Uso de IA

Hice el proyecto con Claude (Anthropic) como asistente. Yo tomé las decisiones de diseño y de despliegue, y revisé y probé cada parte. Bugs reales que aparecieron y cómo se resolvieron:

- **Locks huérfanos en TiKV.** Con pagos simultáneos aparecía `Failed to resolve lock` y el seed tardaba casi 2 minutos: el reintento solo cubría el `commit` y un commit fallido no hacía `rollback`. Arreglado y cubierto por el test `una_lectura_trabada_por_un_lock_tambien_se_reintenta` (ADR 5).
- **El TANGLE era una cadena.** Elegir siempre los dos tips más nuevos dejaba 1 tip; se agregó azar y un test de variabilidad (ADR 6).
- **La API se caía al arrancar en el CI.** Docker Compose levanta todo a la vez y la API llegaba antes de que TiKV inicializara el clúster: tikv-client 0.3 devuelve `cluster is not bootstrapped` o directamente entra en pánico (`unwrap()` en `None`). Ahora la API reintenta conexión y génesis cada 2 s durante hasta 2 minutos, y cada intento corre en su propia tarea para que un pánico de la librería cuente como un intento fallido y no tire el proceso. Lo reproduje en local con la base vacía: el primer intento entra en pánico y el segundo arranca.
- **TiKV no arrancaba.** Pedía un límite de archivos abiertos de 44 008; se bajó `max-open-files` a 1024 en `db/tikv.toml` en vez de depender de `ulimits`.
- **Memoria de TiKV.** Lo maté por OOM con 350 MB, 700 MB y 1 GB, también en la v6.5: eso cambió el plan de despliegue de un plan gratis a una EC2 (ADR 2).
- **Firma con `v` inválido en un test.** El test de EIP-2 generaba `v = 26`; se corrigió a `55 − v`.
- **Tests del servidor de mensajes que no terminaban.** El aviso de presencia le llegaba también a quien entraba, el `close` del servidor HTTP nunca se disparaba con WebSockets abiertos y el timer del heartbeat mantenía vivo el proceso: se agregó `stop()` y `unref()`.
- **Aviso viejo en la web.** "No hay ningún móvil conectado" seguía en pantalla después de que el celular entraba; ahora se limpia con la presencia.
- **URL del WebSocket del celular.** `Uri.replace(query: null)` no borra la query en Dart; lo detectó un test y se arma la URL de cero.

## Despliegue

**Demo en vivo:** http://35.170.201.31/ (web) y http://35.170.201.31/mobile/ (celular; mejor escaneando el QR de la web). Se apaga después de la corrección.

En una EC2 de AWS con Ubuntu 24.04 y **4 GB de RAM** (`c7i-flex.large`, que entra en el plan gratuito nuevo de AWS; con un plan pago también sirve `t3.medium`), 30 GB de disco y un grupo de seguridad con el puerto **80** abierto a todos y el **22** solo a tu IP:

```bash
curl -fsSL https://raw.githubusercontent.com/iosep-orlando/1.5.50-sistema-de-pagos-tikv/main/deploy/ec2-setup.sh | bash
```

[`deploy/ec2-setup.sh`](deploy/ec2-setup.sh) instala Docker, agrega 2 GB de swap, clona el repo, compila y levanta todo, carga el seed e imprime las URLs. No usa ni guarda claves.

Después de la corrección hay que **terminar la instancia** (EC2 → Instancias → Terminar) y revisar que no queden volúmenes EBS ni IP elásticas, para no seguir pagando.

## Scripts para la demo

- [`scripts/video.sh`](scripts/video.sh): recorre la API paso a paso (estadísticas, cuenta, tips) y muestra que una transacción con **un byte cambiado** se rechaza porque la firma recupera otra dirección.
- [`scripts/video-tests.sh`](scripts/video-tests.sh): corre los tests de Rust, del servidor de mensajes y del SDK, de a un Enter.

## Limitaciones

- Un solo nodo de TiKV y de PD: sin réplicas ni alta disponibilidad.
- El relay no autentica salas; la seguridad está en la firma de la aprobación (ADR 4), no en el canal.
- HTTP sin TLS en la demo de EC2. Para HTTPS bastaría un proxy con Let's Encrypt delante del puerto 80.
- Las 10 cuentas usan claves de prueba públicas: nunca usarlas con dinero real.
