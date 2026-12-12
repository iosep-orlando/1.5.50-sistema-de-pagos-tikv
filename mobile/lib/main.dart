// Trama · aprobar: el celular recibe los pagos que firmó la web y los aprueba o rechaza.

import 'package:flutter/foundation.dart' show kIsWeb;
import 'package:material_ui/material_ui.dart';

import 'protocol.dart';
import 'session.dart';

const commDefine = String.fromEnvironment('COMM_URL');

void main() {
  final page = Uri.base;
  runApp(
    TramaApp(
      initialRoom: normalizeRoom(page.queryParameters['room']),
      commUrl: commUrlFor(page, define: commDefine, isWeb: kIsWeb),
    ),
  );
}

abstract final class Palette {
  static const paper = Color(0xFFF6F7F9);
  static const ink = Color(0xFF17202B);
  static const indigo = Color(0xFF3346D3);
  static const saffron = Color(0xFFF2A516);
  static const saffronLight = Color(0xFFFDF3DC);
  static const muted = Color(0xFF5D6878);
  static const rule = Color(0xFFDDE2EA);
  static const brick = Color(0xFFB3261E);
}

const _shape = RoundedRectangleBorder(borderRadius: BorderRadius.all(Radius.circular(6)));

const mono = TextStyle(fontFamily: 'monospace', fontFamilyFallback: ['IBM Plex Mono', 'Courier']);

class TramaApp extends StatelessWidget {
  const TramaApp({super.key, this.initialRoom, this.commUrl, this.connect});

  final String? initialRoom;
  final Uri? commUrl;
  final ChannelFactory? connect;

  @override
  Widget build(BuildContext context) {
    return MaterialApp(
      title: 'Trama · aprobar',
      debugShowCheckedModeBanner: false,
      theme: ThemeData(
        colorScheme: ColorScheme.fromSeed(seedColor: Palette.indigo, primary: Palette.indigo, surface: Palette.paper),
        scaffoldBackgroundColor: Palette.paper,
        filledButtonTheme: FilledButtonThemeData(style: FilledButton.styleFrom(shape: _shape)),
        outlinedButtonTheme: OutlinedButtonThemeData(style: OutlinedButton.styleFrom(shape: _shape)),
        appBarTheme: const AppBarTheme(
          backgroundColor: Colors.white,
          foregroundColor: Palette.ink,
          elevation: 0,
          scrolledUnderElevation: 0,
        ),
      ),
      home: Home(initialRoom: initialRoom, commUrl: commUrl, connect: connect),
    );
  }
}

class Home extends StatefulWidget {
  const Home({super.key, this.initialRoom, this.commUrl, this.connect});
  final String? initialRoom;
  final Uri? commUrl;
  final ChannelFactory? connect;

  @override
  State<Home> createState() => _HomeState();
}

class _HomeState extends State<Home> {
  ApprovalSession? session;

  @override
  void initState() {
    super.initState();
    if (widget.initialRoom != null && widget.commUrl != null) _join(widget.initialRoom!, widget.commUrl!);
  }

  void _join(String room, Uri url) {
    session?.dispose();
    setState(() => session = ApprovalSession(url: url, room: room, connect: widget.connect));
  }

  void _leave() {
    session?.dispose();
    setState(() => session = null);
  }

  @override
  void dispose() {
    session?.dispose();
    super.dispose();
  }

  @override
  Widget build(BuildContext context) {
    final s = session;
    if (s == null) return JoinScreen(commUrl: widget.commUrl, onJoin: _join);
    return ApprovalsScreen(session: s, onLeave: _leave);
  }
}

class JoinScreen extends StatefulWidget {
  const JoinScreen({super.key, required this.commUrl, required this.onJoin});
  final Uri? commUrl;
  final void Function(String room, Uri url) onJoin;

  @override
  State<JoinScreen> createState() => _JoinScreenState();
}

class _JoinScreenState extends State<JoinScreen> {
  final room = TextEditingController();
  final server = TextEditingController();
  String? error;

  void _submit() {
    final code = normalizeRoom(room.text);
    final url = widget.commUrl ?? Uri.tryParse(server.text.trim());
    if (code == null) {
      setState(() => error = 'El código tiene 6 letras o números, como lo muestra la web.');
      return;
    }
    if (url == null || !(url.scheme == 'ws' || url.scheme == 'wss')) {
      setState(() => error = 'La dirección del servidor empieza con ws:// o wss://, por ejemplo wss://mi-servidor/ws.');
      return;
    }
    widget.onJoin(code, url);
  }

  @override
  Widget build(BuildContext context) {
    final t = Theme.of(context).textTheme;
    return Scaffold(
      body: SafeArea(
        child: Center(
          child: ConstrainedBox(
            constraints: const BoxConstraints(maxWidth: 420),
            child: ListView(
              shrinkWrap: true,
              padding: const EdgeInsets.all(24),
              children: [
                const Mark(),
                const SizedBox(height: 24),
                Text(
                  'Aprobá los pagos de la web desde acá',
                  style: t.headlineSmall?.copyWith(color: Palette.ink, fontWeight: FontWeight.w600),
                ),
                const SizedBox(height: 8),
                Text(
                  'Escribí el código de sala que muestra la web, debajo del QR.',
                  style: t.bodyMedium?.copyWith(color: Palette.muted),
                ),
                const SizedBox(height: 20),
                TextField(
                  key: const Key('room'),
                  controller: room,
                  autofocus: true,
                  textCapitalization: TextCapitalization.characters,
                  style: mono.copyWith(fontSize: 26, letterSpacing: 6),
                  decoration: const InputDecoration(
                    labelText: 'Código de sala',
                    border: OutlineInputBorder(),
                    hintText: 'H4T5CN',
                  ),
                  onSubmitted: (_) => _submit(),
                ),
                if (widget.commUrl == null) ...[
                  const SizedBox(height: 16),
                  TextField(
                    key: const Key('server'),
                    controller: server,
                    keyboardType: TextInputType.url,
                    decoration: const InputDecoration(
                      labelText: 'Servidor de mensajes',
                      border: OutlineInputBorder(),
                      hintText: 'wss://mi-servidor/ws',
                    ),
                  ),
                ],
                if (error != null) ...[
                  const SizedBox(height: 12),
                  Text(error!, style: const TextStyle(color: Palette.brick)),
                ],
                const SizedBox(height: 20),
                FilledButton(
                  onPressed: _submit,
                  style: FilledButton.styleFrom(backgroundColor: Palette.ink, minimumSize: const Size.fromHeight(52)),
                  child: const Text('Entrar a la sala'),
                ),
                const SizedBox(height: 24),
                Text(
                  'Sitio de práctica: las cuentas son las de prueba y el dinero no es real.',
                  style: t.bodySmall?.copyWith(color: Palette.muted),
                ),
              ],
            ),
          ),
        ),
      ),
    );
  }
}

class Mark extends StatelessWidget {
  const Mark({super.key});
  @override
  Widget build(BuildContext context) {
    return Row(
      children: [
        const SizedBox(width: 26, height: 26, child: CustomPaint(painter: _MarkPainter())),
        const SizedBox(width: 8),
        Text(
          'Trama',
          style: Theme.of(context).textTheme.titleLarge?.copyWith(fontWeight: FontWeight.w600, color: Palette.ink),
        ),
      ],
    );
  }
}

class _MarkPainter extends CustomPainter {
  const _MarkPainter();
  @override
  void paint(Canvas c, Size s) {
    final k = s.width / 32;
    final line = Paint()
      ..color = Palette.indigo
      ..strokeWidth = 3 * k
      ..style = PaintingStyle.stroke;
    c.drawPath(
      Path()
        ..moveTo(4 * k, 24 * k)
        ..lineTo(16 * k, 8 * k)
        ..lineTo(28 * k, 24 * k),
      line,
    );
    c.drawCircle(Offset(16 * k, 8 * k), 4 * k, Paint()..color = Palette.ink);
    c.drawCircle(Offset(4 * k, 24 * k), 3.5 * k, Paint()..color = Palette.indigo);
    c.drawCircle(Offset(28 * k, 24 * k), 3.5 * k, Paint()..color = Palette.indigo);
  }

  @override
  bool shouldRepaint(covariant CustomPainter old) => false;
}

class ApprovalsScreen extends StatelessWidget {
  const ApprovalsScreen({super.key, required this.session, required this.onLeave});
  final ApprovalSession session;
  final VoidCallback onLeave;

  @override
  Widget build(BuildContext context) {
    return ListenableBuilder(
      listenable: session,
      builder: (context, _) {
        final entries = session.entries;
        return Scaffold(
          appBar: AppBar(
            title: const Mark(),
            actions: [
              TextButton(
                onPressed: onLeave,
                child: Text('Sala ${session.room}', style: mono.copyWith(fontSize: 15)),
              ),
              const SizedBox(width: 8),
            ],
            bottom: PreferredSize(
              preferredSize: const Size.fromHeight(40),
              child: StatusBar(session: session),
            ),
          ),
          body: SafeArea(
            child: Center(
              child: ConstrainedBox(
                constraints: const BoxConstraints(maxWidth: 520),
                child: ListView(
                  padding: const EdgeInsets.all(16),
                  children: [
                    if (session.notice != null) Notice(text: session.notice!),
                    if (entries.isEmpty)
                      const Empty()
                    else
                      for (final e in entries)
                        e.open
                            ? RequestCard(
                                key: ValueKey(e.request.hash),
                                entry: e,
                                onDecide: (ok) => session.decide(e.request.hash, ok),
                              )
                            : DecidedRow(key: ValueKey(e.request.hash), entry: e),
                  ],
                ),
              ),
            ),
          ),
        );
      },
    );
  }
}

class StatusBar extends StatelessWidget {
  const StatusBar({super.key, required this.session});
  final ApprovalSession session;

  @override
  Widget build(BuildContext context) {
    final (color, text) = switch (session.link) {
      Link.connecting => (Palette.muted, 'Conectando con el servidor…'),
      Link.closed => (Palette.brick, 'Sin conexión: reintentando…'),
      Link.open when session.webPeers == 0 => (Palette.saffron, 'Conectado. La web de esta sala no está abierta.'),
      Link.open => (Palette.indigo, 'Conectado con la web'),
    };
    return Container(
      height: 40,
      padding: const EdgeInsets.symmetric(horizontal: 16),
      decoration: const BoxDecoration(
        border: Border(
          top: BorderSide(color: Palette.rule),
          bottom: BorderSide(color: Palette.rule),
        ),
      ),
      child: Semantics(
        liveRegion: true,
        child: Row(
          children: [
            Container(
              width: 9,
              height: 9,
              decoration: BoxDecoration(color: color, shape: BoxShape.circle),
            ),
            const SizedBox(width: 8),
            Expanded(
              child: Text(
                text,
                style: const TextStyle(color: Palette.ink),
                overflow: TextOverflow.ellipsis,
              ),
            ),
          ],
        ),
      ),
    );
  }
}

class Notice extends StatelessWidget {
  const Notice({super.key, required this.text});
  final String text;
  @override
  Widget build(BuildContext context) => Container(
    margin: const EdgeInsets.only(bottom: 12),
    padding: const EdgeInsets.all(12),
    decoration: const BoxDecoration(
      color: Palette.saffronLight,
      border: Border(left: BorderSide(color: Palette.saffron, width: 3)),
    ),
    child: Text(text),
  );
}

class Empty extends StatelessWidget {
  const Empty({super.key});
  @override
  Widget build(BuildContext context) {
    final t = Theme.of(context).textTheme;
    return Padding(
      padding: const EdgeInsets.symmetric(vertical: 48, horizontal: 8),
      child: Column(
        children: [
          Text('Todavía no hay pedidos', style: t.titleMedium?.copyWith(fontWeight: FontWeight.w600)),
          const SizedBox(height: 8),
          Text(
            'Hacé una transferencia en la web y aparece acá para aprobarla o rechazarla.',
            textAlign: TextAlign.center,
            style: t.bodyMedium?.copyWith(color: Palette.muted),
          ),
        ],
      ),
    );
  }
}

class RequestCard extends StatelessWidget {
  const RequestCard({super.key, required this.entry, required this.onDecide});
  final Entry entry;
  final void Function(bool approved) onDecide;

  @override
  Widget build(BuildContext context) {
    final r = entry.request;
    final t = Theme.of(context).textTheme;
    return Container(
      margin: const EdgeInsets.only(bottom: 16),
      padding: const EdgeInsets.all(18),
      decoration: BoxDecoration(
        color: Colors.white,
        borderRadius: BorderRadius.circular(8),
        border: Border.all(color: Palette.saffron, width: 1.5),
      ),
      child: Column(
        crossAxisAlignment: CrossAxisAlignment.start,
        children: [
          Text('Pedido de aprobación', style: t.bodyMedium?.copyWith(color: Palette.muted)),
          const SizedBox(height: 4),
          Text(
            formatAmount(r.value),
            style: t.displaySmall?.copyWith(color: Palette.ink, fontWeight: FontWeight.w600),
          ),
          const SizedBox(height: 12),
          _Line(label: 'Desde', value: shortHash(r.from, 8, 6)),
          _Line(label: 'Para', value: shortHash(r.to, 8, 6)),
          _Line(label: 'Hash', value: shortHash(r.hash, 10, 6)),
          const SizedBox(height: 18),
          Row(
            children: [
              Expanded(
                child: OutlinedButton(
                  onPressed: () => onDecide(false),
                  style: OutlinedButton.styleFrom(
                    foregroundColor: Palette.brick,
                    minimumSize: const Size.fromHeight(52),
                    side: const BorderSide(color: Palette.brick),
                  ),
                  child: const Text('Rechazar'),
                ),
              ),
              const SizedBox(width: 12),
              Expanded(
                child: FilledButton(
                  onPressed: () => onDecide(true),
                  style: FilledButton.styleFrom(
                    backgroundColor: Palette.indigo,
                    minimumSize: const Size.fromHeight(52),
                  ),
                  child: const Text('Aprobar'),
                ),
              ),
            ],
          ),
        ],
      ),
    );
  }
}

class _Line extends StatelessWidget {
  const _Line({required this.label, required this.value});
  final String label;
  final String value;
  @override
  Widget build(BuildContext context) => Padding(
    padding: const EdgeInsets.symmetric(vertical: 2),
    child: Row(
      children: [
        SizedBox(
          width: 56,
          child: Text(label, style: const TextStyle(color: Palette.muted)),
        ),
        Text(value, style: mono.copyWith(color: Palette.ink)),
      ],
    ),
  );
}

class DecidedRow extends StatelessWidget {
  const DecidedRow({super.key, required this.entry});
  final Entry entry;
  @override
  Widget build(BuildContext context) {
    final ok = entry.decision == Decision.approved;
    return Container(
      padding: const EdgeInsets.symmetric(vertical: 10, horizontal: 4),
      decoration: const BoxDecoration(
        border: Border(bottom: BorderSide(color: Palette.rule)),
      ),
      child: Row(
        children: [
          Icon(ok ? Icons.check_circle : Icons.cancel_outlined, color: ok ? Palette.indigo : Palette.muted, size: 20),
          const SizedBox(width: 10),
          Text(formatAmount(entry.request.value), style: const TextStyle(fontWeight: FontWeight.w600)),
          const SizedBox(width: 8),
          Expanded(
            child: Text('a ${shortHash(entry.request.to)}', style: mono.copyWith(color: Palette.muted)),
          ),
          Text(ok ? 'Aprobada' : 'Rechazada', style: TextStyle(color: ok ? Palette.indigo : Palette.muted)),
        ],
      ),
    );
  }
}
