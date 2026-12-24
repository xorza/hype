# Open issues

- **A function with no `uses` reaches the system through a reference it is given.** Under `with Fs = Fake()`, with a fake of its own,
  `file.read_text(heap)` of a `&File` reads the real file, and `fs.remove(path)` of a `&dyn Fs` takes one away, as each asks the `Fs` that made it.
  `DESIGN.md` says that a handle hides nothing from a signature.
