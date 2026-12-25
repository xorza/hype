#include "condition.h"
#include <assert.h>
#include <string.h>

const char *os_variant(Os os) {
    static const char *const names[] = {
        [OS_LINUX] = "Linux", [OS_MACOS] = "Macos", [OS_WINDOWS] = "Windows"};
    return names[os];
}
const char *arch_variant(Arch arch) {
    static const char *const names[] = {[ARCH_AARCH64] = "Aarch64", [ARCH_X86_64] = "X86_64"};
    return names[arch];
}

// One bit per combination of OS, architecture and test mode. An absent condition holds in all.
typedef enum { SHIPPED, TESTED, BENCHED, MODE_COUNT } BuildMode;
enum { BUILD_COUNT = (OS_WINDOWS + 1) * (ARCH_X86_64 + 1) * MODE_COUNT, ASKED_MAX = 16 };
static const unsigned all_builds = (1U << (unsigned)BUILD_COUNT) - 1U;
typedef enum { BUILT_FOR, ON_OS, ON_ARCH } Selection;
typedef enum { PLATFORM, ASKED, AND, OR } Form;
struct BuildCondition {
    Form form;
    size_t depth;
    union {
        struct {
            unsigned mask;
            Selection selection;
            unsigned index;
            bool negated;
        } platform;
        struct {
            const char *key, *written;
            bool negated;
        } asked;
        struct {
            const BuildCondition *left, *right;
        } pair;
    } value;
};

typedef struct {
    const char *keys[ASKED_MAX];
    size_t count;
} Questions;

static size_t index_of(const Questions *set, const char *key) {
    for (size_t i = 0; i < set->count; i++) {
        if (!strcmp(set->keys[i], key)) {
            return i;
        }
    }
    return set->count;
}
static bool gather(Questions *set, const BuildCondition *term) {
    if (!term || term->form == PLATFORM) {
        return true;
    }
    if (term->form == ASKED) {
        const char *key = term->value.asked.key;
        if (index_of(set, key) == set->count) {
            if (set->count == ASKED_MAX) {
                return false;
            }
            set->keys[set->count++] = key;
        }
        return true;
    }
    return gather(set, term->value.pair.left) && gather(set, term->value.pair.right);
}
static unsigned builds(const BuildCondition *term, const Questions *set, unsigned answers) {
    if (!term) {
        return all_builds;
    }
    if (term->form == PLATFORM) {
        return term->value.platform.mask;
    }
    if (term->form == ASKED) {
        const size_t i = index_of(set, term->value.asked.key);
        const bool yes = (answers & (1U << i)) != 0;
        return i == set->count || yes != term->value.asked.negated ? all_builds : 0;
    }
    const unsigned left = builds(term->value.pair.left, set, answers);
    const unsigned right = builds(term->value.pair.right, set, answers);
    return term->form == AND ? left & right : left | right;
}
static bool identical(const BuildCondition *a, const BuildCondition *b) {
    if (a == b) {
        return true;
    }
    if (!a || !b || a->form != b->form) {
        return false;
    }
    if (a->form == ASKED) {
        return a->value.asked.negated == b->value.asked.negated &&
               !strcmp(a->value.asked.key, b->value.asked.key);
    }
    if (a->form == PLATFORM) {
        return a->value.platform.mask == b->value.platform.mask;
    }
    return identical(a->value.pair.left, b->value.pair.left) &&
           identical(a->value.pair.right, b->value.pair.right);
}
bool implies(const BuildCondition *known, const BuildCondition *needed) {
    if (!needed || identical(known, needed)) {
        return true;
    }
    Questions set = {0};
    if (!gather(&set, needed)) {
        return false;
    }
    const size_t count = set.count;
    if (!gather(&set, known)) {
        set.count = count;
    }
    for (unsigned answers = 0; answers < (1U << set.count); ++answers) {
        if (builds(known, &set, answers) & ~builds(needed, &set, answers)) {
            return false;
        }
    }
    return true;
}

static const BuildCondition *make(Module *m, BuildCondition value) {
    BuildCondition *term = NEW(m->syntax.arena, BuildCondition, 1);
    *term = value;
    return term;
}
static const BuildCondition *pair(Module *m, Form form, const BuildCondition *a,
                                  const BuildCondition *b) {
    if (implies(a, b)) {
        return form == AND ? a : b;
    }
    if (implies(b, a)) {
        return form == AND ? b : a;
    }
    assert(a);
    assert(b);
    const size_t depth = a->depth > b->depth ? a->depth : b->depth;
    if (depth >= 512) {
        diagnose(&m->syntax, (Problem){.span = span_of(m->root),
                                       .text = "a condition has more than 512 nested parts"});
        return NULL;
    }
    return make(m, (BuildCondition){.form = form, .depth = depth + 1, .value.pair = {a, b}});
}
const BuildCondition *both(Module *m, const BuildCondition *left, const BuildCondition *right) {
    if (!left || !right) {
        return left ? left : right;
    }
    return pair(m, AND, left, right);
}
const BuildCondition *opposite(Module *m, const BuildCondition *term) {
    if (!term) {
        return NULL;
    }
    BuildCondition inverse = *term;
    if (term->form == ASKED) {
        inverse.value.asked.negated = !term->value.asked.negated;
    } else if (term->form == PLATFORM) {
        inverse.value.platform.mask ^= all_builds;
        inverse.value.platform.negated = !term->value.platform.negated;
    } else {
        inverse.form = term->form == AND ? OR : AND;
        inverse.value.pair.left = opposite(m, term->value.pair.left);
        inverse.value.pair.right = opposite(m, term->value.pair.right);
    }
    return make(m, inverse);
}

static void show(Buffer *out, const BuildCondition *term, Form parent) {
    if (term->form == PLATFORM) {
        const bool no = term->value.platform.negated;
        const unsigned index = term->value.platform.index;
        const Selection kind = term->value.platform.selection;
        if (kind == BUILT_FOR) {
            if (no) {
                write_string(out, "!");
            }
            write_string(out, index == TESTED ? "test" : "bench");
        } else {
            write_string(out, kind == ON_OS ? "target.os" : "target.arch");
            write_string(out, no ? " != " : " == ");
            write_string(out, kind == ON_OS ? "Os." : "Arch.");
            write_string(out, kind == ON_OS ? os_variant((Os)index) : arch_variant((Arch)index));
        }
    } else if (term->form == ASKED) {
        const char *value = term->value.asked.written;
        const bool group =
            term->value.asked.negated &&
            value[strspn(value,
                         "abcdefghijklmnopqrstuvwxyzABCDEFGHIJKLMNOPQRSTUVWXYZ_0123456789.")] != 0;
        if (term->value.asked.negated) {
            write_string(out, group ? "!(" : "!");
        }
        write_string(out, value);
        if (group) {
            repeat(out, ')', 1);
        }
    } else {
        const bool group = term->form == OR && parent == AND;
        if (group) {
            repeat(out, '(', 1);
        }
        show(out, term->value.pair.left, term->form);
        write_string(out, term->form == AND ? " && " : " || ");
        show(out, term->value.pair.right, term->form);
        if (group) {
            repeat(out, ')', 1);
        }
    }
}
const char *condition_text(Arena *arena, const BuildCondition *term) {
    Buffer out = {.arena = arena};
    show(&out, term, OR);
    repeat(&out, 0, 1);
    return out.data;
}
static const BuildCondition *platform(Module *m, Selection selection, unsigned index) {
    unsigned mask = 0;
    for (unsigned i = 0; i < BUILD_COUNT; ++i) {
        const unsigned value = selection == BUILT_FOR ? i % MODE_COUNT
                               : selection == ON_ARCH ? (i / MODE_COUNT) % (ARCH_X86_64 + 1)
                                                      : i / (MODE_COUNT * (ARCH_X86_64 + 1));
        if (value == index) {
            mask |= 1U << i;
        }
    }
    return make(m, (BuildCondition){
                       .form = PLATFORM,
                       .value.platform = {.mask = mask, .selection = selection, .index = index}});
}

const BuildCondition *test_condition(Module *m) {
    return platform(m, BUILT_FOR, TESTED);
}
static const Item *named_token(const Module *from, const Module *m, const Token *at) {
    return item_named(m, copy_text(from->syntax.arena, spelling(&from->syntax, at)));
}
const Item *path_item(const Module *m, const Node *n) {
    if (!n || (n->kind != N_NAME && (n->kind != N_FIELD || required(n, R_BASE)->kind != N_NAME))) {
        return NULL;
    }
    const Item *item = named_token(m, m, n->first);
    if (n->kind == N_FIELD) {
        if (!item || item->node != item->module->root) {
            return NULL;
        }
        item = named_token(m, item->module, n->last);
    }
    return item && item->node ? item : NULL;
}

static const BuildCondition *asked(Module *m, const Node *n) {
    const Syntax *s = &m->syntax;
    Buffer key = {.arena = s->arena};
    for (const Token *t = n->first; t <= n->last; ++t) {
        if (t->kind == T_NL) {
            continue;
        }
        const Item *item = t->kind == T_IDENT && (t == n->first || t[-1].kind != T_DOT)
                               ? named_token(m, m, t)
                               : NULL;
        if (item && item->node == item->module->root && n->last - t >= 2 && t[1].kind == T_DOT &&
            t[2].kind == T_IDENT) {
            item = named_token(m, item->module, t + 2);
            if (item) {
                t += 2;
            }
        }
        if (item && item->node) {
            decimal(&key, item->module->scope->package->index);
            repeat(&key, '/', 1);
            write_string(&key, item->module->name);
            repeat(&key, '.', 1);
            write_string(&key, item->name);
        } else {
            Text value = spelling(s, t);
            decimal(&key, value.length);
            repeat(&key, ':', 1);
            append(&key, value);
        }
        repeat(&key, ' ', 1);
    }
    repeat(&key, 0, 1);
    const Span span = span_of(n);
    const char *written = copy_text(s->arena, span_text(s, span));
    return make(
        m, (BuildCondition){.form = ASKED, .value.asked = {.key = key.data, .written = written}});
}

static Lang target(const Module *m, const Node *n) {
    for (size_t depth = 0; depth < 128; ++depth) {
        if (n->kind == N_PAREN) {
            n = required(n, R_INNER);
            continue;
        }
        if (n->kind == N_CALL) {
            const Item *f = path_item(m, required(n, R_CALLEE));
            if (f && f->node && f->node->kind == N_FN) {
                const Lang which = !strcmp(f->name, "target_os")     ? LI_OS
                                   : !strcmp(f->name, "target_arch") ? LI_ARCH
                                                                     : LI_NONE;
                const Item *declared = m->scope->lang->items[which];
                if (declared && declared->module->scope->package == f->module->scope->package) {
                    return which;
                }
            }
            break;
        }
        const Item *item = path_item(m, n);
        if (!item || item->node->kind != N_COMPTIME_LET) {
            break;
        }
        n = required(item->node, R_VALUE);
        m = item->module;
    }
    return LI_NONE;
}
static const BuildCondition *variant(Module *m, Lang which, const Node *n) {
    if (which == LI_NONE) {
        return NULL;
    }
    if (n->kind == N_FIELD) {
        const Item *base = path_item(m, required(n, R_BASE));
        const Item *item = m->scope->lang->items[which];
        if (!base || !item || base->node != item->node) {
            return NULL;
        }
    } else if (n->kind != N_VARIANT_NAME) {
        return NULL;
    }
    const Text name = spelling(&m->syntax, n->last);
    if (which == LI_OS) {
        for (unsigned i = 0; i <= OS_WINDOWS; ++i) {
            if (equals(name, os_variant((Os)i))) {
                return platform(m, ON_OS, i);
            }
        }
    }
    if (which == LI_ARCH) {
        for (unsigned i = 0; i <= ARCH_X86_64; ++i) {
            if (equals(name, arch_variant((Arch)i))) {
                return platform(m, ON_ARCH, i);
            }
        }
    }
    return NULL;
}

// Only the logical operators of a build condition give `test` and `bench` their special meaning.
bool condition_operand(const Node *site, const Node *name) {
    if (site->kind == N_COMPTIME) {
        site = required(site, R_INNER);
    }
    if (site->kind != N_IF && site->kind != N_WHEN) {
        return false;
    }
    const Node *n = required(site, R_CONDITION);
    while (n != name) {
        if (n->kind == N_PAREN) {
            n = required(n, R_INNER);
        } else if (n->kind == N_UNARY && tag_of(n, R_OP) == V_NOT) {
            n = required(n, R_OPERAND);
        } else if (n->kind == N_BINARY && (tag_of(n, R_OP) == V_AND || tag_of(n, R_OP) == V_OR)) {
            const Node *right = required(n, R_RHS);
            n = name->first->span.start < right->first->span.start ? required(n, R_LHS) : right;
        } else {
            return false;
        }
    }
    return true;
}

static const BuildCondition *read_expression(Module *m, const Node *n, size_t depth) {
    if (depth >= 128) {
        return asked(m, n);
    }
    if (n->kind == N_PAREN) {
        return read_expression(m, required(n, R_INNER), depth + 1);
    }
    if (n->kind == N_NAME) {
        const Text name = spelling(&m->syntax, n->first);
        if (equals(name, "test")) {
            return test_condition(m);
        }
        if (equals(name, "bench")) {
            return platform(m, BUILT_FOR, BENCHED);
        }
    }
    if (n->kind == N_UNARY && tag_of(n, R_OP) == V_NOT) {
        return opposite(m, read_expression(m, required(n, R_OPERAND), depth + 1));
    }
    if (n->kind == N_BINARY) {
        const Tag op = tag_of(n, R_OP);
        const Node *left = required(n, R_LHS);
        const Node *right = required(n, R_RHS);
        if (op == V_AND || op == V_OR) {
            const BuildCondition *a = read_expression(m, left, depth + 1);
            const BuildCondition *b = read_expression(m, right, depth + 1);
            return pair(m, op == V_AND ? AND : OR, a, b);
        }
        if (op == V_EQ || op == V_NE) {
            const BuildCondition *what = variant(m, target(m, left), right);
            if (!what) {
                what = variant(m, target(m, right), left);
            }
            if (what) {
                return op == V_EQ ? what : opposite(m, what);
            }
        }
    }
    const Item *item = path_item(m, n);
    if (item && item->node->kind == N_COMPTIME_LET) {
        const Package *p = item->module->scope->package;
        if (p->manifest.options && item->module == p->modules) {
            return asked(m, n);
        }
        Constant *value = item->value.constant;
        if (!value->condition) {
            value->condition = asked(m, n);
            value->condition =
                read_expression(item->module, required(item->node, R_VALUE), depth + 1);
        }
        return value->condition;
    }
    return asked(m, n);
}
const BuildCondition *condition(Module *m, const Node *n) {
    return read_expression(m, n, 0);
}

static const BuildCondition *pattern(Module *m, const Node *value, const Node *pat) {
    if (pat->kind == N_BINARY && tag_of(pat, R_OP) == V_BIT_OR) {
        const BuildCondition *a = pattern(m, value, required(pat, R_LHS));
        const BuildCondition *b = pattern(m, value, required(pat, R_RHS));
        return a && b ? pair(m, OR, a, b) : NULL;
    }
    if (pat->kind == N_TRUE || pat->kind == N_FALSE) {
        for (const Token *t = value->first; t <= value->last; ++t) {
            if (t->kind == T_IDENT && (equals(spelling(&m->syntax, t), "test") ||
                                       equals(spelling(&m->syntax, t), "bench"))) {
                return NULL;
            }
        }
        const BuildCondition *term = condition(m, value);
        return pat->kind == N_TRUE ? term : opposite(m, term);
    }
    return variant(m, target(m, value), pat);
}
const BuildCondition *arm_condition(Module *m, const Node *values, const Node *patterns) {
    const BuildCondition *test = NULL;
    for (; values && patterns; values = values->next, patterns = patterns->next) {
        if (patterns->kind == N_WILDCARD) {
            continue;
        }
        const BuildCondition *fact = pattern(m, values, patterns);
        if (!fact) {
            return NULL;
        }
        test = both(m, test, fact);
    }
    return test;
}
