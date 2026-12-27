#!/usr/bin/env python3
"""Has `hype.http` speak with Go, curl and nginx, as a client and as a server, without TLS, and with it by HTTP/1.1 and by HTTP/2.

    library/http/tests/connect.py <hype> <folder> [--without-nginx]

`<hype>` is the compiler and `<folder>` where what is built is kept. It needs Go, curl, OpenSSL 3 and nginx. nginx is no end by itself: it
passes on to `hype.http` what it is asked, so it is the client of one and the server of the other.
"""

import argparse
import contextlib
import dataclasses
import itertools
import os
import pathlib
import socket
import subprocess
import sys
import tempfile
import time
from concurrent.futures import ThreadPoolExecutor

HERE = pathlib.Path(__file__).resolve().parent
sys.path.insert(0, str(HERE.parents[2] / "tests/peers"))

import peers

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
        http2 {http2};
        if ($server_protocol != "{protocol}") {{ return 505; }}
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


def build(hype, programs, folder):
    for name in programs:
        peers.build(hype, HERE / "connect" / name, folder / name)


def make_certificates(folder):
    """An authority, and by it a certificate of this machine, which a server and a client show."""
    authority, key = folder / "authority", folder / "authority-key"
    for name in ["authority", "end"]:
        peers.make_key(folder / f"{name}-key", "p256")
    peers.make_authority(authority, key)
    peers.openssl("x509", "-in", authority, "-outform", "DER", "-out", folder / "authority.der")
    peers.make_certificate(folder / "end", folder / "end-key", authority, key, "IP:127.0.0.1, DNS:localhost")


@dataclasses.dataclass(frozen=True)
class Talk:
    """Two ends, and what they speak. `hype.http` alone chooses HTTP/2 wherever there is TLS, so the other end states the version."""

    client: str
    server: str
    scheme: str
    version: int

    def __str__(self):
        return f"{self.client} to {self.server} by {self.scheme} of {self.version}"

    def env(self):
        return {**os.environ, "HTTP_VERSION": str(self.version)}


def talks(with_nginx):
    pairs = [("hype", "hype"), ("hype", "go"), ("go", "hype"), ("curl", "hype")]
    if with_nginx:
        # It asks who is behind it by HTTP/1.1.
        pairs.append(("hype", "nginx"))
    for client, server in pairs:
        yield Talk(client, server, "http", 1)
        if (client, server) != ("hype", "hype"):
            yield Talk(client, server, "https", 1)
        yield Talk(client, server, "https", 2)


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
    # Whether the client asks for what is packed and unpacks it, as Go's does unasked.
    unpacks: bool = False
    # Where `LONG` is got between the head of the answer and its body, and said before it.
    beside: str = ""
    # The clients that can ask it, if not all.
    clients: tuple[str, ...] = ("hype", "go", "curl")
    # The versions it is asked by, if not all.
    versions: tuple[int, ...] = (1, 2)


def cases():
    yield Case("a line", "/hello", HELLO)
    yield Case("a line of 1.0", "/hello", HELLO, options=("-0",), clients=("curl",))
    yield Case("the start of an answer alone", "/hello", "", method="HEAD")
    yield Case("nothing", "/none", "", status=404)
    yield Case("a redirect", "/redirect", HELLO, options=("-L",))
    yield Case("a packed body", "/packed", LONG, options=("--compressed", "-H", "accept-encoding: gzip"), unpacks=True, count=3)
    yield Case("a packed body that nobody asks for", "/packed", "", status=406, clients=("hype", "curl"))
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
    # More than any end takes of one answer before it is read, and the one beside it is long enough to wait for ever where that holds up the connection.
    late = LONG * 2
    yield Case("an answer read late", "/back", late, method="POST", way="known", text=late, beside="/long", clients=("hype", "go"), versions=(2,))
    yield Case("long bodies at once", "/back", LONG, method="POST", text=LONG, count=8, at_once=4, clients=("hype", "go"))


def client_command(talk, case, base, folder):
    url = base + case.path
    beside = base + case.beside if case.beside else ""
    if talk.client != "curl":
        end = [folder / "authority.der", folder / "end", folder / "end-key"]
        if talk.client == "go":
            return [folder / "peer", "client", *end, case.way, str(case.count), str(case.at_once), case.method, url, beside]
        files = zip(["--trusted", "--certificate", "--key"], end)
        options = ["--body", case.way, "--count", str(case.count), "--at-once", str(case.at_once)]
        if case.unpacks:
            options.append("--unpack")
        if beside:
            options += ["--beside", beside]
        return [folder / "client", *itertools.chain(*files), *options, case.method, url]
    command = ["curl", "-sS", "--http2" if talk.version == 2 else "--http1.1", "--cacert", folder / "authority", "--cert", folder / "end", "--key", folder / "end-key"]
    command += {"GET": [], "HEAD": ["-I", "-o", "/dev/null"], "POST": ["-X", "POST"]}[case.method]
    if case.method == "POST":
        # By a file curl does not know the length of what it sends.
        command += ["-T", "-"] if case.way == "unknown" else ["--data-binary", "@-"]
    if case.at_once > 1:
        command += ["--parallel", "--parallel-max", str(case.at_once)]
    return [*command, *case.options, "-w", "%{stderr}%{http_code} %{http_version}\\n", *[url] * case.count]


def wrong_of(talk, case, base, folder):
    """What went wrong, and nothing where it is as it is to be."""
    ran = peers.run(client_command(talk, case, base, folder), case.text, talk.env())
    if talk.client == "curl":
        # It says the status and the version of the answer beside what came. One to a request of 1.0 is of 1.1.
        version = "1.1" if talk.version == 1 or "-0" in case.options else "2"
        expected = (case.body * case.count, f"{case.status} {version}\n" * case.count)
    else:
        # nginx passes no trailers on to a client that did not ask for them.
        has_sum = case.path == "/echo" and talk.server != "nginx"
        sum = len(case.body) if has_sum else "-"
        beside = f"200 -\n{LONG}\n" if case.beside else ""
        expected = ((beside + f"{case.status} {sum}\n{case.body}\n") * case.count, "")
    return None if ran == peers.Ended(0, *expected) else str(ran)


def wrong_of_who(talk, base, folder, has_certificate):
    """The server is to see one connection, and who the client is where it asks for that. Some show who vouches for them too."""
    case = Case("", "/who", "", count=3)
    ran = peers.run(client_command(talk, case, base, folder), env=talk.env())
    told = {line for line in ran.output.splitlines() if line and line != "200 -"}
    if ran.status == 0 and len(told) == 1 and (told.pop().split()[1] != "0") == has_certificate:
        return None
    return str(ran)


def wrong_of_end(server):
    """What went wrong with a server that is asked to end."""
    ended = server.stopped()
    return None if ended.status == 0 and not ended.errors else str(ended)


def nginx_command(behind, talk, folder):
    """nginx on a port that is free now, which passes on to the port `behind`, by the scheme that it is asked by."""
    home = pathlib.Path(tempfile.mkdtemp(prefix="nginx-", dir=folder))
    with socket.create_server(("127.0.0.1", 0)) as free:
        port = free.getsockname()[1]
    files = {"certificate": folder / "end", "key": folder / "end-key", "authority": folder / "authority"}
    tls = "ssl" if talk.scheme == "https" else ""
    http2 = "on" if talk.version == 2 else "off"
    protocol = "HTTP/2.0" if talk.version == 2 else "HTTP/1.1"
    (home / "conf").write_text(NGINX.format(home=home, behind=behind, port=port, scheme=talk.scheme, tls=tls, http2=http2, protocol=protocol, **files))
    return ["nginx", "-e", "stderr", "-p", home, "-c", home / "conf"], port


def is_listened_to(port, program):
    """Whether the program comes to listen on a port, which it does not say."""
    until = time.monotonic() + peers.PORT_SECONDS
    while program.process.poll() is None and time.monotonic() < until:
        try:
            socket.create_connection(("127.0.0.1", port)).close()
            return True
        except ConnectionRefusedError:
            time.sleep(0.05)
    return False


@contextlib.contextmanager
def nginx_before(behind, talk, folder):
    """nginx and its port, which is `None` where it does not come to listen."""
    for is_last in [False, False, True]:
        command, port = nginx_command(behind, talk, folder)
        with peers.Program(command) as nginx:
            if is_listened_to(port, nginx):
                yield nginx, port
                return
            # Another program may have taken the port since it was free.
            if is_last or "Address already in use" not in nginx.stopped().errors:
                yield nginx, None
                return


def server_command(name, is_tls, asks, folder):
    if name == "go":
        files = [folder / "end", folder / "end-key"] if is_tls else ["", ""]
        return [folder / "peer", "server", *files, folder / "authority.der" if asks else ""]
    files = ["--certificate", folder / "end", "--key", folder / "end-key"] if is_tls else []
    return [folder / "server", *files, *(["--trusted", folder / "authority.der"] if asks else [])]


def held(talk, folder):
    """Holds a client and a server to every case, and gives what came of each."""
    is_tls = talk.scheme == "https"
    # nginx shows no certificate to who is behind it, and the clients show theirs to whoever asks.
    asks = is_tls and talk.server != "nginx"
    name = "hype" if talk.server == "nginx" else talk.server
    with peers.Program(server_command(name, is_tls, asks, folder), says_port=True, env=talk.env()) as server:
        if server.port is None:
            yield "the port of the server", str(server.ended())
            return
        if talk.server == "nginx":
            with nginx_before(server.port, talk, folder) as (nginx, port):
                if port is None:
                    yield "the port of nginx", str(nginx.stopped())
                else:
                    yield from held_to_cases(talk, port, folder)
                    yield "the end of nginx", wrong_of_end(nginx)
        else:
            yield from held_to_cases(talk, server.port, folder)
            yield "who it is", wrong_of_who(talk, f"{talk.scheme}://127.0.0.1:{server.port}", folder, asks)
        yield "the end of the server", wrong_of_end(server)


def held_to_cases(talk, port, folder):
    base = f"{talk.scheme}://127.0.0.1:{port}"
    for case in cases():
        if talk.client in case.clients and talk.version in case.versions:
            # nginx sends no more of a body that it had to wait with once the answer has begun
            # (`ngx_http_upstream_send_request_handler`), so a long one is read whole before it is given back.
            if talk.server == "nginx" and case.text == LONG:
                case = dataclasses.replace(case, path="/back")
            yield case.title, wrong_of(talk, case, base, folder)


def main():
    arguments = argparse.ArgumentParser()
    arguments.add_argument("hype", type=pathlib.Path)
    arguments.add_argument("folder", type=pathlib.Path)
    arguments.add_argument("--without-nginx", action="store_true")
    given = arguments.parse_args()
    folder = given.folder.resolve()
    folder.mkdir(parents=True, exist_ok=True)

    build(given.hype, ["client", "server"], folder)
    subprocess.run(["go", "build", "-o", folder / "peer", "."], cwd=HERE / "connect/peer", check=True)
    make_certificates(folder)

    held_to = list(talks(not given.without_nginx))
    with ThreadPoolExecutor(max_workers=len(held_to)) as pool:
        results = list(pool.map(lambda talk: list(held(talk, folder)), held_to))
    wrong = 0
    for talk, result in zip(held_to, results):
        for title, what in result:
            if what:
                wrong += 1
                print(f"{talk}, {title}: {what}")
    print(f"{sum(map(len, results))} cases, {wrong} wrong")
    return 1 if wrong else 0


if __name__ == "__main__":
    sys.exit(main())
