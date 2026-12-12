// Estado de la sala: conexión, quién más está y los pedidos que llegan de la web.

import 'dart:async';

import 'package:flutter/foundation.dart';
import 'package:web_socket_channel/web_socket_channel.dart';

import 'protocol.dart';

typedef ChannelFactory = WebSocketChannel Function(Uri url);

enum Link { connecting, open, closed }

enum Decision { approved, rejected }

class Entry {
  Entry(this.request);
  final ApprovalRequest request;
  Decision? decision;
  bool get open => decision == null;
}

class ApprovalSession extends ChangeNotifier {
  ApprovalSession({
    required this.url,
    required this.room,
    ChannelFactory? connect,
    this.retryBase = const Duration(milliseconds: 500),
  }) : _connect = connect ?? WebSocketChannel.connect {
    _open();
  }

  final Uri url;
  final String room;
  final ChannelFactory _connect;
  final Duration retryBase;

  Link link = Link.connecting;
  int webPeers = 0;
  String? notice;

  /// Por hash: la web reenvía el mismo pedido al reconectarse o si entra otro celular.
  final Map<String, Entry> _entries = {};

  WebSocketChannel? _channel;
  StreamSubscription<dynamic>? _sub;
  Timer? _retry;
  int _attempt = 0;
  bool _disposed = false;

  /// Abiertas primero (la más nueva arriba), después las ya decididas.
  List<Entry> get entries {
    final all = _entries.values.toList();
    all.sort((a, b) {
      if (a.open != b.open) return a.open ? -1 : 1;
      return b.request.createdAt.compareTo(a.request.createdAt);
    });
    return all;
  }

  int get openCount => _entries.values.where((e) => e.open).length;

  void _open() {
    link = Link.connecting;
    notifyListeners();
    final WebSocketChannel ch;
    try {
      ch = _connect(url);
    } catch (e) {
      _scheduleRetry();
      return;
    }
    _channel = ch;
    _sub = ch.stream.listen(
      (data) => _onMessage('$data'),
      onDone: _scheduleRetry,
      onError: (_) => _scheduleRetry(),
      cancelOnError: true,
    );
    ch.ready.then((_) {
      if (_disposed || _channel != ch) return;
      _attempt = 0;
      link = Link.open;
      ch.sink.add(joinMessage(room));
      notifyListeners();
    }, onError: (_) => _scheduleRetry());
  }

  void _onMessage(String raw) {
    switch (ServerMessage.parse(raw)) {
      case Presence(:final web):
        webPeers = web;
      case IncomingRequest(:final request):
        final known = _entries[request.hash];
        if (known == null) {
          _entries[request.hash] = Entry(request);
        } else if (known.decision != null) {
          // La web no se enteró (se recargó, por ejemplo): se le repite la respuesta.
          _channel?.sink.add(responseMessage(request.hash, known.decision == Decision.approved));
        }
      case ServerError(:final message):
        notice = message;
      case null:
        return;
    }
    notifyListeners();
  }

  void _scheduleRetry() {
    if (_disposed) return;
    _sub?.cancel();
    _channel = null;
    link = Link.closed;
    webPeers = 0;
    notifyListeners();
    _retry?.cancel();
    final wait = retryBase * (1 << _attempt.clamp(0, 5));
    _attempt++;
    _retry = Timer(wait, _open);
  }

  /// Devuelve false si no hay conexión: la decisión no se registra y se puede reintentar.
  bool decide(String hash, bool approved) {
    final entry = _entries[hash];
    final ch = _channel;
    if (entry == null || !entry.open || ch == null || link != Link.open) {
      notice = 'Sin conexión con el servidor: esperá a que vuelva y probá de nuevo.';
      notifyListeners();
      return false;
    }
    ch.sink.add(responseMessage(hash, approved));
    entry.decision = approved ? Decision.approved : Decision.rejected;
    notice = null;
    notifyListeners();
    return true;
  }

  @override
  void dispose() {
    _disposed = true;
    _retry?.cancel();
    _sub?.cancel();
    _channel?.sink.close();
    super.dispose();
  }
}
