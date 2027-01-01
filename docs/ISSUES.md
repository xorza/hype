# Open issues

- **A pool of Wayland stays where the list of title bar pictures finds no memory.** In `linux/canvas.hype` of `hype.window` a new sheet, with its pool, is made before `sheets.push`, whose `?` lets go of it with no `destroy`.
