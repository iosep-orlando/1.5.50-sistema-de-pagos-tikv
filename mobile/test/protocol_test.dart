import 'package:flutter_test/flutter_test.dart';
import 'package:trama_movil/protocol.dart';

import 'fake_channel.dart';

void main() {
  test('el código de sala se normaliza o se rechaza', () {
    expect(normalizeRoom(' h4t 5cn '), 'H4T5CN');
    expect(normalizeRoom('H4T5C'), isNull);
    expect(normalizeRoom('H4T5C!'), isNull);
    expect(normalizeRoom(null), isNull);
  });

  test('la URL del WebSocket sale del mismo servidor, salvo que se pida otra', () {
    expect(commUrlFor(Uri.parse('https://demo.example/mobile/?room=ABCDEF')).toString(), 'wss://demo.example/ws');
    expect(commUrlFor(Uri.parse('http://localhost:4000/mobile/')).toString(), 'ws://localhost:4000/ws');
    expect(commUrlFor(Uri.parse('http://x/?ws=ws://otro:9/ws')).toString(), 'ws://otro:9/ws');
    expect(commUrlFor(Uri.parse('file:///'), isWeb: false), isNull, reason: 'la APK sin COMM_URL pregunta el servidor');
    expect(commUrlFor(Uri.parse('file:///'), define: 'wss://a/ws', isWeb: false).toString(), 'wss://a/ws');
  });

  test('un pedido válido se lee y uno roto se descarta', () {
    final ok = ServerMessage.parse('{"type":"approval_request","request":${_json(requestMsg(hashA)['request'])}}');
    expect(ok, isA<IncomingRequest>());
    final r = (ok as IncomingRequest).request;
    expect([r.value, r.to, r.createdAt.millisecondsSinceEpoch], [BigInt.from(250), to, 1700000000000]);

    expect(ServerMessage.parse('no es json'), isNull);
    expect(ServerMessage.parse('[1,2]'), isNull);
    expect(ServerMessage.parse('{"type":"approval_request","request":{"hash":"0x12"}}'), isNull);
    expect(ServerMessage.parse('{"type":"otro"}'), isNull);
    final bad = requestMsg(hashA, value: '-3')['request'];
    expect(ServerMessage.parse('{"type":"approval_request","request":${_json(bad)}}'), isNull);
  });

  test('presencia y errores', () {
    final p = ServerMessage.parse('{"type":"presence","peers":{"web":1,"mobile":2}}') as Presence;
    expect([p.web, p.mobile], [1, 2]);
    expect((ServerMessage.parse('{"type":"error","message":"x"}') as ServerError).message, 'x');
  });

  test('formatos', () {
    expect(formatAmount(BigInt.from(1234567)), '1.234.567');
    expect(formatAmount(BigInt.from(12)), '12');
    expect(shortHash(hashA), '0xabab…abab');
    expect(joinMessage('ABCDEF'), '{"type":"join","room":"ABCDEF","role":"mobile"}');
  });
}

String _json(Object? o) => o is Map
    ? '{${o.entries.map((e) => '"${e.key}":${e.value is String ? '"${e.value}"' : e.value}').join(',')}}'
    : '$o';
