# GEX relay

Lets GEX editors work together over the internet with no port to open, and is the only way the
browser editor can work together at all. Both sides connect out to it; it passes bytes between
them and keeps nothing. What it carries is already encrypted by GEX (keys from the invite code).

It's a Cloudflare Worker with one Durable Object per session (free plan is enough; a quiet
session costs nothing, thanks to WebSocket hibernation). GEX uses `wss://relay.ogb2.net`
(`collab/relay.rs`, `RELAY`).

Deploy (once, and again after changing worker.js), in this folder:

    npx wrangler login
    npx wrangler deploy

`wrangler.toml` puts it on relay.ogb2.net (the domain must be on the same Cloudflare account).

Test locally: `npx wrangler dev --local --port 8787`, then
`GEX_RELAY=ws://127.0.0.1:8787 cargo test --release -p gex-editor --bin gex through_the_relay`
(in the browser editor: localStorage `gex-relay` = `ws://127.0.0.1:8787`).
