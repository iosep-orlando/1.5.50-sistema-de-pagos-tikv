import 'package:flutter_test/flutter_test.dart';
import 'package:material_ui/material_ui.dart';
import 'package:trama_movil/main.dart';

import 'fake_channel.dart';

void main() {
  late List<FakeChannel> channels;
  Widget app({String? room, Uri? url}) {
    channels = [];
    return TramaApp(
      initialRoom: room,
      commUrl: url,
      connect: (_) {
        final ch = FakeChannel();
        channels.add(ch);
        return ch;
      },
    );
  }

  testWidgets('sin código pide el código y valida', (t) async {
    await t.pumpWidget(app(url: Uri.parse('ws://x/ws')));
    expect(find.text('Entrar a la sala'), findsOneWidget);
    expect(find.byKey(const Key('server')), findsNothing, reason: 'en la web el servidor ya se sabe');
    await t.enterText(find.byKey(const Key('room')), 'abc');
    await t.tap(find.text('Entrar a la sala'));
    await t.pump();
    expect(find.textContaining('6 letras'), findsOneWidget);
    await t.enterText(find.byKey(const Key('room')), 'abc def');
    await t.tap(find.text('Entrar a la sala'));
    await t.pump();
    expect(find.text('Sala ABCDEF'), findsOneWidget);
    expect(find.text('Todavía no hay pedidos'), findsOneWidget);
  });

  testWidgets('la APK sin servidor configurado lo pide', (t) async {
    await t.pumpWidget(app());
    await t.enterText(find.byKey(const Key('room')), 'ABCDEF');
    await t.enterText(find.byKey(const Key('server')), 'http://mal');
    await t.tap(find.text('Entrar a la sala'));
    await t.pump();
    expect(find.textContaining('ws://'), findsOneWidget);
  });

  testWidgets('con ?room= entra directo, muestra el pedido y lo aprueba', (t) async {
    await t.pumpWidget(app(room: 'ABCDEF', url: Uri.parse('ws://x/ws')));
    await t.pump();
    channels.single.push({
      'type': 'joined',
      'room': 'ABCDEF',
      'peers': {'web': 1, 'mobile': 1},
    });
    channels.single.push(requestMsg(hashA, value: '1250'));
    await t.pump();
    await t.pump();
    expect(find.text('Conectado con la web'), findsOneWidget);
    expect(find.text('1.250'), findsOneWidget);
    await t.tap(find.text('Aprobar'));
    await t.pump();
    expect(find.text('Aprobada'), findsOneWidget);
    expect(find.text('Aprobar'), findsNothing);
    expect(channels.single.sent.last, {'type': 'approval_response', 'hash': hashA, 'approved': true});
  });

  testWidgets('rechazar desde la tarjeta', (t) async {
    await t.pumpWidget(app(room: 'ABCDEF', url: Uri.parse('ws://x/ws')));
    await t.pump();
    channels.single.push(requestMsg(hashB));
    await t.pump();
    await t.pump();
    expect(find.textContaining('no está abierta'), findsOneWidget);
    await t.tap(find.text('Rechazar'));
    await t.pump();
    expect(find.text('Rechazada'), findsOneWidget);
    expect(channels.single.sent.last['approved'], false);
  });

  testWidgets('tocar la sala vuelve a la pantalla de código', (t) async {
    await t.pumpWidget(app(room: 'ABCDEF', url: Uri.parse('ws://x/ws')));
    await t.pump();
    await t.tap(find.text('Sala ABCDEF'));
    await t.pump();
    expect(find.text('Entrar a la sala'), findsOneWidget);
  });
}
