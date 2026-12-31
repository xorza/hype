#include "diagnostic.h"
#include "base/arena.h"
#include "source.h"
#include "text.h"
#include <stdbool.h>
#include <stdlib.h>
#include <string.h>

void add_problem(Arena *arena, Problems *problems, Problem problem) {
    if (problems->count == problems->capacity) {
        problems->capacity = problems->capacity ? problems->capacity * 2 : 8;
        Problem *next = NEW(arena, Problem, problems->capacity);
        if (problems->count) {
            memcpy(next, problems->items, sizeof(Problem) * problems->count);
        }
        problems->items = next;
    }
    if (!problem.warning) {
        problems->error_count++;
    }
    problem.order = problems->count;
    problems->items[problems->count++] = problem;
}

Problem with_note(Arena *arena, Problem problem, const char *note) {
    if (!note) {
        return problem;
    }
    Note *notes = NEW(arena, Note, problem.note_count + 1);
    if (problem.note_count) {
        memcpy(notes, problem.more_notes, sizeof(Note) * problem.note_count);
    }
    notes[problem.note_count++] = (Note){.text = note};
    problem.more_notes = notes;
    return problem;
}

// By where they are, then the errors before the warnings, then by what they tell: no error hangs on
// which of two at one place was found first.
static int by_place(const void *a, const void *b) {
    const Problem *x = a, *y = b;
    if (x->place != y->place) {
        return x->place == AT_FILE ? -1 : 1;
    }
    if (x->span.start != y->span.start) {
        return x->span.start < y->span.start ? -1 : 1;
    }
    if (x->span.end != y->span.end) {
        return x->span.end < y->span.end ? -1 : 1;
    }
    if (x->warning != y->warning) {
        return x->warning ? 1 : -1;
    }
    const int told = strcmp(x->text, y->text);
    return told ? told : (x->order > y->order) - (x->order < y->order);
}

static bool repeated(const Problem *first, const Problem *issue) {
    for (const Problem *other = issue; other != first;) {
        --other;
        if (other->place != issue->place || other->span.start != issue->span.start ||
            other->span.end != issue->span.end) {
            break;
        }
        if (!strcmp(issue->text, other->text)) {
            return true;
        }
    }
    return false;
}

void report(const Problems *problems, const Source *file, Buffer *out) {
    if (!problems->count) {
        return;
    }
    qsort(problems->items, problems->count, sizeof(Problem), by_place);
    for (size_t i = 0; i < problems->count; i++) {
        const Problem *issue = &problems->items[i];
        if (repeated(problems->items, issue)) {
            continue;
        }
        const Text text = {.data = issue->text, .length = strlen(issue->text)};
        if (issue->place == AT_FILE) {
            write_path(out, file->path);
            write_string(out, issue->warning ? ": warning: " : ": error: ");
            append_visible(out, text, TAB);
            repeat(out, '\n', 1);
            for (const char *line = issue->lines; line && *line;) {
                const size_t length = strcspn(line, "\n");
                write_string(out, TAB);
                append_visible(out, (Text){.data = line, .length = length}, TAB);
                repeat(out, '\n', 1);
                line += length + 1;
            }
        } else {
            render(file, issue->span, issue->warning ? "warning" : "error", text, out);
        }
        if (issue->note) {
            const Text note = {.data = issue->note, .length = strlen(issue->note)};
            render(issue->note_file, issue->note_span, "note", note, out);
        }
        for (size_t j = 0; j < issue->note_count; j++) {
            const Note next = issue->more_notes[j];
            if (next.file) {
                render(next.file, next.span, "note",
                       (Text){.data = next.text, .length = strlen(next.text)}, out);
            } else {
                write_string(out, "note: ");
                append_visible(out, (Text){.data = next.text, .length = strlen(next.text)}, TAB);
                repeat(out, '\n', 1);
            }
        }
    }
}
