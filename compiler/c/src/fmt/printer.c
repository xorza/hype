#include "layout.h"
#include <assert.h>

enum { COLUMNS = 100, LEVEL = 4 };
typedef enum { NOTHING, GAP, LINE_END, BLANK_LINE } Pending;
typedef struct {
    enum { FLAT, TO_TAIL, JUST_HEAD, BROKEN } kind;
    size_t tail;
} Mode;
typedef struct {
    const Layout *layout;
    Buffer *out;
    Mode *modes;
    size_t depth, column, indent, line_indent, text_indent;
    Pending pending;
} Printer;

static Mode mode(const Printer *p) {
    return p->depth ? p->modes[p->depth - 1] : (Mode){.kind = BROKEN};
}
static size_t width(Text text) {
    size_t sum = 0;
    for (size_t i = 0; i < text.length;) {
        const uint32_t c = scalar(text.data, &i);
        sum += c < 32 || (c >= 127 && c < 160) ? 1 : character_cells(c);
    }
    return sum;
}
static void pend(Printer *p, Pending gap) {
    if (gap > p->pending) {
        p->pending = gap;
    }
}
static void write_piece(Printer *p, Text text) {
    if (p->out->length) {
        if (p->pending == GAP) {
            repeat(p->out, ' ', 1);
            p->column++;
        } else if (p->pending >= LINE_END) {
            repeat(p->out, '\n', p->pending == BLANK_LINE ? 2 : 1);
            p->column = 0;
        }
    }
    p->pending = NOTHING;
    if (!p->column) {
        p->line_indent = p->text_indent == SIZE_MAX ? p->indent : p->text_indent;
        p->column = p->line_indent * LEVEL;
        repeat(p->out, ' ', p->column);
    }
    append(p->out, text);
    p->column += width(text);
}
static bool next_fits(const Printer *p, size_t at) {
    size_t column = p->column + 1;
    for (size_t i = at + 1; i < p->layout->count; ++i) {
        const Op *op = &p->layout->ops[i];
        if (op->kind == WORD) {
            column += width(op->as.text);
        } else if (op->kind == FINAL_COMMA || op->kind == SPACE) {
            column++;
        } else {
            break;
        }
    }
    return column <= COLUMNS;
}

static bool fits(const Printer *p, size_t at, Mode candidate) {
    const Op *ops = p->layout->ops;
    const size_t stop =
        candidate.kind == TO_TAIL ? candidate.tail + ops[candidate.tail].as.group.length : 0;
    size_t column = p->indent * LEVEL;
    if (p->pending == GAP) {
        column = p->column + 1;
    } else if (p->pending == NOTHING && p->column) {
        column = p->column;
    }
    // The following punctuation and words share the final line of the group.
    bool after = false, first = true;
    size_t depth = 1, around = p->depth;
    for (size_t i = at + 1; i < p->layout->count; ++i) {
        const Op *op = &ops[i];
        switch (op->kind) {
        case WORD:
            column += width(op->as.text);
            break;
        case SPACE:
            column++;
            break;
        case SOFT:
        case PADDED:
        case BLANK:
        case FILL:
            if (after) {
                if (depth || !around || p->modes[around - 1].kind == BROKEN) {
                    return true;
                }
            } else if (candidate.kind == TO_TAIL) {
                if (candidate.tail < i && i < stop) {
                    return true;
                }
            } else if (candidate.kind == JUST_HEAD) {
                if (!first) {
                    return true;
                }
                first = false;
            }
            if (op->kind != SOFT) {
                column++;
            }
            break;
        case HARD:
        case EMPTY_LINE:
        case COMMENT:
        case TRAILING:
        case TEXT_LINE:
        case TEXT_END:
            return true;
        case OPEN_GROUP:
            depth++;
            break;
        case CLOSE_GROUP:
            if (depth) {
                depth--;
                after = after || depth == 0;
            } else {
                assert(around);
                around--;
            }
            break;
        case FINAL_COMMA:
            if (after && !depth && around && p->modes[around - 1].kind == BROKEN) {
                column++;
            }
            break;
        case INDENT:
        case DEDENT:
        case TEXT_START:
            break;
        }
        if (column > COLUMNS) {
            return false;
        }
    }
    return true;
}
static Mode choose(const Printer *p, size_t at) {
    const Group *group = &p->layout->ops[at].as.group;
    const Mode parent = mode(p);
    const Mode flat = {.kind = FLAT}, broken = {.kind = BROKEN};
    if (parent.kind == FLAT) {
        return flat;
    }
    if (parent.kind == TO_TAIL) {
        if (parent.tail == at) {
            return broken;
        }
        return at < parent.tail && parent.tail < at + group->length ? parent : flat;
    }
    if (group->fit == MUST_BREAK) {
        return broken;
    }
    if (group->kind == HEAD) {
        const Mode head = {.kind = JUST_HEAD};
        return fits(p, at, head) ? head : broken;
    }
    if (group->fit == FIT_LINE && fits(p, at, flat)) {
        return flat;
    }
    if (group->tail) {
        const Mode to_tail = {.kind = TO_TAIL, .tail = at + group->tail};
        if (fits(p, at, to_tail)) {
            return to_tail;
        }
    }
    return broken;
}
static void print_op(Printer *p, size_t i) {
    const Op *op = &p->layout->ops[i];
    const bool broken = mode(p).kind == BROKEN;
    switch (op->kind) {
    case WORD:
        write_piece(p, op->as.text);
        break;
    case SPACE:
        pend(p, GAP);
        break;
    case SOFT:
    case PADDED:
    case BLANK:
        if (broken) {
            pend(p, op->kind == BLANK ? BLANK_LINE : LINE_END);
        } else if (op->kind != SOFT) {
            pend(p, GAP);
        }
        break;
    case FILL:
        pend(p, broken && !next_fits(p, i) ? LINE_END : GAP);
        break;
    case HARD:
    case EMPTY_LINE:
        pend(p, op->kind == HARD ? LINE_END : BLANK_LINE);
        break;
    case TEXT_START:
        p->text_indent = p->line_indent + 1;
        break;
    case TEXT_LINE:
    case TEXT_END:
        assert(p->pending == NOTHING);
        repeat(p->out, '\n', 1);
        p->column = 0;
        if (op->kind == TEXT_END) {
            assert(p->text_indent);
            p->text_indent--;
            write_piece(p, (Text){"\"", 1});
            p->text_indent = SIZE_MAX;
        }
        break;
    case COMMENT:
    case TRAILING:
        pend(p, op->kind == TRAILING ? GAP : LINE_END);
        write_piece(p, op->as.text);
        pend(p, LINE_END);
        break;
    case FINAL_COMMA:
        if (broken) {
            write_piece(p, (Text){",", 1});
        }
        break;
    case OPEN_GROUP:
        assert(p->depth < p->layout->deepest);
        p->modes[p->depth] = choose(p, i);
        p->depth++;
        break;
    case CLOSE_GROUP:
        assert(p->depth);
        p->depth--;
        break;
    case INDENT:
        if (broken) {
            p->indent += op->as.levels;
        }
        break;
    case DEDENT:
        if (broken) {
            assert(p->indent >= op->as.levels);
            p->indent -= op->as.levels;
        }
        break;
    }
}
void fmt_print_layout(const Layout *layout, Buffer *out) {
    assert(!layout->depth);
    Printer p = {.layout = layout,
                 .out = out,
                 .text_indent = SIZE_MAX,
                 .modes = NEW(layout->arena, Mode, layout->deepest)};
    for (size_t i = 0; i < layout->count; ++i) {
        print_op(&p, i);
    }
    assert(!p.depth);
    assert(!p.indent);
    if (out->length) {
        repeat(out, '\n', 1);
    }
}
