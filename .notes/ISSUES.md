# Open issues

- A closure that stores a reference it captures in something else it captures, as `run(|| slot.set(&near))`, is refused with an
  error that names `captures`, a word that is nowhere in the program.
