#pragma once
#include "base/arena.h"
#include "source/text.h"

// Several files in one text.
typedef struct GivenFile GivenFile;
struct GivenFile {
    const char *path;
    Text text;
    GivenFile *next;
};
// Splits a text as `tests/AGENTS.md` has the files of a case: a line `//- path` starts the one at
// that path, which runs to the next such line. False where the text is none.
bool split_files(Arena *arena, Text input, GivenFile **out);
