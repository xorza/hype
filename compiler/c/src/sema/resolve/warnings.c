#include "warnings.h"
#include "base/arena.h"
#include "checker.h"
#include "lang.h"
#include "made_functions.h"
#include "marker.h"
#include "marker_kind.h"
#include "path.h"
#include "scope.h"
#include "sema/hir/hir.h"
#include "sema/program/checked.h"
#include "sema/program/lang.h"
#include "sema/program/program.h"
#include "sema/program/ty.h"
#include "source/diagnostic.h"
#include "source/source.h"
#include "source/text.h"
#include "syntax/lexer.h"
#include "syntax/node.h"
#include "syntax/token.h"
#include "traits.h"
#include <string.h>

struct Deprecation {
    const Token *name;
    Text message;
    Span extent;
    Deprecation *next;
};

static void remember(Module *m, const Node *n, const Token *name, Text message) {
    Deprecation *d = NEW(m->syntax->arena, Deprecation, 1);
    *d = (Deprecation){
        .name = name, .message = message, .extent = span_of(n), .next = m->scope->deprecated};
    m->scope->deprecated = d;
}
static const Deprecation *lookup(const Module *m, const Token *name) {
    for (const Deprecation *d = m->scope->deprecated; d; d = d->next) {
        if (name && written_token(name) == d->name) {
            return d;
        }
    }
    return NULL;
}

static Text message(Syntax *s, const Node *attr) {
    const Node *value = required(attr, R_VALUE);
    const Node *arg = child_if_any(value, R_ARGS);
    if (!arg || arg->next || arg->kind != N_STR) {
        return (Text){0};
    }
    Buffer text = {.arena = s->arena};
    for (const Node *piece = child(arg, R_PIECES); piece; piece = piece->next) {
        if (piece->kind == N_SUBST) {
            return (Text){0};
        }
        decode_piece(s, piece->first, &text);
    }
    size_t i = 0;
    while (i < text.length) {
        if (!white_space(scalar(text.data, &i))) {
            return (Text){.data = text.data, .length = text.length};
        }
    }
    return (Text){0};
}

// Whether `n` is declared in the block or the trait `parent`.
static bool is_member(const Node *parent, const Node *n) {
    return (parent->kind == N_IMPL || parent->kind == N_TRAIT || parent->kind == N_EFFECT) &&
           (n->kind == N_FN || n->kind == N_COMPTIME_LET || n->kind == N_ASSOC_TYPE);
}
// Whether the fields of the variant `n` are read: not under an unknown marker or the language's
// name.
static bool reads_fields(Syntax *s, const Node *n) {
    for (const Node *a = child(n, R_ATTRIBUTES); a; a = a->next) {
        if (marker_kind(s, a) == MARK_UNKNOWN) {
            return false;
        }
    }
    return !reserved_name(token_text(s, token_of(n, R_NAME)));
}

void check_markers(Module *m, const Node *parent, const Node *n) {
    if (n->kind == N_TEST) {
        return;
    }
    Syntax *s = m->syntax;
    if (takes_loops(parent) && n->kind == N_COMPTIME) {
        for (const Written *w = written_in_loops(s->arena, n); w; w = w->next) {
            check_markers(m, parent, w->node);
        }
        return;
    }
    const bool of_trait = parent->kind == N_TRAIT || parent->kind == N_EFFECT ||
                          (parent->kind == N_IMPL && child(parent, R_IMPLEMENTED));
    if (of_trait && (n->kind == N_FN || n->kind == N_ASSOC_TYPE) && earlier_member(s, parent, n)) {
        // It is refused where it is declared.
        return;
    }
    if (is_member(parent, n) && refused_member(s, n)) {
        return;
    }
    if ((of_trait || parent->kind == N_IMPL) && !is_member(parent, n) && n->kind != N_TYPE_PARAM &&
        n->kind != N_VALUE_PARAM) {
        // It is refused where it stands.
        return;
    }
    place_markers(s, n, parent);
    bool deprecated = false;
    for (const Node *a = child_if_any(n, R_ATTRIBUTES); a; a = a->next) {
        const MarkerKind kind = marker_kind(s, a);
        if (!takes_marker(kind, n, parent)) {
            continue;
        }
        if (kind == MARK_OWN) {
            attach_marker(m, n, a);
        } else if (kind == MARK_DEPRECATED && !deprecated) {
            deprecated = true;
            const Text text = message(s, a);
            if (!text.length) {
                diagnose(s,
                         (Problem){.span = span_of(a),
                                   .text = "`@deprecated` takes one text, which says what to use "
                                           "and has no `${}`: `@deprecated(\"use `push`\")`"});
            } else {
                const Token *name =
                    n->kind == N_FIELD_DECL ? required(n, R_NAME)->first : token_of(n, R_NAME);
                remember(m, n, name, text);
            }
        }
    }
    if (n->kind == N_IMPL) {
        const Node *wrong = NULL;
        const ImplMark mark = impl_mark(s, n, &wrong);
        if (wrong) {
            malformed_lang(s, wrong);
        }
        if (mark.kind == INVALID_IMPL) {
            return;
        }
    }
    if (n->kind == N_VARIANT && !reads_fields(s, n)) {
        return;
    }
    // A marker can make the fields or variants unreadable until their type is resolved.
    if (n->kind == N_STRUCT || n->kind == N_ENUM) {
        for (const Node *p = child(n, R_GENERICS); p; p = p->next) {
            place_markers(s, p, n);
        }
        return;
    }
    for (size_t i = 0; i < n->count; ++i) {
        const Field field = n->fields[i];
        if ((field.kind == LIST && field.role != R_ATTRIBUTES) ||
            (field.kind == CHILD &&
             (n->kind == N_COMPTIME || n->kind == N_IF || n->kind == N_FOR))) {
            for (const Node *part = field.value.node; part; part = part->next) {
                check_markers(m, n, part);
            }
        }
    }
}

void deprecated_blocks(Module *m) {
    for (const Node *n = child(m->root, R_ITEMS); n; n = n->next) {
        if (n->kind != N_IMPL) {
            continue;
        }
        const Node *ty = required(n, R_TY);
        const Node *head = ty->kind == N_GENERIC ? required(ty, R_BASE) : ty;
        const Item *item = read_module_path(m, head).item;
        if (item &&
            (item->node->kind == N_STRUCT || item->node->kind == N_ENUM ||
             item->node->kind == N_EFFECT) &&
            lookup(item->module, token_of(item->node, R_NAME))) {
            remember(m, n, NULL, (Text){0});
        }
    }
}
static void warn(Module *m, Span at, Text text) {
    if (m->scope->package->role != ROLE_BUILT) {
        return;
    }
    for (const Deprecation *d = m->scope->deprecated; d; d = d->next) {
        if (d->extent.start <= at.start && at.end <= d->extent.end) {
            return;
        }
    }
    Syntax *s = m->syntax;
    for (size_t i = 0; i < s->problems.count; ++i) {
        const Problem *prior = &s->problems.items[i];
        if (prior->warning && prior->span.start == at.start && prior->span.end == at.end &&
            equals(text, prior->text)) {
            return;
        }
    }
    diagnose(s, (Problem){.span = at, .text = copy_text(s->arena, text), .warning = true});
}
void note_use(Module *from, const Token *at, const Module *owner, const Token *declared,
              const char *name) {
    // A loop over every field asked for none by its name.
    const Deprecation *d = at->kind == T_MADE ? NULL : lookup(owner, declared);
    if (d) {
        Buffer text = {.arena = from->syntax->arena};
        write_string(&text, "`");
        write_string(&text, name);
        write_string(&text, "` is deprecated: ");
        append(&text, d->message);
        warn(from, at->span, (Text){.data = text.data, .length = text.length});
    }
}
void warn_at(Module *m, const Node *n, const char *text) {
    warn(m, span_of(n), (Text){.data = text, .length = strlen(text)});
}
static void mark_reads(const Expr *expr) {
    if (expr->kind == BINDING && expr->value.binding->usage == UNREAD_NAME) {
        expr->value.binding->usage = READ_NAME;
    }
    const Expr *part = expr->first;
    if (expr->kind == BINARY && expr->value.op == V_ASSIGN && part->kind == BINDING) {
        part = part->next;
    }
    for (; part; part = part->next) {
        mark_reads(part);
    }
    if (expr->kind == ARM && expr->value.arm->guard) {
        mark_reads(expr->value.arm->guard);
    }
}
// The type of a value that is to be read, where nothing was found to read its name.
static const Item *lost(const Binding *b) {
    const Record *r = record_if_any(b->type);
    return b->usage == UNREAD_NAME && r && r->item && r->item->value.record->must_read ? r->item
                                                                                       : NULL;
}
void warn_unread(Checker *c) {
    const Binding *first = c->history;
    while (first && !lost(first)) {
        first = first->previous;
    }
    if (!first) {
        return;
    }
    mark_reads(c->function->body);
    for (const Function *f = c->function->first_closure; f; f = f->next_closure) {
        if (f->body) {
            mark_reads(f->body);
        }
    }
    for (const Binding *b = first; b; b = b->previous) {
        const Item *of = lost(b);
        if (of && equals(spelling(c->syntax, b->at), b->name)) {
            const char *text =
                COMBINE(c->arena, "nothing reads the `", of->name, "` in `", b->name,
                        "`, so what it says is lost: `_` in its place loses it on purpose");
            warn(c->module, b->at->span, (Text){.data = text, .length = strlen(text)});
        }
    }
}

// The names that the `use` lines of a module bring in and that nothing in it was found to read.
typedef struct {
    const Item **items;
    size_t count;
} Unread;

static bool has_item(const Item *trait, const char *name) {
    Syntax *s = trait->module->syntax;
    for (const Node *n = child(trait->node, R_ITEMS); n; n = n->next) {
        if ((n->kind == N_FN || n->kind == N_ASSOC_TYPE) &&
            equals(spelling(s, token_of(n, R_NAME)), name)) {
            return true;
        }
    }
    return false;
}
bool is_read_by(const Syntax *s, const Item *item, const Node *n) {
    if (n->kind == N_NAME) {
        return equals(spelling(s, n->first), item->name);
    }
    if (item->node->kind != N_TRAIT) {
        return false;
    }
    // A name that is put together may be that of any function.
    return n->kind == N_MADE_FIELD ||
           (n->kind == N_FIELD && has_item(item, token_text(s, token_of(n, R_NAME))));
}
// What a condition leaves out reads a name too, as another target has it.
static void take_read(Unread *unread, Syntax *s, const Node *n) {
    if (n->kind == N_USE || !unread->count) {
        return;
    }
    if (n->kind == N_NAME || n->kind == N_FIELD || n->kind == N_MADE_FIELD) {
        size_t kept = 0;
        for (size_t i = 0; i < unread->count; ++i) {
            const Item *item = unread->items[i];
            if (!is_read_by(s, item, n)) {
                unread->items[kept++] = item;
            }
        }
        unread->count = kept;
    }
    for (size_t i = 0; i < n->count; ++i) {
        const Field field = n->fields[i];
        if (field.kind == CHILD || field.kind == LIST) {
            for (const Node *part = field.value.node; part; part = part->next) {
                take_read(unread, s, part);
            }
        }
    }
}
void warn_unread_imports(Module *m) {
    const Scope *scope = m->scope;
    if (scope->package->role != ROLE_BUILT) {
        return;
    }
    Syntax *s = m->syntax;
    Unread unread = {.items = (const Item **)NEW(s->arena, const Item *, scope->capacity)};
    for (size_t i = 0; i < scope->capacity; ++i) {
        const Item *item = &scope->slots[i];
        if (item->node && (item->module != m || item->node->kind == N_FILE)) {
            unread.items[unread.count++] = item;
        }
    }
    take_read(&unread, s, m->root);
    for (size_t i = 0; i < unread.count; ++i) {
        const Item *item = unread.items[i];
        const char *text = COMBINE(s->arena, "nothing in this file reads `", item->name, "`");
        warn(m, item->at->span, (Text){.data = text, .length = strlen(text)});
    }
}
