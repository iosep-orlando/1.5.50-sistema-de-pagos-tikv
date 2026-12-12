import 'package:flutter_test/flutter_test.dart';
import 'package:trama_movil/session.dart';

import 'fake_channel.dart';

void main() {
  late List<FakeChannel> channels;
  ApprovalSession open({bool failFirst = false}) {
    channels = [];
    return ApprovalSession(
      url: Uri.parse('ws://test/ws'),
      room: 'ABCDEF',
      retryBase: const Duration(milliseconds: 10),
      connect: (_) {
        final ch = FakeChannel(fail: failFirst && channels.isEmpty);
        channels.add(ch);
        return ch;
      },
    );
  }

  test('al conectar entra a la sala como móvil', () async {
    final s = open();
    await pumpEventQueue();
    expect(s.link, Link.open);
    expect(channels.single.sent.single, {'type': 'join', 'room': 'ABCDEF', 'role': 'mobile'});
    s.dispose();
  });

  test('aprobar y rechazar mandan la respuesta y quedan registrados', () async {
    final s = open();
    await pumpEventQueue();
    final ch = channels.single;
    ch.push(requestMsg(hashA, createdAt: 1));
    ch.push(requestMsg(hashB, createdAt: 2));
    await pumpEventQueue();
    expect(s.entries.map((e) => e.request.hash), [hashB, hashA], reason: 'la más nueva arriba');

    expect(s.decide(hashA, true), isTrue);
    expect(s.decide(hashB, false), isTrue);
    expect(s.decide(hashB, true), isFalse, reason: 'no se decide dos veces');
    await pumpEventQueue();
    expect(ch.sent.skip(1), [
      {'type': 'approval_response', 'hash': hashA, 'approved': true},
      {'type': 'approval_response', 'hash': hashB, 'approved': false},
    ]);
    expect(s.openCount, 0);
    s.dispose();
  });

  test('un pedido repetido no se duplica; si ya se decidió, se repite la respuesta', () async {
    final s = open();
    await pumpEventQueue();
    final ch = channels.single;
    ch.push(requestMsg(hashA));
    ch.push(requestMsg(hashA));
    await pumpEventQueue();
    expect(s.entries, hasLength(1));
    s.decide(hashA, true);
    ch.push(requestMsg(hashA));
    await pumpEventQueue();
    expect(ch.sent.where((m) => m['type'] == 'approval_response'), hasLength(2));
    s.dispose();
  });

  test('presencia de la web y avisos del servidor', () async {
    final s = open();
    await pumpEventQueue();
    channels.single.push({
      'type': 'joined',
      'room': 'ABCDEF',
      'peers': {'web': 1, 'mobile': 1},
    });
    channels.single.push({'type': 'error', 'message': 'sala llena'});
    await pumpEventQueue();
    expect(s.webPeers, 1);
    expect(s.notice, 'sala llena');
    s.dispose();
  });

  test('si se corta, no deja decidir y reconecta solo', () async {
    final s = open();
    await pumpEventQueue();
    channels.single.push(requestMsg(hashA));
    await pumpEventQueue();
    channels.single.serverCloses();
    await pumpEventQueue();
    expect(s.link, Link.closed);
    expect(s.decide(hashA, true), isFalse);
    expect(s.notice, contains('Sin conexión'));
    await Future<void>.delayed(const Duration(milliseconds: 40));
    await pumpEventQueue();
    expect(channels, hasLength(2));
    expect(s.link, Link.open);
    expect(s.decide(hashA, true), isTrue, reason: 'el pedido sigue ahí tras reconectar');
    s.dispose();
  });

  test('si el primer intento falla, reintenta', () async {
    final s = open(failFirst: true);
    await Future<void>.delayed(const Duration(milliseconds: 40));
    await pumpEventQueue();
    expect(channels.length, greaterThanOrEqualTo(2));
    expect(s.link, Link.open);
    s.dispose();
  });
}
