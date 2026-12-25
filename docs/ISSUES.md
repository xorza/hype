# Open issues

- **A function with no `uses` reaches the system through a reference it is given.** Under `with Fs = Fake()`, with a fake of its own,
  `file.read_text(heap)` of a `&File` reads the real file, and `fs.remove(path)` of a `&dyn Fs` takes one away, as each asks the `Fs` that made it.
  `DESIGN.md` says that a handle hides nothing from a signature.
- **No package can implement `Net`.** `Bound` and `Accepted`, which `listen_tcp`, `bind_udp` and `accept` give, have fields that are `pub(parent)`, in
  `library/std/src/net/socket.hype`, so nothing outside `net` makes one, where `DESIGN.md` has an implementation stand anywhere.
- **The language server takes a carriage return for a dash in a header's name.** `compiler/hype/lsp/src/framing.hype` compares `name[at] | 0x20`, by
  which `content\rlength` is `Content-Length`.
- **`Fs.list` of a path that begins with `\\?\` and ends with `\` asks Windows for one with two separators**, `\\?\C:\\*`, in
  `library/std/src/platform/windows.hype`, and none are merged after that prefix. By Microsoft's pages, not tried.
