#include "formatter.h"
#include "names.h"
#include <assert.h>
#include <stdlib.h>
#include <string.h>

typedef struct {
    Names names;
    size_t order;
    Text key;
    const Op *original;
    size_t count;
    Text trailing;
} RunLine;

typedef struct {
    RunLine *lines;
    size_t count, capacity;
} Run;

static void save_line(Formatter *f, Run *run, const Node *node) {
    Layout *layout = &f->layout;
    if (run->count == run->capacity) {
        run->capacity = run->capacity ? 2 * run->capacity : 4;
        RunLine *lines = NEW(layout->arena, RunLine, run->capacity);
        if (run->count) {
            memcpy(lines, run->lines, run->count * sizeof(RunLine));
        }
        run->lines = lines;
    }
    RunLine *line = &run->lines[run->count];
    *line = (RunLine){.names = fmt_names_of(f->source, node), .order = run->count};
    run->count++;
    fmt_comments(f);
    const size_t start = layout->count;
    if (node->kind == N_USE) {
        fmt_item(f, node);
    } else {
        fmt_attribute(f, node);
    }
    // A comment inside a list belongs to a particular name and fixes their order.
    for (size_t i = start; i < layout->count; ++i) {
        if (layout->ops[i].kind == COMMENT || layout->ops[i].kind == TRAILING) {
            line->count = layout->count - start;
            Op *ops = NEW(layout->arena, Op, line->count);
            memcpy(ops, layout->ops + start, line->count * sizeof(Op));
            line->original = ops;
            break;
        }
    }
    fmt_truncate_ops(layout, start);
    if (fmt_commented(f) && !f->gap.lines) {
        line->trailing = fmt_take_comment(f);
    }
}
static bool separate(const RunLine *line) {
    return line->original || line->trailing.length;
}
static int by_module(const void *a, const void *b) {
    const RunLine *left = a, *right = b;
    if (separate(left) != separate(right)) {
        return separate(left) ? -1 : 1;
    }
    if (!separate(left)) {
        const int order = fmt_compare_text(&left->names.module, &right->names.module);
        if (order) {
            return order;
        }
    }
    return (left->order > right->order) - (left->order < right->order);
}
static int by_position(const void *a, const void *b) {
    const RunLine *left = a, *right = b;
    const int order = fmt_compare_text(&left->key, &right->key);
    if (order) {
        return order;
    }
    return (left->order > right->order) - (left->order < right->order);
}
static void join_lines(Formatter *f, Run *run, NodeKind kind) {
    qsort(run->lines, run->count, sizeof(RunLine), by_module);
    size_t kept = 0;
    for (size_t i = 0; i < run->count;) {
        RunLine *line = &run->lines[i];
        Names *names = &line->names;
        size_t end = i + 1, count = names->count;
        if (!separate(line) && (kind == N_ATTRIBUTE || names->module.length)) {
            while (end < run->count &&
                   !fmt_compare_text(&names->module, &run->lines[end].names.module)) {
                count += run->lines[end++].names.count;
            }
        }
        if (end > i + 1) {
            Text *all = NEW(f->layout.arena, Text, count);
            size_t at = 0;
            for (size_t j = i; j < end; ++j) {
                const Names *part = &run->lines[j].names;
                memcpy(all + at, part->names, part->count * sizeof(Text));
                at += part->count;
            }
            names->names = all;
            names->count = count;
        }
        if (!line->original) {
            qsort(names->names, names->count, sizeof(Text), fmt_compare_text);
        }
        if (kind == N_USE) {
            // An import that keeps its comment precedes a joined one with the same first name.
            line->order = kept;
            line->key = fmt_path_of(f->layout.arena, names->module, names->names[0]);
        }
        run->lines[kept++] = *line;
        i = end;
    }
    run->count = kept;
    qsort(run->lines, kept, sizeof(RunLine), by_position);
}

static void write_names(Formatter *f, Names names, NodeKind kind) {
    if (kind == N_USE) {
        fmt_literal(f, "use");
        fmt_space(f);
        if (names.module.length) {
            fmt_piece(f, WORD, names.module);
        }
        if (names.count == 1) {
            fmt_piece(f, WORD, names.names[0]);
            return;
        }
        fmt_literal(f, "{");
    } else {
        fmt_literal(f, "@derive(");
    }
    const Mark group = fmt_open_group(&f->layout, WHOLE);
    fmt_indent(f, 1);
    fmt_emit(f, SOFT);
    for (size_t i = 0; i < names.count; ++i) {
        if (i) {
            fmt_literal(f, ",");
            fmt_emit(f, kind == N_USE ? FILL : PADDED);
        }
        fmt_piece(f, WORD, names.names[i]);
    }
    fmt_emit(f, FINAL_COMMA);
    fmt_dedent(f, 1);
    fmt_emit(f, SOFT);
    fmt_finish_group(f, group, NO_TAIL);
    fmt_literal(f, kind == N_USE ? "}" : ")");
}
static void write_run(Formatter *f, Run *run, NodeKind kind) {
    assert(run->count);
    join_lines(f, run, kind);
    for (size_t i = 0; i < run->count; ++i) {
        const RunLine *line = &run->lines[i];
        if (i && kind == N_USE) {
            fmt_emit(f, HARD);
        }
        if (line->original) {
            for (size_t j = 0; j < line->count; ++j) {
                fmt_push_op(&f->layout, line->original[j]);
            }
        } else {
            write_names(f, line->names, kind);
        }
        if (line->trailing.length) {
            fmt_piece(f, TRAILING, line->trailing);
        }
        if (kind == N_ATTRIBUTE) {
            fmt_emit(f, HARD);
        }
    }
    run->count = 0;
}
const Node *fmt_imports(Formatter *f, const Node *first) {
    Run run = {0};
    const Node *node = first;
    do {
        save_line(f, &run, node);
        node = node->next;
    } while (node && node->kind == N_USE && !fmt_commented(f) && !fmt_blank_next(f));
    write_run(f, &run, N_USE);
    return node;
}
void fmt_when_marker(Formatter *f, const Node *when) {
    fmt_take(f, T_AT);
    fmt_take(f, T_IDENT);
    fmt_take(f, T_LP);
    (void)fmt_value(f, required(when, R_CONDITION));
    fmt_take(f, T_RP);
}
static void when_line(Formatter *f, const Node *when) {
    fmt_when_marker(f, when);
    fmt_trailing(f);
    fmt_emit(f, HARD);
}
void fmt_attributes(Formatter *f, const Node *list, const Node *when) {
    Run run = {0};
    for (const Node *n = list; n; n = n->next) {
        if (when && when->first < n->first) {
            when_line(f, when);
            when = NULL;
        }
        if (!fmt_derived(f->source, n)) {
            fmt_attribute(f, n);
            fmt_trailing(f);
            fmt_emit(f, HARD);
            continue;
        }
        save_line(f, &run, n);
        if (!n->next || fmt_commented(f) || !fmt_derived(f->source, n->next) ||
            (when && when->first < n->next->first)) {
            write_run(f, &run, N_ATTRIBUTE);
        }
    }
    if (when) {
        when_line(f, when);
    }
}
