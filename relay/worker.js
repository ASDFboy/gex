// GEX relay: lets GEX editors (in the browser or on a computer) work together without opening a
// port. A host connects to /room/<room>?role=host, joiners to /room/<room>?role=join; the relay
// passes bytes between them and nothing else. What it carries is already encrypted by GEX with
// keys from the invite code, so the relay can't read or change it.
//
// To the host, each WebSocket message is [kind, joiner id (u32 little-endian), bytes]:
// kind 1 = a joiner came (bytes: their IP), 2 = bytes, 3 = the joiner left. The host sends
// kinds 2 (bytes for that joiner) and 3 (send them away). A joiner's messages are just bytes.
// Close codes: 4404 no host in that room, 4409 the room already has a host.
//
// One Durable Object per room, using WebSocket hibernation: a quiet room costs nothing.

const ROOM = /^\/room\/([0-9a-f]{16,64})$/;

export default {
  async fetch(req, env) {
    const m = ROOM.exec(new URL(req.url).pathname);
    if (!m) return new Response("GEX relay\n", { headers: { "content-type": "text/plain" } });
    if (req.headers.get("Upgrade") !== "websocket") return new Response("a WebSocket is needed here\n", { status: 426 });
    return env.ROOMS.get(env.ROOMS.idFromName(m[1])).fetch(req);
  },
};

const msg = (kind, id, bytes) => {
  const b = new Uint8Array(5 + (bytes ? bytes.byteLength : 0));
  b[0] = kind;
  new DataView(b.buffer).setUint32(1, id, true);
  if (bytes) b.set(new Uint8Array(bytes), 5);
  return b;
};

export class Room {
  constructor(state) {
    this.state = state;
  }

  host() {
    return this.state.getWebSockets("host")[0];
  }

  joiner(id) {
    return this.state.getWebSockets("j" + id)[0];
  }

  async fetch(req) {
    const role = new URL(req.url).searchParams.get("role");
    const [client, server] = Object.values(new WebSocketPair());
    if (role === "host") {
      if (this.host()) return this.refuse(client, server, 4409, "room taken");
      this.state.acceptWebSocket(server, ["host"]);
    } else {
      const host = this.host();
      if (!host) return this.refuse(client, server, 4404, "nobody is sharing here");
      const id = crypto.getRandomValues(new Uint32Array(1))[0];
      this.state.acceptWebSocket(server, ["joiner", "j" + id]);
      server.serializeAttachment({ id });
      const ip = new TextEncoder().encode(req.headers.get("CF-Connecting-IP") || "");
      host.send(msg(1, id, ip));
    }
    return new Response(null, { status: 101, webSocket: client });
  }

  // Answered as a WebSocket and closed at once, so the client gets the reason.
  refuse(client, server, code, reason) {
    server.accept();
    server.close(code, reason);
    return new Response(null, { status: 101, webSocket: client });
  }

  webSocketMessage(ws, data) {
    if (typeof data === "string") return;
    const att = ws.deserializeAttachment();
    if (att && att.id !== undefined) {
      const host = this.host();
      if (host) host.send(msg(2, att.id, data));
      else ws.close(4404, "the host left");
      return;
    }
    // From the host.
    if (data.byteLength < 5) return;
    const v = new DataView(data);
    const kind = v.getUint8(0), id = v.getUint32(1, true);
    const j = this.joiner(id);
    if (!j) {
      if (kind === 2) ws.send(msg(3, id));
      return;
    }
    if (kind === 2) j.send(data.slice(5));
    else if (kind === 3) j.close(1000, "sent away");
  }

  webSocketClose(ws, code, reason) {
    this.gone(ws);
  }

  webSocketError(ws) {
    this.gone(ws);
  }

  gone(ws) {
    const att = ws.deserializeAttachment();
    if (att && att.id !== undefined) {
      const host = this.host();
      if (host) try { host.send(msg(3, att.id)); } catch (e) {}
    } else {
      for (const j of this.state.getWebSockets("joiner")) try { j.close(4404, "the host left"); } catch (e) {}
    }
    try { ws.close(1000, "bye"); } catch (e) {}
  }
}
