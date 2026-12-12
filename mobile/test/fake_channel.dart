import 'dart:async';
import 'dart:convert';

import 'package:async/async.dart';
import 'package:stream_channel/stream_channel.dart';
import 'package:web_socket_channel/web_socket_channel.dart';

/// Servidor de mensajes de mentira: guarda lo que manda la app y deja inyectar respuestas.
class FakeChannel extends StreamChannelMixin<dynamic> implements WebSocketChannel {
  FakeChannel({bool fail = false}) : ready = fail ? Future.error(StateError('no conecta')) : Future.value() {
    _out.stream.listen((d) => sent.add(jsonDecode('$d') as Map<String, dynamic>));
    if (fail) ready.ignore();
  }

  final _in = StreamController<dynamic>();
  final _out = StreamController<dynamic>();
  final sent = <Map<String, dynamic>>[];

  @override
  final Future<void> ready;
  @override
  Stream<dynamic> get stream => _in.stream;
  @override
  late final WebSocketSink sink = _FakeSink(_out);
  @override
  String? get protocol => null;
  @override
  int? get closeCode => null;
  @override
  String? get closeReason => null;

  void push(Map<String, Object?> msg) => _in.add(jsonEncode(msg));
  void serverCloses() => _in.close();
}

class _FakeSink extends DelegatingStreamSink<dynamic> implements WebSocketSink {
  _FakeSink(super.sink);
  @override
  Future<void> close([int? closeCode, String? closeReason]) => super.close();
}

final hashA = '0x${'ab' * 32}';
final hashB = '0x${'cd' * 32}';
final from = '0x${'11' * 20}';
final to = '0x${'22' * 20}';

Map<String, Object?> requestMsg(String hash, {String value = '250', int createdAt = 1700000000000}) => {
  'type': 'approval_request',
  'request': {'hash': hash, 'from': from, 'to': to, 'value': value, 'createdAt': createdAt},
};
