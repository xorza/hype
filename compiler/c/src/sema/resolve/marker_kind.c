#include "marker_kind.h"
#include "source/diagnostic.h"
#include "source/source.h"
#include "source/text.h"
#include "syntax/node.h"
#include "syntax/token.h"
#include <assert.h>

typedef struct {
    // Empty for one of the program's own and one that is not known.
    const char *name;
    // Whether it is a name alone, and another where it takes something.
    bool bare;
    // Where it stands, as one that stands elsewhere is told.
    const char *place;
} MarkerSpec;

static const MarkerSpec specs[MARK_COUNT] = {
    [MARK_DERIVE] = {.name = "derive",
                     .bare = false,
                     .place = "`@derive` stands on a struct or an enum"},
    [MARK_LANG] =
        {.name = "lang",
         .bare = false,
         .place =
             "`@lang` stands on an item of a module, and on an `impl` block of a built-in type"},
    [MARK_PRELUDE] = {.name = "prelude",
                      .bare = true,
                      .place = "`@prelude` stands on an `export` item of `core`, whose name every "
                               "file then sees with no `use`"},
    [MARK_LAYOUT] = {.name = "layout",
                     .bare = false,
                     .place =
                         "`@layout(c)` stands on a struct: an enum's layout is the compiler's"},
    [MARK_DEPRECATED] =
        {.name = "deprecated",
         .bare = false,
         .place = "`@deprecated` stands on what the package names: a function, a type, a "
                  "trait, an effect, a `comptime` binding, a field or a variant"},
    [MARK_CASES] = {.name = "cases", .bare = false, .place = "`@cases` stands on a test"},
    [MARK_MUST_CLOSE] =
        {.name = "must_close",
         .bare = true,
         .place = "`@must_close` stands on a struct, an enum, a trait or a type parameter"},
    [MARK_MUST_READ] = {.name = "must_read",
                        .bare = true,
                        .place = "`@must_read` stands on a struct or an enum"},
    [MARK_SEALED] =
        {.name = "sealed",
         .bare = true,
         .place = "`@sealed` stands on an `export trait`, or on an `export struct` with no field"},
    [MARK_NON_EXHAUSTIVE] =
        {.name = "non_exhaustive",
         .bare = true,
         .place = "`@non_exhaustive` stands on an `export enum`, whose variants other "
                  "packages match"},
    [MARK_UNSIZED] = {.name = "unsized",
                      .bare = true,
                      .place = "`@unsized` stands on a trait, an associated type of one or a type "
                               "parameter"},
    [MARK_EXACT] = {.name = "exact",
                    .bare = true,
                    .place = "`@exact` stands on a type parameter of a struct or an enum"},
    [MARK_INTRINSIC] =
        {.name = "intrinsic",
         .bare = true,
         .place = "`@intrinsic` stands on a function of a library that the compiler has the "
                  "body of"},
    [MARK_INSTRUCTION] = {.name = "instruction",
                          .bare = false,
                          .place = "`@instruction` stands on a `gpu fn` with no body, of a module, "
                                   "a type or an impl of a trait"},
    [MARK_PRECISE] = {.name = "precise",
                      .bare = true,
                      .place = "`@precise` stands on a `gpu fn` with a body, whose operations on "
                               "floats it has done as they are written"},
    [MARK_UNIFORM] = {.name = "uniform",
                      .bare = false,
                      .place =
                          "`@uniform` stands on a `gpu fn` of a module, a type or an impl of a "
                          "trait, and says what of it is the same for the threads that call it"},
    [MARK_INLINE] = {.name = "inline",
                     .bare = true,
                     .place =
                         "`@inline` hints how fast a function should be, and stands on one with a "
                         "body"},
    [MARK_COLD] =
        {.name = "cold",
         .bare = true,
         .place = "`@cold` hints how fast a function should be, and stands on one with a body"},
    [MARK_PANICS_AT_CALLER] =
        {.name = "panics_at_caller",
         .bare = true,
         .place = "`@panics_at_caller` stands on a function with a body or of a trait, on none of "
                  "an `async fn`, a `gpu fn` and `main`, and that of an impl has it by its trait"},
    [MARK_DEFAULT] = {.name = "default",
                      .bare = true,
                      .place = "`@default` stands on the `impl` of an effect"},
    [MARK_OWN] =
        {.name = "",
         .bare = false,
         .place = "no such marker stands here: a program's own is of a field, a variant, a type or "
                  "a function"},
    [MARK_UNKNOWN] = {.name = "", .bare = false, .place = ""},
};

const Token *marker_name(const Node *attr) {
    const Node *n = required(attr, R_VALUE);
    if (n->kind == N_CALL) {
        n = required(n, R_CALLEE);
    }
    if (n->kind == N_GENERIC) {
        n = required(n, R_BASE);
    }
    return n->kind == N_FIELD ? token_of(n, R_NAME) : n->first;
}

MarkerKind marker_kind(const Syntax *s, const Node *attr) {
    const Node *value = required(attr, R_VALUE);
    const bool call = value->kind == N_CALL;
    const Node *named = call ? required(value, R_CALLEE) : value;
    if (named->kind == N_NAME) {
        const Text name = spelling(s, named->first);
        for (MarkerKind kind = MARK_DERIVE; kind < MARK_OWN; ++kind) {
            if (!equals(name, specs[kind].name)) {
                continue;
            }
            const bool lacks_trait = kind == MARK_DERIVE && !child_if_any(value, R_ARGS);
            return (call && specs[kind].bare) || lacks_trait ? MARK_UNKNOWN : kind;
        }
    }
    const Text name = spelling(s, marker_name(attr));
    return name.length && name.data[0] >= 'A' && name.data[0] <= 'Z' ? MARK_OWN : MARK_UNKNOWN;
}

bool takes_marker(MarkerKind kind, const Node *n, const Node *parent) {
    const bool adt = n->kind == N_STRUCT || n->kind == N_ENUM;
    const bool member = n->kind == N_FIELD_DECL || n->kind == N_VARIANT;
    const bool of_adt = parent->kind == N_STRUCT || parent->kind == N_ENUM;
    const bool item = adt || n->kind == N_FN || n->kind == N_TRAIT || n->kind == N_EFFECT ||
                      n->kind == N_COMPTIME_LET || n->kind == N_EXTERN_LET ||
                      n->kind == N_EFFECT_SET;
    const bool of_trait = parent->kind == N_IMPL && child(parent, R_IMPLEMENTED);
    const bool within =
        parent->kind == N_IMPL || parent->kind == N_TRAIT || parent->kind == N_EFFECT;
    switch (kind) {
    case MARK_DERIVE:
    case MARK_MUST_READ:
        return adt;
    case MARK_LANG:
        // The item it names is of one kind, which is asked where it is read.
        return (item && !within) || n->kind == N_IMPL;
    case MARK_PRELUDE:
        // The package and who sees it are asked where the item is declared.
        return item && !within;
    case MARK_LAYOUT:
        return n->kind == N_STRUCT;
    case MARK_DEPRECATED:
        return (item && !of_trait) || member;
    case MARK_CASES:
        return n->kind == N_TEST;
    case MARK_MUST_CLOSE:
        return adt || n->kind == N_TRAIT || n->kind == N_TYPE_PARAM;
    case MARK_SEALED:
        // What a struct holds says by its own visibility who makes one.
        return (n->kind == N_TRAIT || (n->kind == N_STRUCT && !child(n, R_MEMBERS))) &&
               tag_of(n, R_VISIBILITY) == V_EXPORTED;
    case MARK_NON_EXHAUSTIVE:
        return n->kind == N_ENUM && tag_of(n, R_VISIBILITY) == V_EXPORTED;
    case MARK_UNSIZED:
        return n->kind == N_TRAIT || n->kind == N_TYPE_PARAM || n->kind == N_ASSOC_TYPE;
    case MARK_EXACT:
        return n->kind == N_TYPE_PARAM && of_adt;
    case MARK_INTRINSIC:
        return n->kind == N_FN && tag_of(n, R_LINKAGE) != V_EXTERN;
    case MARK_INSTRUCTION:
        return n->kind == N_FN && tag_of(n, R_STAGE) == V_GPU && !child(n, R_BODY) &&
               parent->kind != N_TRAIT && parent->kind != N_EFFECT;
    case MARK_PRECISE:
        return n->kind == N_FN && tag_of(n, R_STAGE) == V_GPU && child(n, R_BODY);
    case MARK_UNIFORM:
        return n->kind == N_FN && tag_of(n, R_STAGE) == V_GPU && parent->kind != N_TRAIT &&
               parent->kind != N_EFFECT;
    case MARK_INLINE:
    case MARK_COLD:
        return n->kind == N_FN && child(n, R_BODY);
    case MARK_PANICS_AT_CALLER:
        // Whether it waits is asked where its signature is read.
        return n->kind == N_FN && tag_of(n, R_LINKAGE) != V_EXTERN && !of_trait;
    case MARK_DEFAULT:
        // That the trait is an effect is asked once the header is read.
        return n->kind == N_IMPL && child(n, R_IMPLEMENTED);
    case MARK_OWN:
        return adt || member || n->kind == N_FN;
    case MARK_UNKNOWN:
    case MARK_COUNT:
        break;
    }
    return false;
}

void misplaced_marker_at(Syntax *s, MarkerKind kind, Span at) {
    diagnose(s, (Problem){.span = at, .text = specs[kind].place});
}
void misplaced_marker(Syntax *s, const Node *attr) {
    misplaced_marker_at(s, marker_kind(s, attr), span_of(attr));
}

// Whether `n` is `name: "…"`, a text that says something and that nothing is put into.
static bool labeled_text(const Syntax *s, const Node *n, const char *name) {
    if (n->kind != N_LABELED || !equals(spelling(s, token_of(n, R_NAME)), name)) {
        return false;
    }
    const Node *value = required(n, R_VALUE);
    const Node *piece = value->kind == N_STR ? child(value, R_PIECES) : NULL;
    const bool says = piece != NULL;
    while (piece && piece->kind != N_SUBST) {
        piece = piece->next;
    }
    return says && !piece;
}
// Whether the marker `attr` is an `@instruction` of two texts.
static bool instruction(const Syntax *s, const Node *attr) {
    const Node *spirv = child_if_any(required(attr, R_VALUE), R_ARGS);
    return spirv && spirv->next && !spirv->next->next && labeled_text(s, spirv, "spirv") &&
           labeled_text(s, spirv->next, "metal");
}

bool says_uniform(const Syntax *s, const Node *attr) {
    static const char *const names[] = {"flow", "takes", "gives"};
    enum { NAME_COUNT = sizeof names / sizeof *names };
    bool said[NAME_COUNT] = {false};
    const Node *first = child_if_any(required(attr, R_VALUE), R_ARGS);
    for (const Node *arg = first; arg; arg = arg->next) {
        if (arg->kind != N_LABELED) {
            return false;
        }
        const Node *value = required(arg, R_VALUE);
        const Text level = span_text(s, span_of(value));
        if (value->kind != N_NAME ||
            !(equals(level, "group") || equals(level, "subgroup") || equals(level, "quad"))) {
            return false;
        }
        size_t nth = 0;
        while (nth < NAME_COUNT && !equals(spelling(s, token_of(arg, R_NAME)), names[nth])) {
            ++nth;
        }
        if (nth == NAME_COUNT || said[nth]) {
            return false;
        }
        said[nth] = true;
    }
    return first != NULL;
}

void place_markers(Syntax *s, const Node *n, const Node *parent) {
    if (n->kind == N_ASSOC_TYPE && parent->kind == N_IMPL) {
        // What an impl states an associated type to be takes none, which is told where it is read.
        return;
    }
    const bool parameter = n->kind == N_TYPE_PARAM || n->kind == N_VALUE_PARAM;
    if ((parent->kind == N_TRAIT || parent->kind == N_EFFECT) && n->kind != N_FN &&
        n->kind != N_ASSOC_TYPE && !parameter) {
        // So is what a trait and an effect hold none of.
        return;
    }
    if (parent->kind == N_IMPL && n->kind != N_FN && !parameter &&
        (n->kind != N_COMPTIME_LET || child(parent, R_IMPLEMENTED))) {
        // No block of its kind holds it, which is told where it is read.
        return;
    }
    const Node *firsts[MARK_COUNT] = {0};
    for (const Node *a = child_if_any(n, R_ATTRIBUTES); a; a = a->next) {
        const MarkerKind kind = marker_kind(s, a);
        assert(kind < MARK_COUNT);
        const Span span = span_of(a);
        if (n->kind == N_TEST && tag_of(n, R_KIND) == V_BENCH) {
            diagnose(s, (Problem){.span = span, .text = "a bench takes no marker"});
        } else if (n->kind == N_TEST && kind != MARK_CASES) {
            diagnose(
                s, (Problem){
                       .span = span,
                       .text = "a test takes no marker but `@cases(100)`, how many times it runs"});
        } else if (kind == MARK_UNKNOWN) {
            diagnose(s,
                     (Problem){
                         .span = span,
                         .text = COMBINE(
                             s->arena, "the compiler has no marker `",
                             copy_text(s->arena, span_text(s, span)),
                             "`, and one of the program's own is a struct, named with a capital")});
        } else if (!takes_marker(kind, n, parent)) {
            misplaced_marker(s, a);
        } else if (kind == MARK_DERIVE || kind == MARK_LANG || kind == MARK_OWN) {
            // Two of `@derive` name traits of their own, a second `@lang` is told where what it
            // names is read, and two of the program's own differ in their types.
            continue;
        } else if (firsts[kind]) {
            const char *mark = copy_text(s->arena, span_text(s, span));
            diagnose(
                s, with_note(s->arena,
                             (Problem){.span = span,
                                       .text = COMBINE(s->arena, "`", mark, "` is written twice")},
                             note_at(s, span_of(firsts[kind]), "the first is here")));
        } else {
            firsts[kind] = a;
            if (kind == MARK_INSTRUCTION && !instruction(s, a)) {
                diagnose(
                    s,
                    (Problem){
                        .span = span,
                        .text = "`@instruction` takes what the GPU has the function as, in two "
                                "texts with no `${}`: `@instruction(spirv: \"…\", metal: \"…\")`"});
            }
            if (kind == MARK_UNIFORM && !says_uniform(s, a)) {
                diagnose(s,
                         (Problem){.span = span,
                                   .text = "`@uniform` says what is the same for all threads of "
                                           "a `group`, a `subgroup` or a `quad`: that they come to "
                                           "the function, by `flow`, each argument, by `takes`, "
                                           "or the result, by `gives`, as in `@uniform(flow: "
                                           "group)`"});
            }
        }
    }
}
