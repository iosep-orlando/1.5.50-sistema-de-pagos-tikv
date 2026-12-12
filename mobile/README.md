# Trama · app de aprobación (Flutter)

Recibe por WebSocket los pagos que firmó la web y los aprueba o rechaza. Ver el [README principal](../README.md).

```bash
flutter test --coverage
flutter build web --release --base-href /mobile/ --no-web-resources-cdn   # la sirve comm en /mobile/
flutter run --dart-define=COMM_URL=ws://<ip-de-tu-pc>:4000/ws            # nativa
```

- `lib/protocol.dart`: mensajes con el servidor y validación.
- `lib/session.dart`: conexión, reconexión con espera creciente y pedidos por hash.
- `lib/main.dart`: pantallas (código de sala, pedidos, aprobar o rechazar).
