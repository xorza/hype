#!/usr/bin/env python3
"""Has `hype.http` speak with Go, curl and nginx, as a client and as a server, with TLS and without.

    tests/http/connect.py <hype> <folder> [--without-nginx]

`<hype>` is the compiler and `<folder>` where what is built is kept. It needs Go, curl, OpenSSL 3 and nginx. nginx is no end by itself: it
passes on to `hype.http` what it is asked, so it is the client of one and the server of the other.
"""

import argparse
import dataclasses
import pathlib
import signal
import socket
import subprocess
import sys
import tempfile
import time
from concurrent.futures import ThreadPoolExecutor

HERE = pathlib.Path(__file__).resolve().parent
TIMEOUT_SECONDS = 30

HELLO = "hello\n"
# More than goes over in one piece, and than is held of it before it is read.
LONG = "".join(f"{number:07}\n" for number in range(400_000))

NGINX = """
daemon off;
worker_processes 1;
pid {home}/pid;
error_log stderr error;
events {{ }}
http {{
    access_log off;
    client_max_body_size 10m;
    client_body_temp_path {home}/body;
    proxy_temp_path {home}/proxy;
    fastcgi_temp_path {home}/fastcgi;
    uwsgi_temp_path {home}/uwsgi;
    scgi_temp_path {home}/scgi;
    ssl_certificate {certificate};
    ssl_certificate_key {key};
    upstream behind {{ server 127.0.0.1:{behind}; keepalive 8; }}
    server {{
        listen 127.0.0.1:{port} {tls};
        location / {{
            proxy_pass {scheme}://behind;
            proxy_http_version 1.1;
            proxy_set_header connection "";
            proxy_request_buffering off;
            proxy_ssl_trusted_certificate {authority};
            proxy_ssl_verify on;
            proxy_ssl_name localhost;
        }}
    }}
}}
"""


def openssl(*words):
    subprocess.run(["openssl", *map(str, words)], check=True, capture_output=True)


def make_certificates(folder):
    """An authority, and by it a certificate of this machine, which a server and a client show."""
    ec = ["-algorithm", "EC", "-pkeyopt", "ec_paramgen_curve:P-256"]
    for name in ["authority", "end"]:
        openssl("genpkey", *ec, "-out", folder / f"{name}-key")
    of_ca = ["-subj", "/CN=authority", "-addext", "basicConstraints=critical,CA:TRUE"]
    openssl("req", "-x509", "-new", "-key", folder / "authority-key", "-days", "30", *of_ca, "-out", folder / "authority")
    openssl("x509", "-in", folder / "authority", "-outform", "DER", "-out", folder / "authority.der")
    (folder / "extensions").write_text("subjectAltName = IP:127.0.0.1, DNS:localhost\n")
    openssl("req", "-new", "-key", folder / "end-key", "-subj", "/CN=end", "-out", folder / "request")
    by = ["-CA", folder / "authority", "-CAkey", folder / "authority-key", "-extfile", folder / "extensions"]
    openssl("x509", "-req", "-in", folder / "request", *by, "-days", "30", "-out", folder / "end")


@dataclasses.dataclass(frozen=True)
class Case:
    """What a client asks, and what is answered."""

    title: str
    path: str
    # What comes back for each request.
    body: str
    status: int = 200
    method: str = "GET"
    way: str = "whole"
    text: str = ""
    count: int = 1
    at_once: int = 1
    # curl is told beside what is below.
    options: tuple[str, ...] = ()
    # The clients that can ask it, if not all.
    clients: tuple[str, ...] = ("hype", "go", "curl")


def cases():
    yield Case("a line", "/hello", HELLO)
    yield Case("a line of 1.0", "/hello", HELLO, options=("-0",), clients=("curl",))
    yield Case("the start of an answer alone", "/hello", "", method="HEAD")
    yield Case("nothing", "/none", "", status=404)
    yield Case("a redirect", "/redirect", HELLO, options=("-L",))
    yield Case("one connection", "/hello", HELLO, count=20)
    yield Case("many connections", "/hello", HELLO, count=200, at_once=20)
    for way in ["whole", "known", "unknown"]:
        # curl sends the input once.
        clients = ("hype", "go") if way == "unknown" else ("hype", "go", "curl")
        # A whole body is out before its answer is read, so the server that gives it back reads all of it first.
        path = "/back" if way == "whole" else "/echo"
        yield Case(f"a body, {way}", path, HELLO, method="POST", way=way, text=HELLO, count=3, clients=clients)
        yield Case(f"an empty body, {way}", path, "", method="POST", way=way)
        yield Case(f"a long body, {way}", path, LONG, method="POST", way=way, text=LONG)
    yield Case("long bodies at once", "/back", LONG, method="POST", text=LONG, count=8, at_once=4, clients=("hype", "go"))


def client_command(name, case, url, folder):
    if name != "curl":
        program = [folder / "client"] if name == "hype" else [folder / "peer", "client"]
        end = [folder / "authority.der", folder / "end", folder / "end-key"]
        return [*program, *end, case.way, str(case.count), str(case.at_once), case.method, url]
    command = ["curl", "-sS", "--http1.1", "--cacert", folder / "authority", "--cert", folder / "end", "--key", folder / "end-key"]
    command += {"GET": [], "HEAD": ["-I", "-o", "/dev/null"], "POST": ["-X", "POST"]}[case.method]
    if case.method == "POST":
        # By a file curl does not know the length of what it sends.
        command += ["-T", "-"] if case.way == "unknown" else ["--data-binary", "@-"]
    if case.at_once > 1:
        command += ["--parallel", "--parallel-max", str(case.at_once)]
    return [*command, *case.options, "-w", "%{stderr}%{http_code}\\n", *[url] * case.count]


def wrong_of(name, server, case, url, folder):
    """What went wrong, and nothing where it is as it is to be."""
    try:
        ran = subprocess.run(client_command(name, case, url, folder), input=case.text, capture_output=True, text=True, timeout=TIMEOUT_SECONDS)
    except subprocess.TimeoutExpired:
        return "it did not end"
    if name == "curl":
        # It says the status beside what came.
        expected = (case.body * case.count, f"{case.status}\n" * case.count)
    else:
        # nginx passes no trailers on to a client that did not ask for them.
        has_sum = case.path == "/echo" and server != "nginx"
        sum = len(case.body) if has_sum else "-"
        expected = (f"{case.status} {sum}\n{case.body}\n" * case.count, "")
    if ran.returncode == 0 and (ran.stdout, ran.stderr) == expected:
        return None
    return f"status {ran.returncode}, {ran.stdout[:200]!r}, {ran.stderr[:400]!r}"


def wrong_of_who(name, url, folder, has_certificate):
    """The server is to see one connection, and who the client is where it asks for that. Some show who vouches for them too."""
    case = Case("", "/who", "", count=3)
    ran = subprocess.run(client_command(name, case, url, folder), input="", capture_output=True, text=True, timeout=TIMEOUT_SECONDS)
    told = {line for line in ran.stdout.splitlines() if line and line != "200 -"}
    if ran.returncode == 0 and len(told) == 1 and (told.pop().split()[1] != "0") == has_certificate:
        return None
    return f"status {ran.returncode}, {ran.stdout!r}, {ran.stderr!r}"


class Server:
    """A program that answers until it is told to stop."""

    def __init__(self, command, port=None):
        """Where no port is given, the program says one in its first line."""
        self.process = subprocess.Popen(command, stdout=subprocess.PIPE, stderr=subprocess.PIPE, stdin=subprocess.DEVNULL, text=True)
        self.port = port or self.process.stdout.readline().strip()
        if not str(self.port).isdecimal():
            raise RuntimeError(f"no server: {command}: {self.process.communicate()}")

    def wrong_of_end(self):
        self.process.send_signal(signal.SIGTERM)
        try:
            _, errors = self.process.communicate(timeout=TIMEOUT_SECONDS)
        except subprocess.TimeoutExpired:
            self.process.kill()
            return "it does not stop"
        return None if self.process.returncode == 0 and not errors else f"status {self.process.returncode}, {errors[:600]!r}"


def start_nginx(behind, scheme, folder):
    """nginx passes on to the port `behind`, by the scheme that it is asked by."""
    home = pathlib.Path(tempfile.mkdtemp(prefix="nginx-", dir=folder))
    with socket.create_server(("127.0.0.1", 0)) as free:
        port = free.getsockname()[1]
    files = {"certificate": folder / "end", "key": folder / "end-key", "authority": folder / "authority"}
    tls = "ssl" if scheme == "https" else ""
    (home / "conf").write_text(NGINX.format(home=home, behind=behind, port=port, scheme=scheme, tls=tls, **files))
    nginx = Server(["nginx", "-e", "stderr", "-p", home, "-c", home / "conf"], port)
    until = time.monotonic() + TIMEOUT_SECONDS
    while nginx.process.poll() is None and time.monotonic() < until:
        try:
            socket.create_connection(("127.0.0.1", port)).close()
            return nginx
        except ConnectionRefusedError:
            time.sleep(0.05)
    nginx.process.kill()
    raise RuntimeError(f"no nginx: {nginx.process.communicate()}")


def server_command(name, is_tls, asks, folder):
    program = [folder / "server"] if name == "hype" else [folder / "peer", "server"]
    files = [folder / "end", folder / "end-key"] if is_tls else ["", ""]
    return [*program, *files, folder / "authority.der" if asks else ""]


def held(client, server, scheme, folder):
    """Holds a client and a server to every case, and gives what came of each."""
    is_tls = scheme == "https"
    # nginx shows no certificate to who is behind it, and the clients show theirs to whoever asks.
    asks = is_tls and server != "nginx"
    behind = Server(server_command("hype" if server == "nginx" else server, is_tls, asks, folder))
    front = start_nginx(behind.port, scheme, folder) if server == "nginx" else None
    url = f"{scheme}://127.0.0.1:{front.port if front else behind.port}"
    for case in cases():
        if client in case.clients:
            yield case.title, wrong_of(client, server, case, url + case.path, folder)
    if front:
        yield "the end of nginx", front.wrong_of_end()
    else:
        yield "who it is", wrong_of_who(client, url + "/who", folder, asks)
    yield "the end of the server", behind.wrong_of_end()


def main():
    arguments = argparse.ArgumentParser()
    arguments.add_argument("hype", type=pathlib.Path)
    arguments.add_argument("folder", type=pathlib.Path)
    arguments.add_argument("--without-nginx", action="store_true")
    given = arguments.parse_args()
    folder = given.folder.resolve()
    folder.mkdir(parents=True, exist_ok=True)

    for end in ["client", "server"]:
        subprocess.run([given.hype.resolve(), "build", HERE / end, "--output", folder / end], check=True)
    subprocess.run(["go", "build", "-o", folder / "peer", "."], cwd=HERE / "peer", check=True)
    make_certificates(folder)

    pairs = [("hype", "hype"), ("hype", "go"), ("go", "hype"), ("curl", "hype")]
    if not given.without_nginx:
        pairs.append(("hype", "nginx"))
    talks = [(*pair, scheme) for pair in pairs for scheme in ["http", "https"]]
    with ThreadPoolExecutor(max_workers=len(talks)) as pool:
        results = list(pool.map(lambda talk: list(held(*talk, folder)), talks))
    wrong = 0
    for (client, server, scheme), result in zip(talks, results):
        for title, what in result:
            if what:
                wrong += 1
                print(f"{client} to {server} by {scheme}, {title}: {what}")
    print(f"{sum(map(len, results))} cases, {wrong} wrong")
    return 1 if wrong else 0


if __name__ == "__main__":
    sys.exit(main())
