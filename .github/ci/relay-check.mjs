// The live relay works: a host and a joiner in a new room swap bytes both ways, a second host
// is turned away (4409), and an empty room says nobody is there (4404). Usage: node relay-check.mjs wss://relay.ogb2.net
const base = process.argv[2] || "wss://relay.ogb2.net";
const room = [...crypto.getRandomValues(new Uint8Array(10))].map(b => b.toString(16).padStart(2, "0")).join("");
const open = (role, r = room) => new Promise((ok, bad) => {
  const ws = new WebSocket(`${base}/room/${r}?role=${role}`);
  ws.binaryType = "arraybuffer";
  ws.msgs = []; ws.waiters = [];
  ws.onmessage = e => { const m = new Uint8Array(e.data); const w = ws.waiters.shift(); w ? w(m) : ws.msgs.push(m); };
  ws.onopen = () => ok(ws);
  ws.onclose = e => { ws.closed = e.code; ws.waiters.splice(0).forEach(w => w(null)); bad && bad(new Error(`${role} closed ${e.code}`)); };
  ws.next = () => ws.msgs.length ? Promise.resolve(ws.msgs.shift()) : new Promise(w => ws.waiters.push(w));
});
const closed = ws => new Promise(ok => { if (ws.closed) ok(ws.closed); else ws.addEventListener("close", e => ok(e.code)); });
const fail = m => { console.error("FAIL: " + m); process.exit(1); };
setTimeout(() => fail("timed out"), 30000);
const host = await open("host");
const join = await open("join");
const hello = await host.next();
if (!hello || hello[0] !== 1) fail("the host wasn't told a joiner came");
const id = hello.slice(1, 5);
join.send(new Uint8Array([7, 8, 9]));
const up = await host.next();
if (!up || up[0] !== 2 || up.slice(5).join() !== "7,8,9") fail("joiner to host");
host.send(new Uint8Array([2, ...id, 4, 5, 6]));
const down = await join.next();
if (!down || down.join() !== "4,5,6") fail("host to joiner");
const second = new WebSocket(`${base}/room/${room}?role=host`);
if (await closed(second) !== 4409) fail("a second host wasn't turned away");
const empty = new WebSocket(`${base}/room/00000000000000000000?role=join`);
if (await closed(empty) !== 4404) fail("an empty room didn't say so");
host.onclose = join.onclose = null; host.close(); join.close();
console.log("relay OK: bytes both ways, room taken 4409, empty room 4404");
process.exit(0);
