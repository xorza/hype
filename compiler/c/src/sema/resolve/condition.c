#include "condition.h"
#include "base/arena.h"
#include "checker.h"
#include "path.h"
#include "scope.h"
#include "sema/hir/hir.h"
#include "sema/program/checked.h"
#include "sema/program/lang.h"
#include "sema/program/program.h"
#include "source/text.h"
#include "syntax/node.h"
#include "syntax/token.h"
#include "target/platform.h"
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
// How many constants that name one another are followed: past them, as where they are in a circle,
// the constant itself is what is asked.
// Of how many facts what a constant holds is written at most: a longer one is what is asked, as
// each name in it may stand for as many again.
enum { BINDING_DEPTH_MAX = 16, FACT_COUNT_MAX = 256 };
struct FollowedFacts {
    BuildFacts facts;
    bool known, too_long;
};
enum { SHIPPED, TESTED, BENCHED, MODE_COUNT };
enum { BUILD_COUNT = (OS_WINDOWS + 1) * (ARCH_X86_64 + 1) * MODE_COUNT, ASKED_MAX = 16 };
static const unsigned all_builds = (1U << (unsigned)BUILD_COUNT) - 1U;
typedef enum { BUILT_FOR, ON_OS, ON_ARCH } Selection;
typedef enum { PLATFORM, ASKED, AND, OR } Form;
typedef struct Question Question;
struct BuildCondition {
    Form form;
    // Of a pair, of how many facts it is written, one counted again wherever it stands.
    size_t fact_count;
    union {
        struct {
            unsigned mask;
            Selection selection;
            unsigned index;
            bool negated;
        } platform;
        struct {
            const Question *question;
            bool negated;
        } asked;
        struct {
            const BuildCondition *left, *right;
        } pair;
    } value;
};

enum { QUESTION_BUCKETS = 127 };
// An expression that a condition asks, once for all that write it alike: in the first one's words.
struct Question {
    const char *key, *written;
    Question *next;
};

typedef struct {
    const Question *asked[ASKED_MAX];
    size_t count;
} Questions;

static size_t index_of(const Questions *set, const Question *question) {
    for (size_t i = 0; i < set->count; i++) {
        if (set->asked[i] == question) {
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
        const Question *question = term->value.asked.question;
        if (index_of(set, question) == set->count) {
            if (set->count == ASKED_MAX) {
                return false;
            }
            set->asked[set->count++] = question;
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
        const size_t i = index_of(set, term->value.asked.question);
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
               a->value.asked.question == b->value.asked.question;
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
    const unsigned end = 1U << set.count;
    for (unsigned answers = 0; answers < end; ++answers) {
        if (builds(known, &set, answers) & ~builds(needed, &set, answers)) {
            return false;
        }
    }
    return true;
}

static const BuildCondition *make(Module *m, BuildCondition value) {
    BuildCondition *term = NEW(m->syntax->arena, BuildCondition, 1);
    *term = value;
    return term;
}
static size_t fact_count(const BuildCondition *term) {
    if (!term) {
        return 0;
    }
    return term->form == AND || term->form == OR ? term->fact_count : 1;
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
    return make(m, (BuildCondition){.form = form,
                                    .fact_count = fact_count(a) + fact_count(b),
                                    .value.pair = {.left = a, .right = b}});
}
const BuildCondition *both(Module *m, const BuildCondition *left, const BuildCondition *right) {
    if (!left || !right) {
        return left ? left : right;
    }
    return pair(m, AND, left, right);
}
static const BuildCondition *either(Module *m, const BuildCondition *left,
                                    const BuildCondition *right) {
    return left && right ? pair(m, OR, left, right) : NULL;
}
static BuildFacts atom(Module *m, const BuildCondition *term) {
    BuildCondition inverse = *term;
    if (term->form == ASKED) {
        inverse.value.asked.negated = true;
    } else {
        assert(term->form == PLATFORM);
        inverse.value.platform.mask ^= all_builds;
        inverse.value.platform.negated = true;
    }
    return (BuildFacts){.taken = term, .missed = make(m, inverse)};
}
static BuildFacts negated(BuildFacts facts) {
    return (BuildFacts){.taken = facts.missed, .missed = facts.taken};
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
        const char *value = term->value.asked.question->written;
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

const BuildCondition *test_condition(Module *m, Tag kind) {
    return platform(m, BUILT_FOR, kind == V_TEST ? TESTED : BENCHED);
}
static Checker in_module(const Checker *c, Module *m) {
    return (Checker){.module = m, .syntax = m->syntax, .arena = c->arena};
}

// The words of `n`, with one blank between them.
static const char *words(const Syntax *s, const Node *n) {
    const Text source = span_text(s, span_of(n));
    Buffer out = {.arena = s->arena};
    size_t end = 0;
    bool blank = false;
    while (end < source.length) {
        const size_t start = end;
        if (white_space(scalar(source.data, &end))) {
            blank = true;
            continue;
        }
        if (blank) {
            repeat(&out, ' ', 1);
            blank = false;
        }
        append(&out, (Text){.data = source.data + start, .length = end - start});
    }
    repeat(&out, 0, 1);
    return out.data;
}
static const Question *question(Checked *checked, const char *key, const Syntax *s, const Node *n) {
    if (!checked->questions) {
        checked->questions = (Question **)NEW(s->arena, Question *, QUESTION_BUCKETS);
        memset((void *)checked->questions, 0, sizeof(Question *) * QUESTION_BUCKETS);
    }
    Question **head = &checked->questions[name_hash(key) % QUESTION_BUCKETS];
    for (Question *q = *head; q; q = q->next) {
        if (!strcmp(q->key, key)) {
            return q;
        }
    }
    Question *made = NEW(s->arena, Question, 1);
    *made = (Question){.key = key, .written = words(s, n), .next = *head};
    *head = made;
    return made;
}
static void push_tokens(const Syntax *s, const Token *from, const Token *end, Buffer *key) {
    for (const Token *t = from; t < end; ++t) {
        if (t->kind != T_NL) {
            const Text text = spelling(s, t);
            decimal(key, text.length);
            repeat(key, ':', 1);
            append(key, text);
            repeat(key, ' ', 1);
        }
    }
}
// Appends the tokens of `n`, each item as what it is wherever it is named. Whether none is of a
// body, which is another thing elsewhere.
static bool push_key(const Checker *c, const Node *n, Buffer *key) {
    const Syntax *s = c->syntax;
    const ItemPath path = read_path(c, n);
    if (path.kind == PATH_BODY && n->kind == N_NAME) {
        return false;
    }
    if (path.kind == PATH_ITEM || path.kind == PATH_UNSEEN) {
        const Item *item = path.item;
        decimal(key, item->module->scope->package->index);
        repeat(key, '/', 1);
        write_string(key, item->module->name);
        repeat(key, '.', 1);
        write_string(key, item->name);
        repeat(key, ' ', 1);
        return true;
    }
    const Token *next = n->first;
    for (size_t i = 0; i < n->count; ++i) {
        const Field *field = &n->fields[i];
        if (field->kind != CHILD && field->kind != LIST) {
            continue;
        }
        for (const Node *part = field->value.node; part; part = part->next) {
            assert(part->first >= next);
            push_tokens(s, next, part->first, key);
            if (!push_key(c, part, key)) {
                return false;
            }
            next = part->last + 1;
        }
    }
    push_tokens(s, next, n->last + 1, key);
    return true;
}
static BuildFacts asked(const Checker *c, const Node *n) {
    Module *m = c->module;
    const Syntax *s = m->syntax;
    Buffer key = {.arena = s->arena};
    if (!push_key(c, n, &key)) {
        return (BuildFacts){0};
    }
    repeat(&key, 0, 1);
    const BuildCondition term = {
        .form = ASKED, .value.asked = {.question = question(m->scope->checked, key.data, s, n)}};
    return atom(m, make(m, term));
}

static Lang target(const Checker *from, const Node *n, size_t names) {
    Checker c = *from;
    for (; names <= BINDING_DEPTH_MAX; ++names) {
        while (n->kind == N_PAREN) {
            n = required(n, R_INNER);
        }
        if (n->kind == N_CALL) {
            const Item *f = read_path(&c, required(n, R_CALLEE)).item;
            if (f && f->node->kind == N_FN) {
                const Lang which = !strcmp(f->name, "target_os")     ? LI_OS
                                   : !strcmp(f->name, "target_arch") ? LI_ARCH
                                                                     : LI_NONE;
                const Item *declared = c.module->scope->lang->items[which];
                if (declared && declared->module->scope->package == f->module->scope->package) {
                    return which;
                }
            }
            break;
        }
        const Item *item = read_path(&c, n).item;
        if (!item || item->node->kind != N_COMPTIME_LET) {
            break;
        }
        n = required(item->node, R_VALUE);
        c = in_module(&c, item->module);
    }
    return LI_NONE;
}
static BuildFacts variant(const Checker *c, Lang which, const Node *n) {
    const BuildFacts nothing = {0};
    Module *m = c->module;
    if (which == LI_NONE) {
        return nothing;
    }
    if (n->kind == N_FIELD) {
        const Item *base = read_path(c, required(n, R_BASE)).item;
        const Item *item = m->scope->lang->items[which];
        if (!base || !item || base->node != item->node) {
            return nothing;
        }
    } else if (n->kind != N_VARIANT_NAME) {
        return nothing;
    }
    const Text name = spelling(m->syntax, n->last);
    if (which == LI_OS) {
        for (unsigned i = 0; i <= OS_WINDOWS; ++i) {
            if (equals(name, os_variant((Os)i))) {
                return atom(m, platform(m, ON_OS, i));
            }
        }
    }
    if (which == LI_ARCH) {
        for (unsigned i = 0; i <= ARCH_X86_64; ++i) {
            if (equals(name, arch_variant((Arch)i))) {
                return atom(m, platform(m, ON_ARCH, i));
            }
        }
    }
    return nothing;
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

typedef enum {
    // Whether tests or benchmarks are built, where the condition itself is written.
    BUILD_WORD,
    // A name like any other, in what a constant holds and what a `comptime match` is of.
    PLAIN_NAME
} TestIs;
static bool known(BuildFacts facts) {
    return facts.taken || facts.missed;
}
// A value that patterns are held to, read where the first of them asks, and once for all.
typedef struct {
    const Node *node;
    // How many constants led to it.
    size_t names;
    BuildFacts facts;
    bool is_read;
} Matched;
static BuildFacts pattern(const Checker *c, Matched *value, const Node *pat);
// `names` is how many constants led to `n`.
static BuildFacts read_expression(const Checker *c, const Node *n, TestIs test, size_t names) {
    Module *m = c->module;
    if (n->kind == N_PAREN) {
        return read_expression(c, required(n, R_INNER), test, names);
    }
    if (n->kind == N_NAME && test == BUILD_WORD) {
        const Text name = spelling(c->syntax, n->first);
        if (equals(name, "test")) {
            return atom(m, test_condition(m, V_TEST));
        }
        if (equals(name, "bench")) {
            return atom(m, test_condition(m, V_BENCH));
        }
    }
    if (n->kind == N_UNARY && tag_of(n, R_OP) == V_NOT) {
        return negated(read_expression(c, required(n, R_OPERAND), test, names));
    }
    if (n->kind == N_BINARY) {
        const Tag op = tag_of(n, R_OP);
        const Node *left = required(n, R_LHS);
        const Node *right = required(n, R_RHS);
        if (op == V_AND || op == V_OR) {
            const BuildFacts a = read_expression(c, left, test, names);
            const BuildFacts b = read_expression(c, right, test, names);
            if (op == V_AND) {
                return (BuildFacts){.taken = both(m, a.taken, b.taken),
                                    .missed = either(m, a.missed, b.missed)};
            }
            return (BuildFacts){.taken = either(m, a.taken, b.taken),
                                .missed = both(m, a.missed, b.missed)};
        }
        if (op == V_EQ || op == V_NE) {
            BuildFacts what = variant(c, target(c, left, names), right);
            if (!known(what)) {
                what = variant(c, target(c, right, names), left);
            }
            if (known(what)) {
                return op == V_EQ ? what : negated(what);
            }
        }
    }
    if (n->kind == N_IS) {
        Matched value = {.node = required(n, R_VALUE), .names = names};
        const BuildFacts told = pattern(c, &value, required(n, R_PATTERN));
        const BuildFacts itself = asked(c, n);
        return (BuildFacts){.taken = told.taken ? told.taken : itself.taken,
                            .missed = told.missed ? told.missed : itself.missed};
    }
    const Item *item = read_path(c, n).item;
    if (item && item->node->kind == N_COMPTIME_LET && names < BINDING_DEPTH_MAX) {
        const Package *p = item->module->scope->package;
        if (p->manifest.options && item->module == p->modules) {
            return asked(c, n);
        }
        Constant *value = item->value.constant;
        if (!value->facts) {
            value->facts = NEW(c->arena, FollowedFacts, BINDING_DEPTH_MAX);
            memset(value->facts, 0, BINDING_DEPTH_MAX * sizeof *value->facts);
        }
        FollowedFacts *read = &value->facts[names];
        if (!read->known) {
            const Checker of_constant = in_module(c, item->module);
            read->facts =
                read_expression(&of_constant, required(item->node, R_VALUE), PLAIN_NAME, names + 1);
            read->too_long = fact_count(read->facts.taken) > FACT_COUNT_MAX ||
                             fact_count(read->facts.missed) > FACT_COUNT_MAX;
            read->known = true;
        }
        return read->too_long ? asked(c, n) : read->facts;
    }
    return asked(c, n);
}
BuildFacts condition(const Checker *c, const Node *n) {
    return read_expression(c, n, BUILD_WORD, 0);
}

static BuildFacts pattern(const Checker *c, Matched *value, const Node *pat) {
    if (pat->kind == N_PAREN) {
        return pattern(c, value, required(pat, R_INNER));
    }
    if (pat->kind == N_BINARY && tag_of(pat, R_OP) == V_BIT_OR) {
        const BuildFacts a = pattern(c, value, required(pat, R_LHS));
        const BuildFacts b = pattern(c, value, required(pat, R_RHS));
        return (BuildFacts){.taken = either(c->module, a.taken, b.taken),
                            .missed = both(c->module, a.missed, b.missed)};
    }
    if (pat->kind == N_TRUE || pat->kind == N_FALSE) {
        if (!value->is_read) {
            value->facts = read_expression(c, value->node, PLAIN_NAME, value->names);
            value->is_read = true;
        }
        return pat->kind == N_TRUE ? value->facts : negated(value->facts);
    }
    return variant(c, target(c, value->node, value->names), pat);
}
BuildFacts arm_facts(const Checker *c, const Node *values, const Node *patterns) {
    BuildFacts all = {0};
    bool first = true;
    for (; values && patterns; values = values->next, patterns = patterns->next) {
        // It never misses, so another pattern of the arm does.
        if (patterns->kind == N_WILDCARD) {
            continue;
        }
        Matched value = {.node = values};
        const BuildFacts one = pattern(c, &value, patterns);
        all.taken = both(c->module, all.taken, one.taken);
        all.missed = first ? one.missed : either(c->module, all.missed, one.missed);
        first = false;
    }
    return all;
}
