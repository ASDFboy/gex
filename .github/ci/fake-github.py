# A tiny fake of GitHub's REST API (git data) for testing GEX's browser sync (token "testtoken").
#   python3 fake-github.py <port> [seconds each answer waits, like the real one over the internet]
import json, hashlib, base64, sys, time
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer
blobs, trees, commits, refs, repos = {}, {}, {}, {}, {}
def sha(b): return hashlib.sha1(b).hexdigest()
def mkblob(data):
    s = sha(b"blob %d\0" % len(data) + data); blobs[s] = data; return s
def mktree(files):  # path->blobsha
    s = sha(json.dumps(sorted(files.items())).encode()); trees[s] = dict(files); return s
def mkcommit(tree, parents, msg):
    s = sha(json.dumps([tree, parents, msg, time.time()]).encode())
    commits[s] = {"tree": tree, "parents": parents, "msg": msg, "date": time.strftime("%Y-%m-%dT%H:%M:%SZ", time.gmtime())}; return s
class H(BaseHTTPRequestHandler):
    def cors(self):
        self.send_header("Access-Control-Allow-Origin", "*")
        self.send_header("Access-Control-Allow-Headers", "*")
        self.send_header("Access-Control-Allow-Methods", "GET,POST,PUT,PATCH,DELETE")
    def do_OPTIONS(self):
        self.send_response(204); self.cors(); self.end_headers()
    def out(self, code, v):
        b = json.dumps(v).encode(); self.send_response(code); self.cors()
        self.send_header("Content-Type", "application/json"); self.send_header("Content-Length", str(len(b))); self.end_headers(); self.wfile.write(b)
    def body(self):
        n = int(self.headers.get("Content-Length") or 0); return json.loads(self.rfile.read(n) or b"null")
    def handle_any(self, m):
        if self.headers.get("Authorization") != "Bearer testtoken": return self.out(401, {"message": "Bad credentials"})
        p = self.path.split("?")[0].strip("/").split("/")
        if p == ["user"]: return self.out(200, {"login": "tester", "id": 7})
        if p == ["user", "repos"] and m == "POST":
            n = self.body()["name"]; repos[n] = {"topics": []}; return self.out(201, {"name": n})
        if p == ["user", "repos"]: return self.out(200, [{"name": n, "owner": {"login": "tester"}, "topics": r["topics"], "pushed_at": "2026-12-11T00:00:00Z"} for n, r in repos.items()])
        if p[0] != "repos" or p[2] not in repos: return self.out(404, {"message": "Not Found"})
        repo, rest = p[2], p[3:]
        if rest == ["topics"]: repos[repo]["topics"] = self.body()["names"]; return self.out(200, {})
        if rest == []: return self.out(200, {"size": 1 if repo in refs else 0})
        if rest[:2] == ["contents", ".gitignore"] and m == "PUT":
            b = self.body(); t = mktree({".gitignore": mkblob(base64.b64decode(b["content"]))}); refs[repo] = mkcommit(t, [], b["message"]); return self.out(201, {})
        if rest[:3] == ["git", "ref", "heads"]:
            if repo not in refs: return self.out(409, {"message": "Git Repository is empty."})
            return self.out(200, {"object": {"sha": refs[repo]}})
        if rest[:3] == ["git", "refs", "heads"] and m == "PATCH":
            b = self.body(); new = b["sha"]
            if refs.get(repo) not in commits[new]["parents"]: return self.out(422, {"message": "Update is not a fast forward"})
            refs[repo] = new; return self.out(200, {"object": {"sha": new}})
        if rest[:2] == ["git", "commits"] and m == "POST":
            b = self.body(); return self.out(201, {"sha": mkcommit(b["tree"], b["parents"], b["message"])})
        if rest[:2] == ["git", "commits"]:
            c = commits[rest[2]]; return self.out(200, {"tree": {"sha": c["tree"]}, "committer": {"date": c["date"]}})
        if rest[:2] == ["git", "trees"] and m == "POST":
            b = self.body(); files = dict(trees.get(b.get("base_tree"), {}))
            for e in b["tree"]:
                if e["sha"] is None: files.pop(e["path"], None)
                else: files[e["path"]] = e["sha"]
            return self.out(201, {"sha": mktree(files)})
        if rest[:2] == ["git", "trees"]:
            return self.out(200, {"truncated": False, "tree": [{"path": k, "type": "blob", "sha": v} for k, v in trees[rest[2]].items()]})
        if rest[:2] == ["git", "blobs"] and m == "POST":
            b = self.body(); return self.out(201, {"sha": mkblob(base64.b64decode(b["content"]))})
        if rest[:2] == ["git", "blobs"]:
            return self.out(200, {"content": base64.b64encode(blobs[rest[2]]).decode(), "encoding": "base64"})
        return self.out(404, {"message": "no route " + "/".join(rest)})
    def do_GET(self): self.handle_any("GET")
    def do_POST(self): self.handle_any("POST")
    def do_PUT(self): self.handle_any("PUT")
    def do_PATCH(self): self.handle_any("PATCH")
    def log_message(self, *a): pass
# Test hooks: /_dump (tree of each repo), /_edit?repo=..&path=..&text=.. (another computer's change)
orig = H.handle_any
STATS = {"blob_gets": 0}
DELAY = float(sys.argv[2]) if len(sys.argv) > 2 else 0
def hooked(self, m):
    if DELAY and not self.path.startswith("/_"): time.sleep(DELAY)
    if m == "GET" and "/git/blobs/" in self.path: STATS["blob_gets"] += 1
    from urllib.parse import urlparse, parse_qs
    u = urlparse(self.path)
    if u.path == "/_seed" and m == "POST":
        # A GEX project already on GitHub: {"repo": name, "files": {path: base64}}.
        b = self.body(); r = b["repo"]; repos[r] = {"topics": ["gex-project"]}
        t = mktree({k: mkblob(base64.b64decode(v)) for k, v in b["files"].items()})
        refs[r] = mkcommit(t, [], "seeded"); return self.out(200, {"files": len(b["files"])})
    if u.path == "/_stats":
        return self.out(200, {"blob_gets": STATS["blob_gets"]})
    if u.path == "/_dump":
        return self.out(200, {r: {k: blobs[v].decode("latin1")[:80] for k, v in trees[commits[refs[r]]["tree"]].items()} for r in refs})
    if u.path == "/_edit":
        q = {k: v[0] for k, v in parse_qs(u.query).items()}; r = q["repo"]
        files = dict(trees[commits[refs[r]]["tree"]]); files[q["path"]] = mkblob(q["text"].encode())
        refs[r] = mkcommit(mktree(files), [refs[r]], "other computer"); return self.out(200, {})
    return orig(self, m)
H.handle_any = hooked
ThreadingHTTPServer(("127.0.0.1", int(sys.argv[1])), H).serve_forever()
