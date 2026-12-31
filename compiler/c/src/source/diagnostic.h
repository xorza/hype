#pragma once
#include "base/arena.h"
#include "source/source.h"
#include "source/text.h"

typedef struct {
    // Null where it tells of no place.
    const Source *file;
    Span span;
    const char *text;
} Note;
typedef struct {
    Span span;
    const char *text;
    // What a person is to write, where the text ends in that: lines, each with its end.
    const char *lines;
    const Note *notes;
    size_t note_count, order;
    bool warning;
    // It is wrong with a declaration, whatever instance is the first to need that.
    bool of_declaration;
    // It tells of a use of an item where its condition is not known to hold.
    bool unavailable;
    enum { AT_SPAN, AT_FILE } place;
} Problem;
typedef struct {
    Problem *items;
    size_t count, error_count, capacity;
} Problems;

void add_problem(Arena *arena, Problems *problems, Problem problem);
// `problem` with these notes after its others.
Problem with_notes(Arena *arena, Problem problem, const Note *notes, size_t count);
Problem with_note(Arena *arena, Problem problem, Note note);
// Writes the problems of a file in the order in which a person reads them.
void report(const Problems *problems, const Source *file, Buffer *out);
