#include "item.h"
#include "expression.h"
#include "node.h"
#include "number_text.h"
#include "parser.h"
#include "source/diagnostic.h"
#include "source/text.h"
#include "syntax_error.h"
#include "token.h"

typedef struct {
    Node *docs, *attributes, *when;
} Marks;
#define MARKS(m)                                                                                   \
    LIST_OF(DOCS, (m).docs), LIST_OF(ATTRIBUTES, (m).attributes), CHILD_OF(WHEN, (m).when)

static bool at_when(const Parser *p) {
    return peek(p) == T_AT && nth(p, 1) == T_IDENT && equals(spelling(p->s, p->at + 1), "when");
}
static Node *when_marker(Parser *p) {
    const Token *start = p->at;
    p->at += 2;
    Node *condition = NULL;
    if (expect(p, T_LP)) {
        condition = expression(p);
        expect(p, T_RP);
    } else {
        condition = leaf(p, start, N_ERROR);
    }
    return MAKE(p, start, WHEN, CHILD_OF(CONDITION, condition));
}
Node *module_when(Parser *p) {
    newlines(p);
    if (!at_when(p)) {
        return NULL;
    }
    size_t depth = 0, i = 2;
    for (;; i++) {
        const Kind k = nth(p, i);
        if (k == T_LP) {
            depth++;
        }
        if (k == T_RP) {
            if (depth <= 1) {
                break;
            }
            --depth;
        }
        if (k == T_NL || k == T_EOF) {
            return NULL;
        }
    }
    if (nth(p, i + 1) != T_IDENT || !equals(spelling(p->s, p->at + i + 1), "module") ||
        (nth(p, i + 2) != T_NL && nth(p, i + 2) != T_EOF)) {
        return NULL;
    }
    Node *marker = when_marker(p);
    bump(p);
    return marker;
}
static Marks annotations(Parser *p, Node *doc) {
    List attributes = {0};
    Node *when = NULL;
    while (peek(p) == T_AT) {
        const Token *start = p->at;
        if (at_when(p)) {
            Node *marker = when_marker(p);
            if (when) {
                problem(p, start, ERR_WHEN_TWICE);
            } else {
                when = marker;
            }
        } else {
            bump(p);
            const Reads around = p->reads;
            p->reads = READS_TYPE;
            Node *value = postfix(p);
            p->reads = around;
            add(&attributes, MAKE(p, start, ATTRIBUTE, CHILD_OF(VALUE, value)));
        }
        newlines(p);
    }
    return (Marks){.docs = doc, .attributes = attributes.head, .when = when};
}
static Node *attributes_only(Parser *p) {
    const Marks m = annotations(p, NULL);
    if (m.when) {
        problem(p, m.when->first, ERR_WHEN_PLACE);
    }
    return m.attributes;
}
static bool at_local(const Parser *p, size_t n) {
    return nth(p, n) == T_IDENT && nth(p, n + 1) != T_EOF && is_local(p->s, p->at + n);
}
static bool at_gpu(const Parser *p, size_t n) {
    return nth(p, n) == T_IDENT && nth(p, n + 1) != T_EOF && is_gpu(p->s, p->at + n);
}
static Tag visibility(Parser *p) {
    if (eat(p, T_EXPORT)) {
        return V_EXPORTED;
    }
    if (at_local(p, 0)) {
        bump(p);
        return V_PARENT;
    }
    if (!eat(p, T_PUB)) {
        return V_PRIVATE;
    }
    if (!eat(p, T_LP)) {
        return V_PACKAGE;
    }
    problem(p, p->at - 1, ERR_PUB_OF_OTHER);
    if (peek(p) != T_RP && peek(p) != T_NL) {
        bump(p);
    }
    expect(p, T_RP);
    return V_PACKAGE;
}

static bool at_function(const Parser *p) {
    size_t n = 0;
    bool unsafe = false;
    for (;; n++) {
        const Kind k = nth(p, n);
        if (k == T_PUB && nth(p, n + 1) == T_LP) {
            n += 3;
        } else if (k == T_UNSAFE) {
            unsafe = true;
        } else if (k == T_EXTERN) {
            return true;
        } else if (k != T_COMPTIME && k != T_ASYNC && k != T_PUB && k != T_EXPORT &&
                   !at_local(p, n) && !at_gpu(p, n)) {
            break;
        }
    }
    return nth(p, n) == T_FN &&
           (unsafe || nth(p, n + 1) == T_IDENT || nth(p, n + 1) == T_NAME_OPEN);
}
static bool unsafe_type(const Parser *p) {
    return peek(p) == T_UNSAFE && (nth(p, 1) == T_IMPL || nth(p, 1) == T_TRAIT);
}
static bool at_test(const Parser *p) {
    return (nth(p, 1) == T_STR_START || nth(p, 1) == T_BLOCK_START) &&
           (at_word(p, "test") || at_word(p, "bench"));
}
static bool at_alias(const Parser *p) {
    return at_word(p, "type") && nth(p, 1) == T_IDENT;
}
bool at_item(const Parser *p) {
    switch (peek(p)) {
    case T_FN:
    case T_COMPTIME:
    case T_ASYNC:
    case T_UNSAFE:
    case T_EXTERN:
        return unsafe_type(p) || at_function(p);
    case T_STRUCT:
    case T_ENUM:
    case T_TRAIT:
    case T_EFFECT:
    case T_IMPL:
    case T_USE:
    case T_PUB:
    case T_EXPORT:
    case T_AT:
        return true;
    default:
        return at_alias(p) || at_test(p) || at_local(p, 0) || (at_gpu(p, 0) && at_function(p));
    }
}
bool at_constant(const Parser *p) {
    const Kind next = nth(p, 1);
    return peek(p) == T_COMPTIME && next != T_IF && next != T_FOR && next != T_MATCH;
}
static bool plain(Text text) {
    for (size_t i = 0; i < text.length;) {
        const uint32_t c = scalar(text.data, &i);
        if (c == '\\' || c < 32 || (c >= 127 && c < 160)) {
            return false;
        }
    }
    return true;
}
static const Token *plain_text(Parser *p, SyntaxError error) {
    if (nth(p, 1) == T_STR_TEXT && nth(p, 2) == T_STR_END && plain(spelling(p->s, p->at + 1))) {
        p->at += 3;
        return p->at - 2;
    }
    problem(p, p->at, error);
    string_literal(p);
    return NULL;
}

static Node *bare(Parser *p) {
    const Token *start = p->at;
    const NodeKind kind = name(p) ? N_NAME : N_ERROR;
    return leaf(p, start, kind);
}
static Node *use_path(Parser *p, const Token *start) {
    const Token *first = name(p);
    if (!first) {
        return error_line(p, start);
    }
    Node *path = leaf(p, first, N_NAME);
    Node *names = NULL;
    while (eat(p, T_DOT)) {
        if (peek(p) == T_LC) {
            if (nth(p, 1) == T_RC) {
                bump(p);
                expected(p, EXPECT_TOKEN, T_IDENT);
                bump(p);
            } else {
                const Token *open = p->at;
                const size_t errors = p->s->problems.count;
                names = braces(p, bare);
                if (names && !names->next && p->s->problems.count == errors) {
                    problem(p, open, ERR_ONE_IN_BRACES);
                }
            }
            break;
        }
        const Token *field = name(p);
        if (!field) {
            break;
        }
        path = MAKE(p, first, FIELD, CHILD_OF(BASE, path), TOKEN_OF(NAME, field));
    }
    return MAKE(p, start, USE, CHILD_OF(PATH, path), LIST_OF(NAMES, names));
}

// Whether what `n` spells is a type and never a trait: one of the language's names, which no
// program declares, or a form that no name has. A name that a program gave a type looks as a
// trait's does.
static bool no_trait(const Parser *p, const Node *n) {
    if (n->kind == N_NAME) {
        const Text name = spelling(p->s, n->first);
        return equals(name, "bool") || equals(name, "char") || equals(name, "Str") ||
               equals(name, "Never") || equals(name, "f16") || equals(name, "f32") ||
               equals(name, "f64") || int_suffix(name);
    }
    return n->kind != N_FIELD && n->kind != N_GENERIC && n->kind != N_BINARY &&
           n->kind != N_PAREN && n->kind != N_ERROR;
}
static Node *generic(Parser *p) {
    const Token *start = p->at;
    Node *attrs = attributes_only(p);
    if (peek(p) == T_COMPTIME) {
        problem(p, p->at, ERR_COMPTIME_IN_ANGLES);
        bump(p);
    }
    const Token *id = name(p);
    if (!id) {
        return leaf(p, start, N_ERROR);
    }
    Node *bound = eat(p, T_COLON) ? ty(p) : NULL;
    if (bound && no_trait(p, bound)) {
        if (attrs) {
            problem(p, id, ERR_UNMARKABLE);
        }
        return MAKE(p, start, VALUE_PARAM, TOKEN_OF(NAME, id), CHILD_OF(TY, bound));
    }
    Node *def = eat(p, T_EQ) ? ty(p) : NULL;
    return MAKE(p, start, TYPE_PARAM, LIST_OF(ATTRIBUTES, attrs), TOKEN_OF(NAME, id),
                CHILD_OF(BOUND, bound), CHILD_OF(DEFAULT, def));
}
static Node *generics(Parser *p) {
    return type_list(p, generic);
}
Node *param(Parser *p) {
    if (peek(p) == T_COMPTIME) {
        problem(p, p->at, ERR_COMPTIME_PARAM);
        bump(p);
    }
    const Token *start = p->at;
    const Tag mutability = eat(p, T_MUT) ? V_MUTABLE : V_SHARED;
    const Token *id = name(p);
    if (!id) {
        return leaf(p, start, N_ERROR);
    }
    expect(p, T_COLON);
    Node *type = ty(p);
    return MAKE(p, start, PARAM, TAG_OF(MUTABILITY, mutability), TOKEN_OF(NAME, id),
                CHILD_OF(TY, type));
}
static Node *borrowed_name(Parser *p) {
    const Token *start = p->at;
    if (eat(p, T_STATIC)) {
        return leaf(p, start, N_STATIC);
    }
    if (!at_word(p, "inner") || nth(p, 1) != T_LP) {
        return bare(p);
    }
    p->at += 2;
    Node *arg = bare(p);
    expect(p, T_RP);
    return MAKE(p, start, INNER, CHILD_OF(PARAM, arg));
}
Node *borrowed(Parser *p, const Node *ret) {
    if (!ret || !at_word(p, "from")) {
        return NULL;
    }
    bump(p);
    const Token *start = p->at;
    if (!eat(p, T_LP)) {
        return borrowed_name(p);
    }
    Node *names = commas(p, T_RP, borrowed_name);
    if (!names || !names->next) {
        problem(p, start, ERR_FROM_IN_PARENS);
    }
    return names;
}
static Node *used_effect(Parser *p) {
    const Token *start = p->at;
    const Tag form = eat(p, T_DYN) ? V_DYN : V_PLAIN;
    if (peek(p) == T_IMPL) {
        problem(p, p->at, ERR_IMPL_OF_EFFECT);
        bump(p);
    }
    Node *effect = NULL;
    if (enter(p)) {
        effect = postfix(p);
        --p->depth;
    } else {
        effect = leaf(p, p->at, N_ERROR);
    }
    return MAKE(p, start, USED_EFFECT, TAG_OF(FORM, form), CHILD_OF(EFFECT, effect));
}
static Node *effect_list(Parser *p) {
    if (nth(p, 1) == T_RC) {
        problem(p, p->at, ERR_EMPTY_EFFECTS);
    }
    return braces(p, used_effect);
}
// Whether the `{` here opens a list of effects: names and their types alone, up to the `}` that a
// `(` follows.
bool at_effects(const Parser *p) {
    if (peek(p) != T_LC) {
        return false;
    }
    for (size_t n = 1;; ++n) {
        switch (nth(p, n)) {
        case T_IDENT:
        case T_DOT:
        case T_COMMA:
        case T_DYN:
        case T_IMPL:
        case T_LT:
        case T_GT:
        case T_LB:
        case T_RB:
        case T_NL:
            break;
        case T_RC:
            return nth(p, n + 1) == T_LP;
        default:
            return false;
        }
    }
}
Node *effects(Parser *p) {
    return at_effects(p) ? effect_list(p) : NULL;
}
Node *marks(Parser *p) {
    List list = {0};
    while (eat(p, T_PLUS)) {
        const Token *start = name(p);
        if (!start) {
            break;
        }
        add(&list, leaf(p, start, N_NAME));
    }
    return list.head;
}

typedef struct {
    Tag visibility, stage, asyncness, safety, linkage;
    const Token *library;
} Words;
static Words words(Parser *p, Tag visible) {
    Words w = {.visibility = visible,
               .stage = V_ANY,
               .asyncness = V_PLAIN,
               .safety = V_SAFE,
               .linkage = V_OWN,
               .library = NULL};
    if (!at_function(p)) {
        return w;
    }
    unsigned previous = 0;
    for (;;) {
        unsigned order = 0;
        switch (peek(p)) {
        case T_PUB:
        case T_EXPORT:
            break;
        case T_COMPTIME:
            order = 1;
            w.stage = V_COMPTIME;
            break;
        case T_ASYNC:
            order = 2;
            w.asyncness = V_ASYNC;
            break;
        case T_UNSAFE:
            order = 3;
            w.safety = V_UNSAFE;
            break;
        case T_EXTERN:
            order = 4;
            w.linkage = V_EXTERN;
            break;
        default:
            if (at_gpu(p, 0)) {
                // No function is this and `comptime`, so the two have one place.
                order = 1;
                w.stage = V_GPU;
            } else if (!at_local(p, 0)) {
                return w;
            }
        }
        if (order <= previous) {
            problem(p, p->at, ERR_WORD_ORDER);
        }
        previous = order;
        if (!order) {
            w.visibility = visibility(p);
        } else {
            bump(p);
        }
        if (order == 4 && peek(p) == T_STR_START) {
            w.library = plain_text(p, ERR_LIBRARY_NAME);
        }
    }
}
static Node *function(Parser *p, const Token *start, Marks m, Words w) {
    bump(p);
    Node *made = p->names_functions && at_made_name(p) ? pieced_name(p) : NULL;
    const Token *id = made ? made->first : name(p);
    if (!id) {
        return error_line(p, start);
    }
    Node *types = generics(p);
    Node *named = effects(p);
    const Token *variadic = NULL;
    Node *params = expect(p, T_LP)
                       ? sequence(p, COMMA_LIST, T_RP, param, (Items){.variadic = &variadic})
                       : NULL;
    Node *ret = eat(p, T_ARROW) ? ty(p) : NULL;
    refuse_unit(p, ret);
    Node *from = borrowed(p, ret);
    Node *body = peek(p) == T_LC ? block(p) : NULL;
    return MAKE(p, start, FN, MARKS(m), TAG_OF(VISIBILITY, w.visibility), TAG_OF(STAGE, w.stage),
                TAG_OF(ASYNCNESS, w.asyncness), TAG_OF(SAFETY, w.safety),
                TAG_OF(LINKAGE, w.linkage), TOKEN_OF(LIBRARY, w.library), TOKEN_OF(NAME, id),
                CHILD_OF(MADE_NAME, made), LIST_OF(GENERICS, types), LIST_OF(PARAMS, params),
                TOKEN_OF(VARIADIC, variadic), CHILD_OF(RET, ret), LIST_OF(FROM, from),
                LIST_OF(EFFECTS, named), CHILD_OF(BODY, body));
}
static Node *extern_let(Parser *p, const Token *start, Marks m, Words w) {
    const Tag mutability = bump(p)->kind == T_MUT ? V_MUTABLE : V_SHARED;
    const Token *id = name(p);
    if (!id) {
        return error_line(p, start);
    }
    expect(p, T_COLON);
    Node *type = ty(p);
    return MAKE(p, start, EXTERN_LET, MARKS(m), TAG_OF(VISIBILITY, w.visibility),
                TAG_OF(SAFETY, w.safety), TOKEN_OF(LIBRARY, w.library),
                TAG_OF(MUTABILITY, mutability), TOKEN_OF(NAME, id), CHILD_OF(TY, type));
}
// Ends the line of a test's name where its `fn` starts the next: one with a name is another item.
static void head_below(Parser *p) {
    const size_t fn = nth(p, 1) == T_ASYNC ? 2 : 1;
    if (peek(p) == T_NL && nth(p, fn) == T_FN && nth(p, fn + 1) != T_IDENT) {
        bump(p);
    }
}
static Node *test_item(Parser *p, const Token *start, Marks m) {
    const Tag kind = at_word(p, "bench") ? V_BENCH : V_TEST;
    bump(p);
    const Token *before = p->at;
    const Token *id = plain_text(p, kind == V_TEST ? ERR_TEST_NAME : ERR_BENCH_NAME);
    Node *params = NULL, *named = NULL;
    head_below(p);
    const Tag asyncness = eat(p, T_ASYNC) ? V_ASYNC : V_PLAIN;
    const bool has_fn = expect(p, T_FN);
    if (has_fn) {
        named = effects(p);
        if (expect(p, T_LP)) {
            params = commas(p, T_RP, param);
        }
        if (peek(p) == T_ARROW) {
            problem(p, p->at, kind == V_TEST ? ERR_TEST_RESULT : ERR_BENCH_RESULT);
            bump(p);
            (void)ty(p);
        }
    }
    if (peek(p) != T_LC) {
        if (has_fn) {
            expected(p, EXPECT_TOKEN, T_LC);
        }
        return error_line(p, start);
    }
    Node *body = block(p);
    return MAKE(p, start, TEST, MARKS(m), TAG_OF(KIND, kind), TAG_OF(ASYNCNESS, asyncness),
                TOKEN_OF(NAME, id ? id : before), LIST_OF(PARAMS, params), LIST_OF(EFFECTS, named),
                CHILD_OF(BODY, body));
}

Node *member(Parser *p) {
    Node *doc = docs(p, T_DOC);
    const Token *start = p->at;
    if (peek(p) == T_COMPTIME) {
        stray(p, doc);
        return comptime(p, MEMBERS);
    }
    Node *attrs = attributes_only(p);
    const Tag visible = visibility(p);
    Node *field = member_name(p);
    expect(p, T_COLON);
    Node *type = ty(p);
    Node *def = eat(p, T_EQ) ? expression(p) : NULL;
    return MAKE(p, start, FIELD_DECL, LIST_OF(DOCS, doc), LIST_OF(ATTRIBUTES, attrs),
                TAG_OF(VISIBILITY, visible), CHILD_OF(NAME, field), CHILD_OF(TY, type),
                CHILD_OF(DEFAULT, def));
}
static Node *variant(Parser *p) {
    Node *doc = docs(p, T_DOC);
    const Token *start = p->at;
    Node *attrs = attributes_only(p);
    const Token *id = name(p);
    if (!id) {
        return leaf(p, start, N_ERROR);
    }
    Node *fields = NULL;
    if (peek(p) == T_LP) {
        if (nth(p, 1) == T_RP) {
            problem(p, p->at, ERR_EMPTY_FIELDS);
        }
        bump(p);
        fields = commas(p, T_RP, member);
    } else if (peek(p) == T_LC) {
        problem(p, p->at, ERR_VARIANT_IN_BRACES);
        fields = braces(p, member);
    }
    return MAKE(p, start, VARIANT, LIST_OF(DOCS, doc), LIST_OF(ATTRIBUTES, attrs),
                TOKEN_OF(NAME, id), LIST_OF(FIELDS, fields));
}

// Whether a `comptime if` or a `comptime for` is next, with documentation above it or not.
static bool at_loop_of_items(const Parser *p) {
    size_t ahead = 0;
    while (nth(p, ahead) == T_DOC) {
        ++ahead;
    }
    return nth(p, ahead) == T_COMPTIME && (nth(p, ahead + 1) == T_IF || nth(p, ahead + 1) == T_FOR);
}
static Node *block_item(Parser *p) {
    if (!at_loop_of_items(p)) {
        return item(p);
    }
    stray(p, docs(p, T_DOC));
    return comptime(p, ITEMS);
}
Node *item_body(Parser *p) {
    if (!expect(p, T_LC)) {
        return NULL;
    }
    List items = {0};
    while (at_entry(p)) {
        const Token *before = p->at;
        add(&items, block_item(p));
        end_line(p, before);
    }
    expect(p, T_RC);
    return items.head;
}

static Node *type_item(Parser *p, const Token *start, Marks m, Tag visible, Tag safety) {
    const Kind k = bump(p)->kind;
    const Token *id = name(p);
    if (!id) {
        return error_line(p, start);
    }
    if (k == T_EFFECT && (peek(p) == T_LB || peek(p) == T_LT)) {
        problem(p, p->at, ERR_GENERIC_EFFECT);
    }
    Node *types = generics(p);
    if (k == T_EFFECT && eat(p, T_EQ)) {
        Node *effects = effect_list(p);
        return MAKE(p, start, EFFECT_SET, MARKS(m), TAG_OF(VISIBILITY, visible), TOKEN_OF(NAME, id),
                    LIST_OF(EFFECTS, effects));
    }
    if (k == T_STRUCT) {
        Node *members = braces(p, member);
        return MAKE(p, start, STRUCT, MARKS(m), TAG_OF(VISIBILITY, visible), TOKEN_OF(NAME, id),
                    LIST_OF(GENERICS, types), LIST_OF(MEMBERS, members));
    }
    if (k == T_ENUM) {
        Node *variants = braces(p, variant);
        return MAKE(p, start, ENUM, MARKS(m), TAG_OF(VISIBILITY, visible), TOKEN_OF(NAME, id),
                    LIST_OF(GENERICS, types), LIST_OF(VARIANTS, variants));
    }
    Node *bounds = k == T_TRAIT && eat(p, T_COLON) ? ty(p) : NULL;
    Node *items = item_body(p);
    if (k == T_TRAIT) {
        return MAKE(p, start, TRAIT, MARKS(m), TAG_OF(VISIBILITY, visible), TAG_OF(SAFETY, safety),
                    TOKEN_OF(NAME, id), LIST_OF(GENERICS, types), CHILD_OF(BOUNDS, bounds),
                    LIST_OF(ITEMS, items));
    }
    return MAKE(p, start, EFFECT, MARKS(m), TAG_OF(VISIBILITY, visible), TOKEN_OF(NAME, id),
                LIST_OF(ITEMS, items));
}

static Node *constant(Parser *p, const Token *start, Marks m, Tag visible) {
    bump(p);
    if (peek(p) == T_BLANK) {
        // Nothing names it, so none is told of it.
        if (visible != V_PRIVATE || m.attributes) {
            problem(p, p->at, ERR_UNMARKABLE);
        }
        const Token *blank = bump(p);
        expect(p, T_EQ);
        Node *value = expression(p);
        return MAKE(p, start, COMPTIME_CHECK, LIST_OF(DOCS, m.docs), CHILD_OF(WHEN, m.when),
                    TOKEN_OF(NAME, blank), CHILD_OF(VALUE, value));
    }
    const Token *id = name(p);
    if (!id) {
        return error_line(p, start);
    }
    Node *type = eat(p, T_COLON) ? ty(p) : NULL;
    expect(p, T_EQ);
    Node *value = expression(p);
    return MAKE(p, start, COMPTIME_LET, MARKS(m), TAG_OF(VISIBILITY, visible), TOKEN_OF(NAME, id),
                CHILD_OF(TY, type), CHILD_OF(VALUE, value));
}
// A local constant stays inside the enclosing block's recovery boundary.
Node *parse_local_constant(Parser *p) {
    return constant(p, p->at, (Marks){0}, V_PRIVATE);
}
static Node *item_after(Parser *p, Node *doc) {
    const Token *start = p->at;
    const Marks m = annotations(p, doc);
    const Tag visible = visibility(p);
    const Token *before = p->at;
    const Words w = words(p, visible);
    const bool has_words = before != p->at;
    Tag safety = V_SAFE;
    if (unsafe_type(p)) {
        bump(p);
        safety = V_UNSAFE;
    }
    const Kind k = peek(p);
    if ((k == T_LET || k == T_MUT) && w.linkage == V_EXTERN && w.asyncness == V_PLAIN &&
        w.stage == V_ANY) {
        return extern_let(p, start, m, w);
    }
    const bool unmarked = !has_words && (k == T_USE || k == T_LET || k == T_MUT);
    if (((k == T_IMPL || at_alias(p) || at_test(p)) && visible != V_PRIVATE) ||
        (unmarked && p->at != start)) {
        problem(p, p->at, ERR_UNMARKABLE);
    } else if (m.when && at_alias(p)) {
        problem(p, m.when->first, ERR_WHEN_PLACE);
    }
    if (unmarked) {
        stray(p, doc);
    }
    if (k == T_FN) {
        return function(p, start, m, w);
    }
    if (has_words) {
        expected(p, EXPECT_TOKEN, T_FN);
        return error_line(p, start);
    }
    if (k == T_STRUCT || k == T_ENUM || k == T_TRAIT || k == T_EFFECT) {
        return type_item(p, start, m, visible, safety);
    }
    if (eat(p, T_IMPL)) {
        // A `[` here starts a slice, as in `impl [u8]`.
        Node *types = peek(p) == T_LT ? generics(p) : NULL;
        Node *named = peek(p) == T_LC ? effect_list(p) : NULL;
        Node *first = ty(p);
        Node *implemented = eat(p, T_FOR) ? first : NULL;
        Node *type = implemented ? ty(p) : first;
        Node *items = item_body(p);
        return MAKE(p, start, IMPL, MARKS(m), TAG_OF(SAFETY, safety), LIST_OF(GENERICS, types),
                    CHILD_OF(IMPLEMENTED, implemented), CHILD_OF(TY, type), LIST_OF(EFFECTS, named),
                    LIST_OF(ITEMS, items));
    }
    if (at_test(p)) {
        return test_item(p, start, m);
    }
    if (at_alias(p)) {
        bump(p);
        const Token *id = name(p);
        Node *bounds = eat(p, T_COLON) ? ty(p) : NULL;
        Node *type = eat(p, T_EQ) ? ty(p) : NULL;
        return MAKE(p, start, ASSOC_TYPE, LIST_OF(DOCS, doc), LIST_OF(ATTRIBUTES, m.attributes),
                    TOKEN_OF(NAME, id), CHILD_OF(BOUNDS, bounds), CHILD_OF(TY, type));
    }
    if (eat(p, T_USE)) {
        return use_path(p, start);
    }
    if (at_constant(p)) {
        return constant(p, start, m, visible);
    }
    if (k == T_LET || k == T_MUT) {
        return statement(p);
    }
    expected(p, EXPECT_ITEM, T_EOF);
    return error_line(p, start);
}

Node *item(Parser *p) {
    if (!enter(p)) {
        return leaf(p, p->at, N_ERROR);
    }
    Node *doc = docs(p, T_DOC);
    const Token *limit = p->limit, *sure = p->sure_end;
    const Cut *const cut = p->cuts ? &p->cuts[p->at - p->s->tokens] : NULL;
    if (cut && cut->lost) {
        const Token *first = cut->lost->brace;
        for (const Lost *lost = cut->lost; lost; lost = lost->next) {
            if (lost->brace < first) {
                first = lost->brace;
            }
            diagnose(p->s,
                     (Problem){.span = lost->brace->span,
                               .text = syntax_error(p->s, ERR_UNCLOSED, lost->brace->span.start)});
        }
        p->sure_end = first + 1;
        if (cut->end < limit) {
            p->limit = cut->end;
        }
    } else if (p->sure_end < limit) {
        p->sure_end = limit;
    }
    Node *node = item_after(p, doc);
    p->limit = limit;
    p->sure_end = sure;
    if (cut && cut->lost) {
        if (p->at < cut->end) {
            p->at = cut->end;
        }
        p->cut_at = p->at;
    }
    --p->depth;
    return node;
}
