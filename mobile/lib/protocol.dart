// Protocolo con el servidor de mensajes (comm/src/protocol.js es la otra mitad).
//
//   móvil → servidor  { type: "join", room, role: "mobile" }
//   servidor → móvil  { type: "approval_request", request: { hash, from, to, value, createdAt } }
//   móvil → servidor  { type: "approval_response", hash, approved }
//   servidor → todos  { type: "joined" | "presence", peers: { web, mobile } }
//   servidor → móvil  { type: "error", message }

import 'dart:convert';

final roomPattern = RegExp(r'^[A-Z0-9]{6}$');
final _hashPattern = RegExp(r'^0x[0-9a-fA-F]{64}$');
final _addressPattern = RegExp(r'^0x[0-9a-fA-F]{40}$');

/// Normaliza lo que escribe la persona ("ab12 cd" → "AB12CD"); null si no es un código válido.
String? normalizeRoom(String? raw) {
  if (raw == null) return null;
  final code = raw.replaceAll(RegExp(r'\s'), '').toUpperCase();
  return roomPattern.hasMatch(code) ? code : null;
}

/// URL del WebSocket. En la web es el mismo servidor que sirvió la app (`/ws`);
/// `?ws=` o `--dart-define=COMM_URL=` la cambian (la APK no tiene "mismo servidor").
Uri? commUrlFor(Uri page, {String define = '', bool isWeb = true}) {
  final override = page.queryParameters['ws'] ?? (define.isNotEmpty ? define : null);
  if (override != null) return Uri.tryParse(override);
  if (!isWeb || !page.hasAuthority) return null;
  return Uri(
    scheme: page.scheme == 'https' ? 'wss' : 'ws',
    host: page.host,
    port: page.hasPort ? page.port : null,
    path: '/ws',
  );
}

class ApprovalRequest {
  ApprovalRequest({
    required this.hash,
    required this.from,
    required this.to,
    required this.value,
    required this.createdAt,
  });

  final String hash;
  final String from;
  final String to;
  final BigInt value;
  final DateTime createdAt;

  static ApprovalRequest? tryParse(Object? json) {
    if (json is! Map) return null;
    final hash = json['hash'], from = json['from'], to = json['to'];
    final value = BigInt.tryParse('${json['value']}');
    if (hash is! String || !_hashPattern.hasMatch(hash)) return null;
    if (from is! String || !_addressPattern.hasMatch(from)) return null;
    if (to is! String || !_addressPattern.hasMatch(to)) return null;
    if (value == null || value <= BigInt.zero) return null;
    final ms = json['createdAt'];
    return ApprovalRequest(
      hash: hash.toLowerCase(),
      from: from,
      to: to,
      value: value,
      createdAt: ms is num ? DateTime.fromMillisecondsSinceEpoch(ms.toInt()) : DateTime.now(),
    );
  }
}

sealed class ServerMessage {
  static ServerMessage? parse(String raw) {
    final Object? json;
    try {
      json = jsonDecode(raw);
    } on FormatException {
      return null;
    }
    if (json is! Map) return null;
    switch (json['type']) {
      case 'joined' || 'presence':
        final peers = json['peers'];
        if (peers is! Map) return null;
        return Presence(web: (peers['web'] as num?)?.toInt() ?? 0, mobile: (peers['mobile'] as num?)?.toInt() ?? 0);
      case 'approval_request':
        final r = ApprovalRequest.tryParse(json['request']);
        return r == null ? null : IncomingRequest(r);
      case 'error':
        return ServerError('${json['message']}');
    }
    return null;
  }
}

class Presence extends ServerMessage {
  Presence({required this.web, required this.mobile});
  final int web;
  final int mobile;
}

class IncomingRequest extends ServerMessage {
  IncomingRequest(this.request);
  final ApprovalRequest request;
}

class ServerError extends ServerMessage {
  ServerError(this.message);
  final String message;
}

String joinMessage(String room) => jsonEncode({'type': 'join', 'room': room, 'role': 'mobile'});

String responseMessage(String hash, bool approved) =>
    jsonEncode({'type': 'approval_response', 'hash': hash, 'approved': approved});

/// 0x1234…abcd
String shortHash(String h, [int head = 6, int tail = 4]) =>
    h.length <= head + tail + 1 ? h : '${h.substring(0, head)}…${h.substring(h.length - tail)}';

/// 12345 → "12.345" (como la web, con puntos de miles).
String formatAmount(BigInt v) {
  final s = v.toString();
  final out = StringBuffer();
  for (var i = 0; i < s.length; i++) {
    if (i > 0 && (s.length - i) % 3 == 0) out.write('.');
    out.write(s[i]);
  }
  return out.toString();
}
