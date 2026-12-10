#!/usr/bin/env python3
"""Builds the GEX Android player's Java part: GexPlay (Google Play Games) with Google's Play Games
library and what it needs, shrunk with R8 into one classes.dex. Run by CI (players.yml).

    build.py <android.jar> <r8.jar> <out folder>

The libraries come from Google's Maven (and Maven Central), worked out from their POMs. Out:
classes.dex, gms_version.txt (the Play services version the manifest has to name) and
games_version.txt (the Play Games library's version, which it names too).
"""
import io, os, re, subprocess, sys, tempfile, urllib.request, zipfile
import xml.etree.ElementTree as ET

ROOT = ("com.google.android.gms", "play-services-games-v2", "22.1.0")
REPOS = ["https://dl.google.com/dl/android/maven2", "https://repo1.maven.org/maven2"]
NS = "{http://maven.apache.org/POM/4.0.0}"


def fetch(group, art, ver, ext):
    path = "%s/%s/%s/%s-%s.%s" % (group.replace(".", "/"), art, ver, art, ver, ext)
    for r in REPOS:
        try:
            with urllib.request.urlopen(r + "/" + path, timeout=60) as f:
                return f.read()
        except Exception:
            pass
    return None


def vkey(v):
    return [int(x) if x.isdigit() else -1 for x in re.split(r"[.\-]", v)]


def clean(v):
    # "[1.2.0]" or "1.2.0" (ranges: their lowest)
    return v.strip("[]()").split(",")[0].strip()


def resolve():
    want = {}
    todo = [ROOT]
    while todo:
        g, a, v = todo.pop()
        key = (g, a)
        if key in want and vkey(want[key]) >= vkey(v):
            continue
        want[key] = v
        pom = fetch(g, a, v, "pom")
        if pom is None:
            raise SystemExit("no POM for %s:%s:%s" % (g, a, v))
        root = ET.fromstring(pom)
        for d in root.iter(NS + "dependency"):
            scope = (d.findtext(NS + "scope") or "compile").strip()
            if scope not in ("compile", "runtime") or (d.findtext(NS + "optional") or "") == "true":
                continue
            dv = d.findtext(NS + "version")
            if not dv or "$" in dv:
                continue
            todo.append((d.findtext(NS + "groupId"), d.findtext(NS + "artifactId"), clean(dv)))
    return want


def main():
    android_jar, r8_jar, out = sys.argv[1:4]
    os.makedirs(out, exist_ok=True)
    here = os.path.dirname(os.path.abspath(__file__))
    with tempfile.TemporaryDirectory() as tmp:
        jars, rules, gms, games = [], [], None, ROOT[2]
        for (g, a), v in sorted(resolve().items()):
            aar = fetch(g, a, v, "aar")
            if aar is not None:
                z = zipfile.ZipFile(io.BytesIO(aar))
                for n in z.namelist():
                    if n == "classes.jar" or (n.startswith("libs/") and n.endswith(".jar")):
                        p = os.path.join(tmp, "%s-%s-%s" % (a, v, n.replace("/", "_")))
                        open(p, "wb").write(z.read(n))
                        jars.append(p)
                    elif n == "proguard.txt":
                        p = os.path.join(tmp, "%s-%s.pro" % (a, v))
                        open(p, "wb").write(z.read(n))
                        rules.append(p)
                    elif a == "play-services-basement" and n == "res/values/values.xml":
                        m = re.search(rb'name="google_play_services_version">(\d+)<', z.read(n))
                        gms = m and m.group(1).decode()
            else:
                jar = fetch(g, a, v, "jar")
                if jar is None:
                    raise SystemExit("no library for %s:%s:%s" % (g, a, v))
                p = os.path.join(tmp, "%s-%s.jar" % (a, v))
                open(p, "wb").write(jar)
                jars.append(p)
            print("  %s:%s:%s" % (g, a, v))
        if not gms:
            raise SystemExit("couldn't find the Play services version")
        classes = os.path.join(tmp, "classes")
        os.makedirs(classes)
        subprocess.check_call(["javac", "--release", "11", "-nowarn", "-cp", os.pathsep.join([android_jar] + jars), "-d", classes, os.path.join(here, "gex", "GexPlay.java")])
        own = os.path.join(tmp, "gexplay.jar")
        with zipfile.ZipFile(own, "w") as z:
            for d, _, files in os.walk(classes):
                for f in files:
                    full = os.path.join(d, f)
                    z.write(full, os.path.relpath(full, classes))
        keep = os.path.join(tmp, "keep.pro")
        # GexPlay, and the activities Play Games and Play services open by name (Export puts them
        # in the manifest).
        open(keep, "w").write("-keep class gex.GexPlay { public static *; }\n"
                              "-keep class com.google.android.gms.common.api.GoogleApiActivity { *; }\n"
                              "-keep class com.google.android.gms.games.internal.v2.resolution.GamesResolutionActivity { *; }\n"
                              "-dontobfuscate\n-dontoptimize\n-dontwarn **\n-ignorewarnings\n")
        # Shrunk only, not optimized: some of what the library uses isn't here (it's only reached
        # on paths a game doesn't take), and R8's optimizing on a half-known class tree made
        # wrong calls (a Fragment method from GexPlay.start).
        cmd = ["java", "-cp", r8_jar, "com.android.tools.r8.R8", "--release", "--pg-compat", "--min-api", "26", "--lib", android_jar, "--output", out, "--pg-conf", keep]
        for r in rules:
            cmd += ["--pg-conf", r]
        subprocess.check_call(cmd + [own] + jars)
        open(os.path.join(out, "gms_version.txt"), "w").write(gms)
        open(os.path.join(out, "games_version.txt"), "w").write(games)
        # Only what Export takes.
        for n in os.listdir(out):
            if n not in ("classes.dex", "gms_version.txt", "games_version.txt"):
                p = os.path.join(out, n)
                subprocess.call(["rm", "-rf", p])
        print("classes.dex: %d bytes, Play services %s" % (os.path.getsize(os.path.join(out, "classes.dex")), gms))


if __name__ == "__main__":
    main()
