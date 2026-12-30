#pragma once
#include "sema/hir/hir.h"

struct Item {
    const char *name;
    const Token *at;
    Module *module;
    const Node *node;
    union {
        Function *function;
        Constant *constant;
        Trait *trait;
        EffectSet *set;
        Record *record;
    } value;
    Item *next;
};

typedef struct Deprecation Deprecation;
void check_markers(Module *m, const Node *parent, const Node *n);
void attach_marker(Module *m, const Node *declaration, const Node *attribute);
void deprecated_blocks(Module *m);
// Warns at `at` where what `owner` declares at `declared`, called `name`, is deprecated. A field
// that a `comptime for` writes is named by a value there.
void note_use(Module *from, const Token *at, const Module *owner, const Token *declared,
              const char *name);
void warn_at(Module *m, const Node *n, const char *text);
void warn_unread_imports(Module *m);

typedef struct Guard Guard;
struct Scope {
    Checked *checked;
    Guard *guards;
    struct Absent *absent;
    Deprecation *deprecated;
    struct Marker *markers;
    Package *package;
    const LangItems *lang;
    Item *first;
    Item *slots;
    size_t capacity;
    // Those that a name stands for here, in the order of the sources.
    Trait **traits;
    size_t trait_count;
};

void declare_options(Program *program);
void set_options(Program *program);
void note_effect_use(const Function *user, const Item *effect, Span at);
void resolve(Checked *checked);
size_t name_hash(const char *name);
const Item *item_named(const Module *module, const char *name);
// Whether an item or a `use` of the file has the name, one that is wrong too.
bool file_declares(const Module *module, const char *name);
// Reports that `base`, which stands before a dot, names no module.
void no_module(Syntax *s, const Node *base);
void check_unsafe(Module *module, Span at);
bool reserved_name(const char *name);
bool check_name(Syntax *s, const Token *at, const char *name);
static inline bool extern_function(const Node *n) {
    return n->kind == N_FN && tag_of(n, R_LINKAGE) == V_EXTERN;
}
// Whether a block or a trait declares no such member, which `check_member` tells.
bool refused_member(Syntax *s, const Node *n);
bool check_member(Syntax *s, const Node *n, const char *name);
void redeclared_in(Syntax *s, const Token *at, const char *name, const Syntax *other,
                   const Token *previous);
void redeclared(Syntax *s, const Token *at, const char *name, const Token *previous);
Tag exposure_of_args(Generics args, Tag outer);
Tag exposure_of_member(const Function *function);
Tag exposed_by(Module *module, const Node *item, Tag outer);
void check_exposure(Module *from, const Token *at, Tag exposed, const Item *item);
// What is said of what is `visible` that far, after its name: "` is private to its package".
const char *privacy(Arena *arena, const Module *owner, Tag visible);
bool visible_from(const Module *from, const Module *owner, const Node *item);
bool check_visibility(Module *from, const Token *at, const Module *owner, const Node *item,
                      const Token *declared);
