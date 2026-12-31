#include "coverage.h"
#include "base/arena.h"
#include "match.h"
#include "pattern.h"
#include "sema/hir/hir.h"
#include "sema/program/checked.h"
#include "sema/program/ty.h"
#include "sema/resolve/checker.h"
#include "sema/types/instance.h"
#include "sema/types/layout.h"
#include "sema/types/type.h"
#include "sema/value/integer.h"
#include "sema/value/literal.h"
#include "source/diagnostic.h"
#include "source/source.h"
#include "source/text.h"
#include "syntax/node.h"
#include "syntax/token.h"
#include <assert.h>
#include <stdlib.h>
#include <string.h>

// Maranget's usefulness test. Bound each query independently
// so the exponential case cannot consume the rest of the checker's budget. A step goes one deeper
// at most, for which the stack has room.
enum { STEPS_MAX = 65536 };
typedef struct {
    const Type *type;
    const Shape *pattern;
} Column;
typedef struct {
    const Expr *arm;
    const Choice *choices;
    size_t index;
    bool useful;
    size_t covered;
} Case;
typedef struct {
    const Case *source;
    const Shape **cells;
} Row;
typedef struct {
    Row *rows;
    size_t height, width;
    Column *columns;
} Matrix;
typedef struct Witness Witness;
struct Witness {
    const Type *type;
    uint64_t bits;
    Witness *fields;
    const Item *growing;
};
typedef struct {
    Checker *c;
    size_t steps, covered;
    // Whether an enum of another package may gain a variant.
    bool growing;
    Scratch *scratch;
} Query;
typedef enum { REACHED, COVERED, TOO_COMPLEX } Outcome;
typedef struct {
    const Expr *literal;
    uint64_t bits;
} Head;

static bool wild(const Shape *s) {
    return !s || s->pattern->kind == WILD || s->pattern->kind == BOUND ||
           s->pattern->type.kind == NEVER;
}
static Head constructor_of(const Shape *s) {
    const Expr *p = s->pattern;
    if (p->kind == VARIANT) {
        return (Head){.bits = p->value.variant->index};
    }
    if (p->kind == LITERAL) {
        if (p->type.kind == STR_TYPE) {
            return (Head){.literal = p};
        }
        uint64_t bits = p->value.bits;
        if (p->type.kind == FLOAT && bits == (UINT64_C(1) << (p->type.bits - 1U))) {
            bits = 0;
        }
        return (Head){.bits = bits};
    }
    return (Head){0};
}
static bool same_head(Head a, Head b) {
    if (a.literal && b.literal) {
        return same_text(a.literal->value.text, b.literal->value.text);
    }
    return a.literal == b.literal && a.bits == b.bits;
}
static size_t field_total(const Type *type, Head head) {
    if (type->kind == ENUM_TYPE) {
        return record_of(*type)->variants[head.bits].count;
    }
    if (type->kind == TUPLE_TYPE || type->kind == STRUCT_TYPE) {
        return named_record(*type)->count;
    }
    return reference(*type) ? 1 : 0;
}
static const Member *members(const Type *type, uint64_t index) {
    const Record *r = record_of(*type);
    return type->kind == ENUM_TYPE ? r->members + r->variants[index].start : r->members;
}
static bool seen(Matrix m, Head h) {
    for (size_t i = 0; i < m.height; ++i) {
        const Shape *p = m.rows[i].cells[0];
        if (!wild(p) && same_head(constructor_of(p), h)) {
            return true;
        }
    }
    return false;
}
static uint64_t candidate(const Type *type, size_t i) {
    if (type->kind == SIGNED) {
        const uint64_t half = UINT64_C(1) << (type->bits - 1U);
        if (i >= half) {
            return (half - 1 - i) & mask_of(*type);
        }
    }
    return i;
}
static size_t choices(const Type *type, size_t rows) {
    switch (type->kind) {
    case UNIT:
    case TUPLE_TYPE:
    case STRUCT_TYPE:
    case SHARED_REF:
    case MUT_REF:
        return 1;
    case ENUM_TYPE:
        return record_of(*type)->variant_count;
    case BOOLEAN:
        return 2;
    case SIGNED:
    case UNSIGNED:
        return mask_of(*type) < rows ? (size_t)mask_of(*type) + 1 : rows + 1;
    default:
        return 0;
    }
}

static Outcome useful(Query *q, Matrix m, Witness *out);
static Outcome select_head(Query *q, Matrix m, const Head *head, Witness *out) {
    Arena *a = &q->scratch->arena;
    const ScratchMark mark = scratch_mark(q->scratch);
    const Column first = m.columns[0];
    const Type *ty = first.type;
    const size_t count = head ? field_total(ty, *head) : 0;
    const size_t rest = m.width - 1;
    Matrix inner = {.rows = NEW(a, Row, m.height), .columns = m.columns + 1, .width = count + rest};
    if (count) {
        inner.columns = NEW(a, Column, inner.width);
        for (size_t i = 0; i < count; ++i) {
            const Type *field = reference(*ty) ? element_of(*ty) : &members(ty, head->bits)[i].type;
            inner.columns[i] = (Column){
                .type = field, .pattern = wild(first.pattern) ? NULL : &first.pattern->fields[i]};
        }
        memcpy(inner.columns + count, m.columns + 1, rest * sizeof(Column));
    }
    for (size_t i = 0; i < m.height; ++i) {
        const Row row = m.rows[i];
        const Shape *p = row.cells[0];
        if (!wild(p) && (!head || !same_head(constructor_of(p), *head))) {
            continue;
        }
        const Shape **cells = row.cells + 1;
        if (count) {
            cells = (const Shape **)NEW(a, const Shape *, inner.width);
            for (size_t j = 0; j < count; j++) {
                cells[j] = wild(p) ? NULL : &p->fields[j];
            }
            for (size_t j = 0; j < rest; ++j) {
                cells[count + j] = row.cells[j + 1];
            }
        }
        inner.rows[inner.height++] = (Row){.source = row.source, .cells = cells};
    }
    Witness *parts = out ? out + 1 : NULL;
    if (out && count) {
        parts = NEW(a, Witness, inner.width);
    }
    const Outcome answer = useful(q, inner, parts);
    if (out && answer == REACHED) {
        if (count) {
            memcpy(out + 1, parts + count, rest * sizeof(Witness));
        }
        if (head) {
            *out = (Witness){.type = ty, .bits = head->bits, .fields = count ? parts : NULL};
        }
    } else {
        scratch_rewind(q->scratch, mark);
    }
    return answer;
}

static Outcome useful(Query *q, Matrix m, Witness *out) {
    if (++q->steps > STEPS_MAX) {
        return TOO_COMPLEX;
    }
    if (!m.width) {
        if (!m.height) {
            return REACHED;
        }
        const size_t hit = m.rows[0].source->index;
        if (hit > q->covered) {
            q->covered = hit;
        }
        return COVERED;
    }
    const Column first = m.columns[0];
    if (first.type->kind == UNKNOWN) {
        return out ? COVERED : REACHED;
    }
    if (!wild(first.pattern)) {
        Head head = constructor_of(first.pattern);
        return select_head(q, m, &head, out);
    }
    const Type *ty = first.type;
    const size_t total = choices(ty, m.height);
    bool any = false;
    for (size_t i = 0; i < m.height; ++i) {
        if (!wild(m.rows[i].cells[0])) {
            any = true;
            break;
        }
    }
    const bool grows = q->growing && ty->kind == ENUM_TYPE && record_of(*ty)->non_exhaustive &&
                       named_record(*ty)->item->module->scope->package != q->c->function->package;
    size_t seen_count = 0;
    while (seen_count < total && seen(m, (Head){.bits = candidate(ty, seen_count)})) {
        ++seen_count;
    }
    if (!total || seen_count < total || grows) {
        if (out) {
            *out = (Witness){0};
            if (any && seen_count < total) {
                *out = (Witness){.type = ty, .bits = candidate(ty, seen_count)};
            } else if (grows && seen_count == total) {
                out->growing = named_record(*ty)->item;
            }
        }
        return select_head(q, m, NULL, out);
    }
    for (size_t i = 0; i < total; i++) {
        Head head = {.bits = candidate(ty, i)};
        const Outcome answer = select_head(q, m, &head, out);
        if (answer != COVERED) {
            return answer;
        }
    }
    return COVERED;
}

static void describe(Buffer *out, const Witness *w, const Item **growth) {
    if (!w || !w->type) {
        if (w && w->growing && !*growth) {
            *growth = w->growing;
        }
        repeat(out, '_', 1);
        return;
    }
    const Type *type = w->type;
    if (reference(*type)) {
        describe(out, w->fields, growth);
        return;
    }
    if (!record_if_any(*type)) {
        show_literal(out, *type, w->bits);
        return;
    }
    const Record *r = record_of(*type);
    const size_t count = field_total(type, (Head){.bits = w->bits});
    if (r->item) {
        write_string(out, r->item->name);
    }
    if (type->kind == ENUM_TYPE) {
        repeat(out, '.', 1);
        write_string(out, r->variants[w->bits].name);
        if (!count) {
            return;
        }
    }
    repeat(out, '(', 1);
    if (type->kind == ENUM_TYPE && count == 1) {
        describe(out, w->fields, growth);
    } else {
        const Member *fields = members(type, w->bits);
        const char *separator = "";
        bool rest = false;
        for (size_t i = 0; i < count; i++) {
            if (!w->fields || (!w->fields[i].type && !w->fields[i].growing)) {
                rest = true;
                continue;
            }
            write_string(out, separator);
            write_string(out, fields[i].name);
            write_string(out, ": ");
            describe(out, &w->fields[i], growth);
            separator = ", ";
        }
        if (rest) {
            write_string(out, separator);
            write_string(out, "..");
        }
    }
    repeat(out, ')', 1);
}

static Span arm_span(const Expr *arm) {
    return arm->kind == ARM ? list_span(required(arm->node, R_PATTERNS))
                            : span_of(arm->first->node);
}
static const Choice *taken(const Case *of, const Expr *side) {
    for (const Choice *choice = of->choices; choice; choice = choice->next) {
        if (choice->side == side) {
            return choice;
        }
    }
    return NULL;
}
// The side that another case of the arm takes where one takes `at`: of the same `|`, or of the
// nearest one around it that both have.
static const Expr *in_place_of(const Choice *at, const Case *other) {
    for (; at; at = at->around) {
        for (const Choice *choice = other->choices; choice; choice = choice->next) {
            if (choice->of == at->of) {
                return choice->side;
            }
        }
    }
    abort();
}
static void unreachable(Checker *c, const Expr *arm, const Choice *choice, const Case *covered) {
    const Span matched = choice && covered->arm == arm ? span_of(in_place_of(choice, covered)->node)
                                                       : arm_span(covered->arm);
    diagnose(c->syntax, (Problem){.span = choice ? span_of(choice->side->node) : arm_span(arm),
                                  .text = "no value reaches this pattern",
                                  .note_file = &c->syntax->file,
                                  .note_span = matched,
                                  .note = "every value it matches is matched here"});
}
// Tells of each side that the case `at` is the first to take and that no useful case takes, where
// the side around it, or the arm, has one.
static void check_sides(Checker *c, const Case *cases, size_t start, size_t end, size_t at) {
    for (const Choice *choice = cases[at].choices; choice; choice = choice->next) {
        bool reached = false, around = !choice->around;
        size_t covered = 0;
        for (size_t i = start; i < end; i++) {
            if (taken(&cases[i], choice->side)) {
                reached = reached || i < at || cases[i].useful;
                covered = cases[i].covered > covered ? cases[i].covered : covered;
            }
            around = around || (cases[i].useful && taken(&cases[i], choice->around->side));
        }
        if (!reached && around) {
            unreachable(c, cases[at].arm, choice, &cases[covered]);
        }
    }
}
static void check_reached(Checker *c, const Case *cases, size_t start, size_t end) {
    size_t covered = 0;
    bool any = false;
    for (size_t i = start; i < end; ++i) {
        any |= cases[i].useful;
        covered = cases[i].covered > covered ? cases[i].covered : covered;
    }
    if (!any) {
        unreachable(c, cases[start].arm, NULL, &cases[covered]);
        return;
    }
    for (size_t i = start; i < end; ++i) {
        check_sides(c, cases, start, end, i);
    }
}

static void check_cases(Checker *c, Expr *expr, Scratch *scratch) {
    Arena *const a = &scratch->arena;
    const bool many = expr->kind == MATCH;
    const size_t arity = many ? expr->value.arity : 1;
    Expr *first = many ? expr->first : expr;
    Expr *values = many ? first : expr->first;
    if (many) {
        while (values && values->kind == ARM) {
            values = values->next;
        }
    }
    if (arity) {
        assert(values);
    }
    const Span span = !many        ? arm_span(expr)
                      : arity == 1 ? span_of(values->node)
                                   : list_span(required(expr->node, R_SCRUTINEES));
    const Problem complex = {.span = span, .text = "these patterns have too many cases to check"};
    size_t count = 0;
    // A loop's variants are those an enum gains, too.
    bool growing = true;
    for (Expr *arm = first; arm != values; arm = many ? arm->next : values) {
        growing = growing && !arm->value.arm->looped;
        if (!expand_patterns(c, arm, arity)) {
            diagnose(c->syntax, complex);
            return;
        }
        count += arm->value.arm->count;
    }
    Matrix m = {.rows = NEW(a, Row, count), .width = arity, .columns = NEW(a, Column, arity)};
    Case *cases = NEW(a, Case, count);
    const Expr *v = values;
    for (size_t j = 0; j < arity; ++j, v = v->next) {
        assert(v);
        Type type = v->type;
        while (reference(type)) {
            type = *element_of(type);
        }
        if (type.kind == NEVER || type.kind == UNKNOWN) {
            return;
        }
        m.columns[j] = (Column){.type = &v->type};
    }
    size_t index = 0;
    for (Expr *arm = first; arm != values; arm = many ? arm->next : values) {
        const size_t before = m.height;
        for (size_t i = 0; i < arm->value.arm->count; ++i) {
            const Shape *patterns = arm->value.arm->rows[i];
            const Shape **cells = (const Shape **)NEW(a, const Shape *, arity);
            for (size_t j = 0; j < arity; ++j) {
                m.columns[j].pattern = cells[j] = &patterns[j];
            }
            Query q = {.c = c, .growing = growing, .scratch = scratch};
            const Outcome answer = useful(&q, m, NULL);
            if (answer == TOO_COMPLEX) {
                diagnose(c->syntax, complex);
                return;
            }
            Case *row = &cases[index];
            *row = (Case){.index = index,
                          .arm = arm,
                          .choices = arm->value.arm->choices[i],
                          .covered = q.covered,
                          .useful = answer == REACHED};
            m.rows[m.height++] = (Row){.source = row, .cells = cells};
            index++;
        }
        if (arm->value.arm->guard) {
            m.height = before;
        }
    }
    for (size_t j = 0; j < arity; ++j) {
        m.columns[j].pattern = NULL;
    }
    Query q = {.c = c, .growing = growing, .scratch = scratch};
    Witness *out = NEW(a, Witness, arity);
    const Outcome missing = useful(&q, m, out);
    if (missing == TOO_COMPLEX) {
        diagnose(c->syntax, complex);
        return;
    }
    // A partial search cannot report the reachability of individual arms.
    size_t start = 0;
    for (Expr *arm = first; arm != values; arm = many ? arm->next : values) {
        const size_t end = start + arm->value.arm->count;
        if (!arm->value.arm->looped) {
            check_reached(c, cases, start, end);
        }
        start = end;
    }
    // The value of a `let` follows its pattern, and what its `else` runs that.
    const bool let_else = expr->kind == UNPACK && expr->first->next && expr->first->next->next;
    if (expr->kind == IS || let_else) {
        if (missing == COVERED && !expr->value.arm->looped) {
            diagnose(
                c->syntax,
                (Problem){.span = span,
                          .text = let_else
                                      ? "every value matches this pattern, so its `else` never runs"
                                      : "every value matches this pattern, so `is` tests nothing"});
        }
    } else if (missing == REACHED) {
        Buffer text = {.arena = c->arena};
        write_string(&text, many ? "this `match` does not cover `"
                                 : "a pattern of a `let`, a `for` or a parameter matches every "
                                   "value, and this one does not match `");
        const Item *growth = NULL;
        for (size_t i = 0; i < arity; ++i) {
            if (i) {
                write_string(&text, ", ");
            }
            describe(&text, &out[i], &growth);
        }
        write_string(&text, "`");
        repeat(&text, 0, 1);
        Problem problem = {.span = span, .text = text.data};
        if (growth) {
            problem.note_file = &growth->module->syntax->file;
            problem.note_span = growth->at->span;
            problem.note = "this enum is `@non_exhaustive`: another package covers the variants it "
                           "may gain by `_`";
        }
        diagnose(c->syntax, problem);
    }
}

typedef struct Matched Matched;
struct Matched {
    Expr *expr;
    Matched *next;
};

void record_match(Checker *c, Expr *expr) {
    Matched *entry = NEW(c->arena, Matched, 1);
    *entry = (Matched){.expr = expr, .next = c->body->matched};
    c->body->matched = entry;
}

static bool holds_unknown(const Expr *e) {
    for (; e; e = e->next) {
        if (e->type.kind == UNKNOWN || holds_unknown(e->first)) {
            return true;
        }
    }
    return false;
}

// What is reported states nothing of what is missing, and a closure is of the body it is written
// in.
static bool is_reported(const Function *root) {
    if (holds_unknown(root->body)) {
        return true;
    }
    for (const Function *f = root->first_closure; f; f = f->next_closure) {
        if (holds_unknown(f->body)) {
            return true;
        }
    }
    return false;
}

// Whether the body holds a value of a type whose fields are wrong.
static bool holds_broken(const Expr *e) {
    for (; e; e = e->next) {
        if (incomplete_layout(e->type) || holds_broken(e->first)) {
            return true;
        }
    }
    return false;
}

bool check_coverage(Checker *c) {
    const Function *root = c->function;
    const bool reported = is_reported(root);
    for (const Matched *m = reported ? NULL : c->body->matched; m; m = m->next) {
        Scratch scratch = {.arena = {.memory = c->arena->memory}};
        check_cases(c, m->expr, &scratch);
        arena_clear(&scratch.arena);
    }
    if (reported || holds_broken(root->body)) {
        return false;
    }
    for (const Function *inner = root->first_closure; inner; inner = inner->next_closure) {
        if (holds_broken(inner->body)) {
            return false;
        }
    }
    return true;
}
